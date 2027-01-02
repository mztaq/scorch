// SPDX-License-Identifier: MPL-2.0
//! Servo forwards validated URLs. Blood owns dialogs and the per-window job list.
use scorch_ui::{launcher as plan, DesktopAction as Action};
use url::Url;

type ResultMsg<T> = Result<T, &'static str>;

fn result(code: u8) -> ResultMsg<()> {
    if code == 0 { return Ok(()); }
    Err(plan::ERRORS.get(code as usize).copied().unwrap_or("Download error"))
}

// Blood pins the handle to the creating thread, like the Servo window.
pub(super) struct Launcher {
    id: u64,
    buffer: scorch_ui::ByteBuffer,
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Drop for Launcher {
    fn drop(&mut self) {
        plan::close(self.id);
    }
}

impl Launcher {
    pub(super) fn new(private: bool) -> Self {
        let id = plan::desktop(private);
        Self { id, buffer: scorch_ui::ByteBuffer::new(4096).unwrap_or_default(), thread: std::marker::PhantomData }
    }

    pub(super) fn shell(&self) -> Option<Url> {
        Url::parse(&scorch_ui::window_url(self.id)?).ok()
    }

    pub(super) fn save(&self, settings: &[u8]) -> bool {
        plan::save(self.id, settings)
    }

    pub(super) fn reap_windows(&mut self) {
        plan::tick(self.id);
    }

    // Blood writes the complete message, including JSON escaping of filenames.
    pub(super) fn snapshot(&mut self) -> &str {
        loop {
            let n = plan::update(self.id, &mut self.buffer) as usize;
            if n > self.buffer.len() {
                if self.buffer.output(n.saturating_add(1024)).is_none() {
                    return r#"{"transfers":[]}"#;
                }
                continue;
            }
            if n == 0 { return r#"{"transfers":[]}"#; }
            return std::str::from_utf8(&self.buffer[..n]).expect("Blood transfer UTF-8");
        }
    }

    pub(super) fn dispatch(&mut self, op: Action, id: u64, url: Option<Url>) -> ResultMsg<()> {
        let link = url.as_ref().map_or("", Url::as_str);
        result(plan::interact(self.id, op as u8, id, link.as_bytes()))
    }
}
