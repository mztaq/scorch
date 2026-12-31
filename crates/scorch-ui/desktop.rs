// SPDX-License-Identifier: MPL-2.0
//! Compiled inside the pinned desktop embedder, never into a content document.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use dpi::PhysicalSize;
use egui::{PaintCallback, Rect};
use egui_glow::CallbackFn;
use scorch_ui::{Filter, Window, WindowEvent, matches_domain};
use serde_json::{Value, json};
use servo::{LoadStatus, NavigationRequest, OffscreenRenderingContext, RenderingContext,
            WebView, WebViewBuilder, WebViewDelegate};
use url::Url;
use winit::window::ResizeDirection;

use super::headed_window::HeadedWindow;
use crate::running_app_state::RunningAppState;
use crate::window::{PlatformWindow, ServoShellWindow};

#[path = "desktop/launch.rs"]
mod launch;

const LIMIT: usize = 512 * 1024;
type Surface = Rc<OffscreenRenderingContext>;

fn trace_startup(stage: &str) {
    if std::env::var_os("SCORCH_TRACE_STARTUP").is_some() {
        eprintln!("Scorch desktop: {stage}");
    }
}

fn settings_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("scorch").join("desktop-v1.json"))
}

fn save(value: &Value) -> Option<()> {
    let path = settings_path()?;
    let bytes = serde_json::to_vec(value).ok()?;
    if !value.is_object() || bytes.len() > LIMIT { return None; }
    std::fs::create_dir_all(path.parent()?).ok()?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    let mut file = options.open(&tmp).ok()?;
    file.write_all(&bytes).ok()?;
    file.sync_data().ok()?;
    drop(file);
    std::fs::rename(tmp, path).ok()
}

fn shell_url(private: bool) -> Option<Url> {
    let mut saved = if private {
        json!({"asked":true})
    } else {
        settings_path()
            .and_then(|p| std::fs::read(p).ok())
            .filter(|b| b.len() <= LIMIT)
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    };
    saved["privateWindow"] = json!(private);
    // Parse a JSON string, never interpolate stored text as markup or JS expressions.
    let data = serde_json::to_string(&saved.to_string()).ok()?.replace('<', "\\u003c");
    let document = scorch_ui::shell_url(&data, |text| {
        let encoded: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
        encoded.replace('+', "%20")
    });
    Url::parse(&document).ok()
}

fn external(s: &str) -> Option<Url> {
    if s.len() > 8192 { return None; }
    let url = Url::parse(s).ok()?;
    (matches!(url.scheme(), "https" | "http") && url.has_host() &&
        url.username().is_empty() && url.password().is_none()).then_some(url)
}

struct Inbox {
    window: Weak<ServoShellWindow>,
    messages: RefCell<Vec<Value>>,
    download_link: RefCell<Option<Url>>,
    hovered: Cell<Option<servo::WebViewId>>,
}
impl Inbox {
    fn cursor(&self, view: &WebView, cursor: servo::Cursor) {
        if self.hovered.get() == Some(view.id()) &&
            let Some(window) = self.window.upgrade()
        {
            window.platform_window().set_cursor(cursor);
        }
    }

    fn redraw(&self) {
        if let Some(window) = self.window.upgrade() {
            window.set_needs_repaint();
        }
    }
}

// Only the privately constructed shell gets this delegate. Its data document
// has an opaque origin, no frames, no network access and no user scripts.
struct ShellDelegate(Rc<Inbox>);
impl WebViewDelegate for ShellDelegate {
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        if matches!(status, LoadStatus::Complete) {
            trace_startup("shell document loaded");
        }
    }
    fn show_console_message(&self, _: WebView, _: servo::ConsoleLogLevel, message: String) {
        if std::env::var_os("SCORCH_TRACE_STARTUP").is_some() {
            eprintln!("Scorch shell: {}", message.chars().take(240).collect::<String>());
        }
    }
    fn request_navigation(&self, _: WebView, request: NavigationRequest) {
        request.deny();
    }
    fn notify_new_frame_ready(&self, _: WebView) { self.0.redraw(); }
    fn notify_cursor_changed(&self, view: WebView, cursor: servo::Cursor) {
        self.0.cursor(&view, cursor);
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        let Some(title) = title else { return };
        let Some(body) = title.strip_prefix("Scorch/") else { return };
        if body.len() > LIMIT * 3 { return; }
        if let Ok(message) = serde_json::from_str::<Value>(body) {
            self.0.messages.borrow_mut().push(message);
            self.0.redraw();
        }
    }
}

