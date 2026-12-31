// SPDX-License-Identifier: MPL-2.0
//! Process and window controls only. scorch-get owns the transfer and journal.
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use scorch_ui::{DesktopAction as Action, MAX_ACTIVE, MAX_RESTORED, Transfer, TransferEvent, Window};
use serde_json::{Value, json};
use url::Url;

pub(super) fn incognito() -> io::Result<()> {
    let profile = tempfile::Builder::new().prefix("scorch-private-").tempdir()?;
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--temporary-storage")
        .arg("--config-dir").arg(profile.path())
        .env_remove("SCORCH_CLASSIC_UI")
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
        drop(profile);
    });
    Ok(())
}

// Only trusted shell actions select paths or run a process. The helper owns
// the transfer, ticket validation, checkpoints, byte counters and ETA.
type ResultMsg<T> = Result<T, &'static str>;

fn helper() -> ResultMsg<Command> {
    let exe = std::env::current_exe().map_err(|_| "Browser path unavailable")?;
    let home = exe.parent().ok_or("Browser directory unavailable")?;
    let name = if cfg!(windows) { "scorch-get.exe" } else { "scorch-get" };
    let resources = if cfg!(target_os = "macos") {
        home.join("../Resources")
    } else {
        home.join("resources")
    };
    let path = [resources.join("scorch-get").join(name), home.join(name)]
        .into_iter().find(|p| p.is_file()).ok_or("This build lacks the Scorch download helper")?;
    let cmd = Command::new(path);
    #[cfg(windows)]
    let cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = cmd;
        cmd.creation_flags(0x08000000);
        cmd
    };
    Ok(cmd)
}

struct Job {
    output: PathBuf,
    folder: PathBuf,
    child: Option<Child>,
    display: Arc<Mutex<Transfer>>,
}

impl Job {
    fn new(output: PathBuf, folder: PathBuf) -> Self {
        Self { output, folder, child: None, display: Arc::default() }
    }

    fn update(&self, event: TransferEvent) {
        if let Ok(mut job) = self.display.lock() {
            Window::transfer(&mut job, event, &[]);
        }
    }

    fn reap(&mut self) {
        if let Some(child) = &mut self.child && let Ok(Some(status)) = child.try_wait() {
            self.child = None;
            if status.success() {
                self.update(TransferEvent::Saved);
                let _ = std::fs::remove_dir(&self.folder);
            } else {
                self.update(TransferEvent::Stopped);
            }
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            if child.wait().is_ok_and(|s| s.success()) {
                self.update(TransferEvent::Saved);
                let _ = std::fs::remove_dir(&self.folder);
            } else {
                self.update(TransferEvent::Paused);
            }
        }
    }

    fn start(&mut self, mode: &str, url: Option<Url>) -> ResultMsg<()> {
        if self.child.is_some() { return Err("Already running"); }
        let ticket = self.folder.join("running");
        let paused = self.folder.join("paused");
        let mut cmd = helper()?;
        let was_paused = paused.is_file();
        if was_paused {
            std::fs::rename(&paused, &ticket).map_err(|_| "Could not resume the paused job")?;
        }
        let spawned = cmd.arg(mode).arg(&self.output).env("SCORCH_JOB", &ticket)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
        let Ok(mut child) = spawned else {
            if was_paused { let _ = std::fs::rename(ticket, paused); }
            return Err("Could not start the Scorch download helper");
        };
        if let Some(mut pipe) = child.stdin.take() && let Some(url) = url &&
            pipe.write_all(url.as_str().as_bytes()).is_err()
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Could not send the link");
        }
        // A late stdout line from the old process must never change a new job.
        self.display = Arc::default();
        self.update(TransferEvent::Connecting);
        let display = self.display.clone();
        if let Some(pipe) = child.stdout.take() {
            std::thread::spawn(move || {
                let mut reader = io::BufReader::new(pipe);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let Ok(mut job) = display.lock() else { break };
                            Window::transfer(&mut job, TransferEvent::Line, line.trim_end().as_bytes());
                        }
                    }
                }
            });
        }
        self.child = Some(child);
        Ok(())
    }

    fn control(&mut self, op: Action) -> ResultMsg<()> {
        let running = self.folder.join("running");
        let paused = self.folder.join("paused");
        match op {
            Action::Folder => {
                let dir = self.output.parent().ok_or("No containing folder")?;
                let program = if cfg!(windows) { "explorer.exe" }
                    else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                let mut child = Command::new(program).arg(dir).spawn().map_err(|_| "Folder unavailable")?;
                std::thread::spawn(move || { let _ = child.wait(); });
            }
            Action::Continue => self.start("--recover", None)?,
            Action::Pause | Action::Cancel => {
                if !paused.is_file() && !running.is_file() { return Err("No saved checkpoint yet"); }
                self.stop();
                if running.is_file() {
                    std::fs::rename(&running, &paused).map_err(|_| "Could not save pause state")?;
                }
                if op == Action::Cancel && paused.is_file() {
                    let status = helper()?.arg("--cancel").arg(&self.output).env("SCORCH_JOB", paused)
                        .stdout(Stdio::null()).status().map_err(|_| "Could not cancel")?;
                    if !status.success() { return Err("Could not verify the partial files. Kept them."); }
                    self.update(TransferEvent::Cancelled);
                    let _ = std::fs::remove_dir(&self.folder);
                }
            }
            _ => return Err("Unknown download control"),
        }
        Ok(())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // Leave the running ticket in place for automatic recovery.
        self.stop();
    }
}

