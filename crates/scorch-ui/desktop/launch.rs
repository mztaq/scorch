// SPDX-License-Identifier: MPL-2.0
//! Servo dialog and JSON adapter. Blood owns the per-window job list.
use std::path::Path;

use scorch_ui::{launcher as plan, DesktopAction as Action};
use serde_json::Value;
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
pub(super) struct Launcher(u64, std::marker::PhantomData<std::rc::Rc<()>>);

impl Drop for Launcher {
    fn drop(&mut self) {
        plan::close(self.0);
    }
}

impl Launcher {
    pub(super) fn new(private: bool) -> Self {
        let root = if private { None } else { dirs::config_dir().map(|p| p.join("scorch/jobs")) };
        let id = plan::open(private, root.as_deref().map_or(&[], bytes));
        // Stream native entries. Stop as soon as Blood reaches the restore limit.
        if let Some(entries) = root.and_then(|p| std::fs::read_dir(p).ok()) {
            for dir in entries.flatten() {
                if !plan::import_job(id, bytes(&dir.path())) { break; }
            }
        }
        Self(id, std::marker::PhantomData)
    }

    pub(super) fn incognito(&mut self) -> ResultMsg<()> {
        plan::incognito(self.0).then_some(()).ok_or("Could not open an Incognito window")
    }

    pub(super) fn reap_windows(&mut self) {
        plan::tick(self.0);
    }

    pub(super) fn snapshot(&mut self) -> Value {
        let mut items = Vec::new();
        let mut buffer = [0; plan::DISPLAY_SIZE];
        for index in 0.. {
            let n = plan::item(self.0, index, &mut buffer) as usize;
            if n == 0 { break; }
            if let Ok(item) = serde_json::from_slice::<Value>(&buffer[..n]) { items.push(item); }
        }
        Value::Array(items)
    }

    pub(super) fn control(&mut self, op: Action, id: Option<u64>) -> ResultMsg<()> {
        result(plan::control(self.0, op as u8, id.ok_or("Unknown download")?))
    }

    pub(super) fn launch(&mut self, url: Option<Url>) -> ResultMsg<()> {
        let action = if url.is_some() { Action::Download } else { Action::Resume };
        let step = plan::prepare(self.0, action as u8);
        if step == plan::LIMIT { return Err("Four transfers already running"); }
        let picker = plan::picker(step).ok_or("Download session unavailable")?;
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = dirs::download_dir() { dialog = dialog.set_directory(folder); }
        let selected = match picker {
            plan::Picker::Save(title, name) => dialog.set_title(title).set_file_name(name).save_file(),
            plan::Picker::Open(title, label, ext) => dialog.set_title(title).add_filter(label, &[ext]).pick_file(),
        };
        let Some(selected) = selected else { return Ok(()) };
        let link = url.as_ref().map_or("", Url::as_str);
        result(plan::submit(self.0, step, bytes(&selected), link.as_bytes()))
    }
}
