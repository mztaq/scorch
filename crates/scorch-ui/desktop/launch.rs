// SPDX-License-Identifier: MPL-2.0
//! Process and window controls only. scorch-get owns the transfer and journal.
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use scorch_ui::{launcher as plan, DesktopAction as Action, MAX_RESTORED, Transfer, TransferEvent, Window};
use serde_json::Value;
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

fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

fn helper() -> ResultMsg<Command> {
    let exe = std::env::current_exe().map_err(|_| "Browser path unavailable")?;
    let home = exe.parent().ok_or("Browser directory unavailable")?;
    let mut suffix = [0; 128];
    let n = plan::helper(bytes(home), &mut suffix) as usize;
    let path = std::str::from_utf8(&suffix[..n]).ok().filter(|p| !p.is_empty())
        .ok_or("This build lacks the Scorch download helper")?;
    let cmd = Command::new(home.join(path));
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

    fn registered(&self) -> bool {
        matches!(plan::ticket(bytes(&self.folder), plan::INSPECT), plan::RUNNING | plan::PAUSED)
    }

    fn finish(&self, success: bool, reason: TransferEvent) -> bool {
        if let Ok(mut job) = self.display.lock() && plan::finish(&mut *job, success, reason as u8) {
            let _ = std::fs::remove_dir(&self.folder);
            return true;
        }
        false
    }

    fn reap(&mut self) {
        if let Some(child) = &mut self.child && let Ok(Some(status)) = child.try_wait() {
            self.child = None;
            self.finish(status.success(), TransferEvent::Stopped);
        }
    }

    fn stop(&mut self) -> bool {
        let Some(mut child) = self.child.take() else { return false };
        let _ = child.kill();
        self.finish(child.wait().is_ok_and(|s| s.success()), TransferEvent::Paused)
    }

    fn start(&mut self, mode: &str, url: Option<Url>) -> ResultMsg<()> {
        let mut cmd = helper()?;
        let ticket = self.folder.join("running");
        let dir = bytes(&self.folder);
        let previous = plan::ticket(dir, plan::CLAIM);
        if previous == plan::INVALID { return Err("Could not claim the download record"); }
        let spawned = cmd.arg(mode).arg(&self.output).env("SCORCH_JOB", &ticket)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
        let Ok(mut child) = spawned else {
            if previous == plan::PAUSED { plan::ticket(dir, plan::PARK); }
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

    fn control(&mut self, op: Action, active: usize) -> ResultMsg<()> {
        let state = plan::ticket(bytes(&self.folder), plan::INSPECT);
        let step = plan::request(op as u8, active, self.child.is_some(), state);
        match step {
            plan::FOLDER => {
                let dir = self.output.parent().ok_or("No containing folder")?;
                let program = plan::OPENER;
                let mut child = Command::new(program).arg(dir).spawn().map_err(|_| "Folder unavailable")?;
                std::thread::spawn(move || { let _ = child.wait(); });
            }
            plan::CONTINUE => self.start(plan::RECOVER_MODE, None)?,
            plan::LIMIT => return Err("Four transfers already running"),
            plan::BUSY => return Err("Already running"),
            plan::MISSING => return Err("No saved checkpoint yet"),
            plan::CONFLICT => return Err("Cannot verify download record"),
            plan::PAUSE | plan::CANCEL => {
                // Completion may have removed the ticket while a pause was en route.
                if self.stop() { return Ok(()); }
                match plan::ticket(bytes(&self.folder), plan::PARK) {
                    plan::INVALID => return Err("Could not save pause state"),
                    plan::EMPTY => return Ok(()),
                    _ => self.update(TransferEvent::Paused),
                }
                if step == plan::CANCEL {
                    let status = helper()?.arg(plan::CANCEL_MODE).arg(&self.output)
                        .env("SCORCH_JOB", self.folder.join("paused"))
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
            let folder = dir.path();
            let mut buf = [0; plan::DEST_SIZE];
            let step = plan::restore(bytes(&folder), self.active(), &mut buf);
            if step == plan::SKIP { continue; }
            let Ok(path) = std::ffi::CStr::from_bytes_until_nul(&buf) else { continue };
            let Ok(name) = path.to_str() else { continue };
            let mut job = Job::new(PathBuf::from(name), folder);
            if step == plan::STOPPED || (step == plan::RECOVER && job.start(plan::RECOVER_MODE, None).is_err()) {
                job.update(TransferEvent::Stopped);
            }
            self.jobs.push(job);
        }
    }

    fn active(&self) -> usize {
        self.jobs.iter().filter(|j| j.child.is_some()).count()
    }

    pub(super) fn snapshot(&mut self) -> Value {
        let mut items = Vec::with_capacity(self.jobs.len());
        let mut buffer = [0; plan::DISPLAY_SIZE];
        for (id, job) in self.jobs.iter_mut().enumerate() {
            job.reap();
            if let Ok(data) = job.display.lock().map(|status| *status) {
                let n = plan::snapshot(&data, id, bytes(&job.output), bytes(&job.folder), &mut buffer);
                if let Ok(item) = serde_json::from_slice::<Value>(&buffer[..n as usize]) {
                    items.push(item);
                }
            }
        }
        Value::Array(items)
    }

    pub(super) fn control(&mut self, op: Action, id: Option<u64>) -> ResultMsg<()> {
        for job in &mut self.jobs { job.reap(); }
        let active = self.active();
        let job = id.and_then(|i| self.jobs.get_mut(i as usize)).ok_or("Unknown download")?;
        job.control(op, active)
    }

    pub(super) fn launch(&mut self, url: Option<Url>) -> ResultMsg<()> {
        for job in &mut self.jobs { job.reap(); }
        let action = if url.is_some() { Action::Download } else { Action::Resume };
        let step = plan::request(action as u8, self.active(), false, plan::EMPTY);
        let mode = match step {
            plan::START => plan::STDIN_MODE,
            plan::RESUME => plan::RESUME_MODE,
            _ => return Err("Four transfers already running"),
        };
        let root = self.root.as_ref().ok_or("Download session unavailable")?;
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = dirs::download_dir() { dialog = dialog.set_directory(folder); }
        let selected = if step == plan::START {
            let Some(path) = dialog.set_title("Save download as").set_file_name("download.bin").save_file()
                else { return Ok(()) };
            path
        } else {
            let Some(path) = dialog.set_title("Select your saved .scorch checkpoint")
                .add_filter("Scorch checkpoint", &["scorch"]).pick_file() else { return Ok(()) };
            path
        };
        let raw = bytes(&selected);
        let n = plan::output(raw, step == plan::RESUME) as usize;
        if n == 0 { return Err("Choose a new filename or a valid .scorch checkpoint"); }
        let output = PathBuf::from(std::str::from_utf8(&raw[..n]).map_err(|_| "Invalid download path")?);
        if self.jobs.iter().any(|j| j.output == output && (j.child.is_some() || j.registered())) {
            return Err("Use the controls on the existing download");
        }
        std::fs::create_dir_all(root).map_err(|_| "Cannot create the download session")?;
        let folder = tempfile::Builder::new().prefix("job-").tempdir_in(root)
            .map_err(|_| "Cannot create a download record")?.keep();
        let mut job = Job::new(output, folder);
        job.start(mode, url)?;
        self.jobs.push(job);
        Ok(())
    }
}