pub(super) struct Launcher {
    jobs: Vec<Job>,
    root: Option<PathBuf>,
    _private: Option<tempfile::TempDir>,
}

impl Launcher {
    pub(super) fn new(private: bool) -> Self {
        let temp = if private { tempfile::tempdir().ok() } else { None };
        let root = if private { temp.as_ref().map(|d| d.path().to_owned()) }
            else { dirs::config_dir().map(|p| p.join("scorch/jobs")) };
        let mut this = Self { jobs: Vec::new(), root, _private: temp };
        if !private { this.restore(); }
        this
    }

    fn restore(&mut self) {
        let Some(entries) = self.root.as_ref().and_then(|p| std::fs::read_dir(p).ok()) else { return };
        for dir in entries.flatten() {
            if self.jobs.len() >= MAX_RESTORED { break; }
            if !dir.file_type().is_ok_and(|t| t.is_dir()) ||
                !dir.file_name().to_string_lossy().starts_with("job-") { continue; }
            let folder = dir.path();
            let running = folder.join("running");
            let paused = folder.join("paused");
            let ticket = if paused.is_file() { &paused } else { &running };
            let Some(path) = Window::destination(ticket) else { continue };
            if !path.is_absolute() || path.exists() { continue; }
            let mut job = Job::new(path, folder);
            if ticket == &running && (!self.available() || job.start("--recover", None).is_err()) {
                job.update(TransferEvent::Stopped);
            }
            self.jobs.push(job);
        }
    }

    fn available(&self) -> bool {
        self.jobs.iter().filter(|j| j.child.is_some()).count() < MAX_ACTIVE
    }

    pub(super) fn snapshot(&mut self) -> Value {
        let mut items = Vec::new();
        for (id, job) in self.jobs.iter_mut().enumerate() {
            job.reap();
            if let Ok(data) = job.display.lock().map(|status| *status) {
                let mut buffer = [0; 256];
                let Ok(mut item) = serde_json::from_slice::<Value>(Window::snapshot(&data, &mut buffer))
                    else { continue };
                item["name"] = json!(job.output.file_name().unwrap_or_default().to_string_lossy());
                item["id"] = json!(id);
                item["registered"] = json!(job.folder.join("running").is_file() || job.folder.join("paused").is_file());
                items.push(item);
            }
        }
        Value::Array(items)
    }

    pub(super) fn control(&mut self, op: Action, id: Option<u64>) -> ResultMsg<()> {
        for job in &mut self.jobs { job.reap(); }
        if op == Action::Continue && !self.available() { return Err("Four transfers already running"); }
        let job = id.and_then(|i| self.jobs.get_mut(i as usize)).ok_or("Unknown download")?;
        job.control(op)
    }

    pub(super) fn launch(&mut self, url: Option<Url>) -> ResultMsg<()> {
        for job in &mut self.jobs { job.reap(); }
        if !self.available() { return Err("Four transfers already running"); }
        let root = self.root.as_ref().ok_or("Download session unavailable")?;
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = dirs::download_dir() { dialog = dialog.set_directory(folder); }
        let output = if url.is_some() {
            let Some(path) = dialog.set_title("Save download as").set_file_name("download.bin").save_file()
                else { return Ok(()) };
            path
        } else {
            let Some(path) = dialog.set_title("Select your saved .scorch checkpoint")
                .add_filter("Scorch checkpoint", &["scorch"]).pick_file() else { return Ok(()) };
            if path.extension().and_then(|v| v.to_str()) != Some("scorch") {
                return Err("Choose a .scorch file");
            }
            path.with_extension("")
        };
        if !output.is_absolute() || output.exists() { return Err("Choose a new filename"); }
        if output.to_str().is_none() || (cfg!(windows) && !output.as_os_str().to_string_lossy().is_ascii()) {
            return Err("Choose a UTF-8 path, or ASCII on Windows");
        }
        if self.jobs.iter().any(|j| j.output == output && (j.child.is_some() ||
            j.folder.join("paused").exists() || j.folder.join("running").exists())) {
            return Err("Use the controls on the existing download");
        }
        std::fs::create_dir_all(root).map_err(|_| "Cannot create the download session")?;
        let folder = tempfile::Builder::new().prefix("job-").tempdir_in(root)
            .map_err(|_| "Cannot create a download record")?.keep();
        let mut job = Job::new(output, folder);
        let mode = if url.is_some() { "--stdin" } else { "--resume" };
        job.start(mode, url)?;
        self.jobs.push(job);
        Ok(())
    }
}
