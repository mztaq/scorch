// SPDX-License-Identifier: MPL-2.0
//! Process and window controls only. scorch-get owns the transfer and journal.
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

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
const MAX_ACTIVE: usize = 4;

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
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}

struct Job {
    output: PathBuf,
    folder: PathBuf,
    child: Option<Child>,
    display: Arc<Mutex<Value>>,
}

impl Job {
    fn new(output: PathBuf, folder: PathBuf) -> Self {
        let display = json!({"name":output.file_name().unwrap_or_default().to_string_lossy(),
            "active":false, "state":"Paused", "total":0, "done":0});
        Self { output, folder, child:None, display:Arc::new(Mutex::new(display)) }
    }

    fn update(&self, state: &str, active: bool) {
        if let Ok(mut data) = self.display.lock() {
            data["active"] = json!(active);
            data["state"] = json!(state);
            data["rate"] = json!(0);
            data["eta"] = json!(-1);
        }
    }

    fn reap(&mut self) {
        if let Some(child) = &mut self.child && let Ok(Some(status)) = child.try_wait() {
            self.child = None;
            if status.success() {
                self.update("Saved", false);
                let _ = std::fs::remove_dir(&self.folder);
            } else {
                self.update("Stopped", false);
            }
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            if child.wait().is_ok_and(|s| s.success()) {
                self.update("Saved", false);
                let _ = std::fs::remove_dir(&self.folder);
            } else {
                self.update("Paused", false);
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
        self.display = Arc::new(Mutex::new(json!({
            "name":self.output.file_name().unwrap_or_default().to_string_lossy(),
            "active":true,"state":"Connecting","total":0,"done":0
        })));
        let display = self.display.clone();
        if let Some(pipe) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in io::BufReader::new(pipe).lines().map_while(Result::ok) {
                    let Ok(mut data) = display.lock() else { break };
                    if data["active"] != true { break; }
                    let fields: Vec<_> = line.split_ascii_whitespace().collect();
                    match fields.as_slice() {
                        ["START", lanes, total] => {
                            data["total"] = json!(total.parse::<u64>().unwrap_or(0));
                            data["lanes"] = json!(lanes);
                            data["resumable"] = json!(*total != "0");
                            data["state"] = json!("Downloading");
                        }
                        ["LIMIT", lanes] => data["lanes"] = json!(lanes),
                        ["STATS", done, total, speed, eta] => {
                            data["done"] = json!(done.parse::<u64>().unwrap_or(0));
                            data["total"] = json!(total.parse::<u64>().unwrap_or(0));
                            data["rate"] = json!(speed.parse::<u64>().unwrap_or(0));
                            data["eta"] = json!(eta.parse::<i64>().unwrap_or(-1));
                            data["state"] = json!("Downloading");
                        }
                        ["RETRY"] => data["state"] = json!("Reconnecting"),
                        _ => {}
                    }
                }
            });
        }
        self.child = Some(child);
        Ok(())
    }

    fn control(&mut self, op: &str) -> ResultMsg<()> {
        let running = self.folder.join("running");
        let paused = self.folder.join("paused");
        match op {
            "openFolder" => {
                let dir = self.output.parent().ok_or("No containing folder")?;
                let program = if cfg!(windows) { "explorer.exe" }
                    else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                let mut child = Command::new(program).arg(dir).spawn().map_err(|_| "Folder unavailable")?;
                std::thread::spawn(move || { let _ = child.wait(); });
            }
            "continueDownload" => self.start("--recover", None)?,
            "pauseDownload" | "cancelDownload" => {
                if !paused.is_file() && !running.is_file() { return Err("No saved checkpoint yet"); }
                self.stop();
                if running.is_file() {
                    std::fs::rename(&running, &paused).map_err(|_| "Could not save pause state")?;
                }
                if op == "cancelDownload" && paused.is_file() {
                    let status = helper()?.arg("--cancel").arg(&self.output).env("SCORCH_JOB", paused)
                        .stdout(Stdio::null()).status().map_err(|_| "Could not cancel")?;
                    if !status.success() { return Err("Could not verify the partial files. Kept them."); }
                    self.update("Cancelled", false);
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
            if self.jobs.len() >= 64 { break; }
            if !dir.file_type().is_ok_and(|t| t.is_dir()) ||
                !dir.file_name().to_string_lossy().starts_with("job-") { continue; }
            let folder = dir.path();
            let running = folder.join("running");
            let paused = folder.join("paused");
            let ticket = if paused.is_file() { &paused } else { &running };
            if !ticket.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == 12320) { continue; }
            let mut path = [0u8;4096];
            use std::io::Read;
            if std::fs::File::open(ticket).and_then(|mut f| f.read_exact(&mut path)).is_err() { continue; }
            let Some(n) = path.iter().position(|&b| b == 0) else { continue };
            let Ok(name) = std::str::from_utf8(&path[..n]) else { continue };
            let path = PathBuf::from(name);
            if !path.is_absolute() || path.exists() { continue; }
            let mut job = Job::new(path, folder);
            if ticket == &running && (!self.available() || job.start("--recover", None).is_err()) {
                job.update("Stopped", false);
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
            if let Ok(data) = job.display.lock() {
                let mut item = data.clone();
                item["id"] = json!(id);
                item["registered"] = json!(job.folder.join("running").is_file() || job.folder.join("paused").is_file());
                items.push(item);
            }
        }
        Value::Array(items)
    }

    pub(super) fn control(&mut self, op: &str, id: Option<u64>) -> ResultMsg<()> {
        for job in &mut self.jobs { job.reap(); }
        if op == "continueDownload" && !self.available() { return Err("Four transfers already running"); }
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