// No command handling on the untrusted side of the boundary.
struct PageDelegate {
    inbox: Rc<Inbox>,
    changed: Cell<bool>,
    loaded: Cell<bool>,
    filter: Cell<Filter>,
}

impl WebViewDelegate for PageDelegate {
    fn show_embedder_control(&self, _: WebView, control: servo::EmbedderControl) {
        if let servo::EmbedderControl::ContextMenu(menu) = control {
            let info = menu.element_info();
            if let Some(url) = info.link_url.as_ref().or(info.image_url.as_ref())
                .and_then(|url| external(url.as_str()))
            {
                // The shell displays the link. Only a user action opens the file picker.
                self.inbox.download_link.replace(Some(url));
                self.inbox.redraw();
            }
            menu.dismiss();
        }
    }

    fn request_permission(&self, _: WebView, permission: servo::PermissionRequest) {
        permission.deny();
    }

    fn load_web_resource(&self, view: WebView, load: servo::WebResourceLoad) {
        let request = load.request();
        if request.is_for_main_frame || request.method.as_str() != "GET" { return; }
        let filter = self.filter.get();
        if !filter.enabled() { return; }
        let url = request.url.as_url();
        if !matches!(url.scheme(), "https" | "http") { return; }
        let Some(host) = url.host_str() else { return };
        let Some(top) = view.url() else { return };
        if filter.blocks(top.host_str().unwrap_or_default(), host, url.path()) {
            let response = servo::WebResourceResponse::new(url.clone());
            load.intercept(response).cancel();
        }
    }

    fn offer_download(&self, _: WebView, url: Url) -> bool {
        let Some(link) = external(url.as_str()) else { return false };
        trace_startup("download offered");
        self.inbox.download_link.replace(Some(link));
        self.inbox.redraw();
        true
    }

    fn request_navigation(&self, view: WebView, request: NavigationRequest) {
        // A page can only suggest a URL. It cannot choose a path or start a job.
        if let Some(link) = request.url.as_str().strip_prefix("about:blank#scorch-save=") {
            if let Some(url) = external(link) { self.offer_download(view, url); }
            request.deny();
            return;
        }
        if external(request.url.as_str()).is_none() && request.url.as_str() != "about:blank" {
            request.deny();
        }
    }
    fn notify_new_frame_ready(&self, _: WebView) { self.inbox.redraw(); }
    fn notify_cursor_changed(&self, view: WebView, cursor: servo::Cursor) {
        self.inbox.cursor(&view, cursor);
    }
    fn notify_url_changed(&self, _: WebView, _: Url) { self.changed.set(true); }
    fn notify_page_title_changed(&self, _: WebView, _: Option<String>) { self.changed.set(true); }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.changed.set(true);
        if matches!(status, LoadStatus::Complete) { self.loaded.set(true); }
    }
}

struct Page {
    view: WebView,
    surface: Surface,
    events: Rc<PageDelegate>,
    rect: Option<Rect>,
    revision: u64,
    policy: Value,
}

pub(crate) struct Desktop {
    private: bool,
    launcher: RefCell<launch::Launcher>,
    chrome: WebView,
    surface: Surface,
    inbox: Rc<Inbox>,
    pages: RefCell<HashMap<u64, Page>>,
    input: Window,
    scale: Cell<f32>,
}

