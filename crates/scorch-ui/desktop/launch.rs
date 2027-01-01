// SPDX-License-Identifier: MPL-2.0
//! Servo dialog adapter. Blood owns the per-window job list.
use std::path::Path;

use scorch_ui::{launcher as plan, DesktopAction as Action};
use url::Url;

type ResultMsg<T> = Result<T, &'static str>;

fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

fn result(code: u8) -> ResultMsg<()> {
    if code == 0 { return Ok(()); }
    Err(plan::ERRORS.get(code as usize).copied().unwrap_or("Download error"))
}

// Blood pins the handle to the creating thread, like the Servo window.
pub(super) struct Launcher {
    id: u64,
    buffer: Vec<u8>,
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Drop for Launcher {
    fn drop(&mut self) {
        plan::close(self.id);
    }
}

impl Launcher {
    pub(super) fn new(private: bool) -> Self {
        #[cfg(windows)]
        let native = dirs::config_dir;
        #[cfg(not(windows))]
        let native = dirs::home_dir;
        let base = (!private).then(native).flatten();
        let id = plan::desktop(private, base.as_deref().map_or(&[], bytes));
        Self { id, buffer: vec![0; 4096], thread: std::marker::PhantomData }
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
                self.buffer.resize(n + 1024, 0);
                continue;
            }
            if n == 0 { return r#"{"transfers":[]}"#; }
            return std::str::from_utf8(&self.buffer[..n]).expect("Blood transfer UTF-8");
        }
    }

    pub(super) fn dispatch(&mut self, op: Action, id: u64, url: Option<Url>) -> ResultMsg<()> {
        let response = plan::dispatch(self.id, op as u8, id, url.is_some());
        if response & plan::PICK == 0 { return result(response); }
        let step = response & !plan::PICK;
        let picker = plan::picker(step)?;
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = dirs::download_dir() { dialog = dialog.set_directory(folder); }
        let selected = match picker {
            plan::Picker::Save(title, name) => dialog.set_title(title).set_file_name(name).save_file(),
            plan::Picker::Open(title, label, ext) => dialog.set_title(title).add_filter(label, &[ext]).pick_file(),
        };
        let Some(selected) = selected else { return Ok(()) };
        let link = url.as_ref().map_or("", Url::as_str);
        result(plan::submit(self.id, step, bytes(&selected), link.as_bytes()))
    }
}