impl Desktop {
    pub(crate) fn start(head: &HeadedWindow, state: &RunningAppState, window: &Rc<ServoShellWindow>, private: bool) {
        trace_startup("starting shell");
        let Some(url) = shell_url(private) else { return };
        let inbox = Rc::new(Inbox {
            window: Rc::downgrade(window),
            messages: RefCell::default(),
            download_link: RefCell::default(),
            hovered: Cell::new(None),
        });
        let surface = head.scorch_surface(head.winit_window().inner_size());
        let chrome = WebViewBuilder::new(state.servo(), surface.clone())
            .delegate(Rc::new(ShellDelegate(inbox.clone())))
            .hidpi_scale_factor(head.hidpi_scale_factor()).url(url).build();
        chrome.show();
        let focused = head.has_platform_focus();
        chrome.set_focused(focused);
        let input = Window::default();
        if focused { input.event(WindowEvent::Activate); }
        head.winit_window().set_min_inner_size(Some(dpi::LogicalSize::new(360, 320)));
        let _ = head.scorch.set(Self {
            private, launcher: RefCell::new(launch::Launcher::new(private)),
            chrome, surface, inbox, pages: RefCell::default(),
            input,
            scale: Cell::new(head.hidpi_scale_factor().get()),
        });
        window.set_needs_repaint();
    }

    fn emit(&self, value: Value) {
        self.chrome.evaluate_javascript(format!("window.scorchReceive({value})"), |_| {});
    }

    pub(crate) fn pump(&self, head: &HeadedWindow, state: &RunningAppState) {
        let messages = std::mem::take(&mut *self.inbox.messages.borrow_mut());
        for msg in messages {
            if !self.private && let Some(config) = msg.get("settings") && save(config).is_none() {
                self.emit(json!({"storageError":true}));
            }
            if let Some(layout) = msg["layout"].as_array() {
                if msg["seq"] == 1 {
                    trace_startup("received initial layout");
                    if self.private && layout.is_empty() {
                        trace_startup("private shell ready");
                    }
                    head.winit_window().set_title(if self.private { "Scorch · Incognito" } else { "Scorch" });
                    head.winit_window().set_decorations(false);
                    self.focused(head.has_platform_focus());
                }
                self.sync(head, state, layout);
            }
            if let Some(commands) = msg["commands"].as_array() {
                for cmd in commands {
                    let win = head.winit_window();
                    match cmd[0].as_str().unwrap_or_default() {
                        "min" => win.set_minimized(true),
                        "full" => win.set_maximized(!win.is_maximized()),
                        "drag" => {
                            self.input.event(WindowEvent::Release);
                            let _ = win.drag_window();
                        }
                        "resize" if !win.is_maximized() => {
                            let direction = match cmd[1].as_str() {
                                Some("n") => ResizeDirection::North,
                                Some("s") => ResizeDirection::South,
                                Some("e") => ResizeDirection::East,
                                Some("w") => ResizeDirection::West,
                                Some("ne") => ResizeDirection::NorthEast,
                                Some("nw") => ResizeDirection::NorthWest,
                                Some("se") => ResizeDirection::SouthEast,
                                Some("sw") => ResizeDirection::SouthWest,
                                _ => continue,
                            };
                            self.input.event(WindowEvent::Release);
                            let _ = win.drag_resize_window(direction);
                        }
                        "incognito" => {
                            if launch::incognito().is_err() {
                                self.emit(json!({"notice":"Could not open an Incognito window"}));
                            }
                        }
                        op @ ("download" | "resumeDownload" | "pauseDownload" | "continueDownload" |
                              "cancelDownload" | "openFolder" | "downloadStatus") => {
                            let mut launcher = self.launcher.borrow_mut();
                            let result = match op {
                                "download" => cmd[1].as_str().and_then(external)
                                    .ok_or("Enter an HTTP or HTTPS link")
                                    .and_then(|url| launcher.launch(Some(url))),
                                "resumeDownload" => launcher.launch(None),
                                "downloadStatus" => Ok(()),
                                _ => launcher.control(op, cmd[1].as_u64()),
                            };
                            if let Err(message) = result {
                                self.emit(json!({"notice":message}));
                            }
                            self.emit(json!({"transfers":launcher.snapshot()}));
                        }
                        "end" => {
                            if let Some(window) = self.inbox.window.upgrade() { window.schedule_close(); }
                        }
                        verb => {
                            let pages = self.pages.borrow();
                            let Some(page) = pages.get(&cmd[1].as_u64().unwrap_or(0)) else { continue };
                            match verb {
                                "back" => { page.view.go_back(1); }
                                "next" => { page.view.go_forward(1); }
                                "reload" => page.view.reload(),
                                "print" => page.view.evaluate_javascript(
                                    "if (typeof window.print === 'function') window.print()", |_| {}),
                                "clearSite" => {
                                    // Resolve against the actual committed page, never a web-supplied list.
                                    if let Some(url) = page.view.url() && let Some(host) = url.host_str() &&
                                        Some(host) == cmd[2].as_str()
                                    {
                                        let manager = state.servo().site_data_manager();
                                        let kinds = servo::StorageType::all();
                                        for site in manager.site_data(kinds) {
                                            let name = site.name();
                                            if matches_domain(host, &name) {
                                                manager.clear_site_data(&[&name], kinds);
                                            }
                                        }
                                        self.emit(json!({"cleared":host}));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            self.emit(json!({"ack":msg["seq"]}));
            head.winit_window().request_redraw();
        }
        if let Some(url) = self.inbox.download_link.take() {
            self.route(WindowEvent::Shell);
            self.emit(json!({"downloadLink":url.as_str()}));
        }
        for (id, page) in self.pages.borrow().iter() {
            if page.events.changed.replace(false) {
                let url = page.view.url().map(|u| u.to_string()).unwrap_or_default();
                let title: String = page.view.page_title().unwrap_or_default().chars().take(140).collect();
                if external(&url).is_some() {
                    self.emit(json!({"id":id,"url":url,"title":title,
                                     "back":page.view.can_go_back(),"next":page.view.can_go_forward()}));
                }
            }
            if page.events.loaded.replace(false) {
                page.view.evaluate_javascript(
                    format!("({})({})", include_str!("desktop/content.js"), page.policy), |_| {});
            }
        }
    }

    fn sync(&self, head: &HeadedWindow, state: &RunningAppState, layout: &[Value]) {
        let mut pages = self.pages.borrow_mut();
        // Servo validates URLs and owns the surfaces. Blood reconciles the
        // entire layout once and returns action bits plus the IDs to remove.
        let mut retired: Vec<_> = pages.keys().copied().collect();
        let mut rows = Vec::with_capacity(layout.len());
        let mut inputs = Vec::with_capacity(layout.len());
        for item in layout {
            let Some(id) = item["id"].as_u64().filter(|id| *id > 0) else { continue };
            let Some(url) = item["url"].as_str().and_then(external) else { continue };
            let rev = item["rev"].as_u64().unwrap_or_default();
            let num = |i: usize| item["box"][i].as_f64().unwrap_or_default() as f32;
            let bounds = [num(0), num(1), num(2), num(3)];
            let [x,y,w,h] = bounds.map(|n| u64::from(n.to_bits()));
            let (previous, surface) = pages.get(&id).map_or((0, 0), |page|
                (page.revision, 1 + u64::from(page.rect.is_some())));
            rows.push([id, rev, previous, surface, x, y, w, h]);
            inputs.push((item, id, rev, url, bounds));
        }
        let focus = self.input.focus();
        let pointer = self.input.pointer();
        let mut actions = vec![0; rows.len()];
        self.input.layout(&rows, &mut actions, &mut retired);
        if focus != self.input.focus() {
            if let Some(page) = pages.get(&focus) { page.view.set_focused(false); }
            self.chrome.set_focused(self.input.active());
        }
        if pointer != self.input.pointer() {
            self.inbox.hovered.set(None);
            head.set_cursor(servo::Cursor::Default);
        }
        for id in retired { if id != 0 { pages.remove(&id); } }
        for ((item, id, rev, url, [x,y,w,h]), action) in inputs.into_iter().zip(actions) {
            if action == 0 { continue; }
            let rect = (action & scorch_ui::VISIBLE_TAB != 0).then(||
                Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h)));
            let page = pages.entry(id).or_insert_with(|| {
                trace_startup("creating visible site view");
                let surface = head.scorch_surface(PhysicalSize::new(1, 1));
                let events = Rc::new(PageDelegate {
                    inbox: self.inbox.clone(), changed: Cell::new(false), loaded: Cell::new(false),
                    filter: Cell::default(),
                });
                let view = WebViewBuilder::new(state.servo(), surface.clone())
                    .delegate(events.clone()).hidpi_scale_factor(head.hidpi_scale_factor())
                    .url(url.clone()).build();
                view.set_focused(false);
                Page { view, surface, events, rect: None, revision: rev, policy: Value::Null }
            });
            if action & scorch_ui::RELOAD != 0 {
                page.view.load(url);
                page.revision = rev;
            }
            if action & scorch_ui::TOGGLE != 0 {
                if rect.is_some() { page.view.show(); } else { page.view.hide(); }
            }
            page.rect = rect;
            if page.policy != item["policy"] {
                page.events.filter.set(Filter::new(
                    item["policy"]["ads"] == true,
                    item["policy"]["trackers"] == true,
                    item["policy"]["dataSaver"] == true,
                ));
                page.policy = item["policy"].clone();
                page.events.loaded.set(true);
            }
        }
    }

    fn view(&self, id: u64) -> WebView {
        self.pages.borrow().get(&id).map(|p| p.view.clone())
            .unwrap_or_else(|| self.chrome.clone())
    }

    fn route(&self, event: WindowEvent) {
        let old = self.input.focus();
        self.input.event(event);
        let id = self.input.focus();
        if old != id {
            self.view(old).set_focused(false);
            self.view(id).set_focused(self.input.active());
            if id != 0 { self.emit(json!({"focus":id})); }
        }
    }

    pub(crate) fn keyboard_target(&self) -> WebView { self.view(self.input.focus()) }

    pub(crate) fn focused(&self, focused: bool) {
        self.input.event(if focused { WindowEvent::Activate } else { WindowEvent::Blur });
        self.keyboard_target().set_focused(focused);
        self.chrome.evaluate_javascript(format!("window.scorchFocused={focused}"), |_| {});
    }

    pub(crate) fn shortcut(&self, code: &str) {
        self.route(WindowEvent::Shell);
        self.emit(json!({"shortcut":code}));
    }

    pub(crate) fn pointer_target(&self, press: Option<bool>) -> WebView {
        if let Some(down) = press {
            self.route(if down { WindowEvent::Press } else { WindowEvent::Release });
        }
        self.view(self.input.pointer())
    }

    pub(crate) fn pointer_move(&self, x: f64, y: f64) -> (WebView, f64, f64) {
        let old = self.input.pointer();
        let (local_x, local_y) = self.input.motion(x, y, self.scale.get());
        let id = self.input.pointer();
        if old != id {
            self.view(old).notify_input_event(servo::InputEvent::MouseLeftViewport(
                servo::MouseLeftViewportEvent::default()));
        }
        let view = self.view(id);
        if self.inbox.hovered.replace(Some(view.id())) != Some(view.id()) {
            self.inbox.cursor(&view, view.cursor());
        }
        (view, local_x, local_y)
    }

    pub(crate) fn paint(&self, head: &HeadedWindow, painter: egui::Painter, bounds: Rect) {
        let scale = head.hidpi_scale_factor();
        self.scale.set(scale.get());
        let layer = |view: &WebView, surface: &Surface, rect: Rect| {
            let rect = rect.intersect(bounds);
            if rect.width() <= 0. || rect.height() <= 0. { return; }
            // A hidden tab may have missed the last monitor change.
            view.set_hidpi_scale_factor(scale);
            let w = (rect.width() * scale.get()).round().max(1.) as u32;
            let h = (rect.height() * scale.get()).round().max(1.) as u32;
            let size = view.size();
            if size.width as u32 != w || size.height as u32 != h {
                view.resize(PhysicalSize::new(w, h));
            }
            if surface.make_current().is_err() { return; }
            view.paint();
            surface.present();
            if let Some(blit) = surface.render_to_parent_callback() {
                painter.add(PaintCallback {
                    rect,
                    callback: Arc::new(CallbackFn::new(move |info, painter| {
                        let clip = info.viewport_in_pixels();
                        blit(painter.gl(), euclid::Rect::new(
                            euclid::Point2D::new(clip.left_px, clip.from_bottom_px),
                            euclid::Size2D::new(clip.width_px, clip.height_px),
                        ))
                    })),
                });
            }
        };
        layer(&self.chrome, &self.surface, bounds);
        for page in self.pages.borrow().values() {
            if let Some(rect) = page.rect { layer(&page.view, &page.surface, rect); }
        }
    }
}
