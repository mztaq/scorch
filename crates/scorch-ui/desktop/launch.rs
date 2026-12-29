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

#[derive(Default)]
pub(super) struct Launcher {
    child: Option<Child>,
    display: Arc<Mutex<Value>>,
}

impl Launcher {
    pub(super) fn snapshot(&mut self) -> Value {
        if let Some(child) = &mut self.child {
            if let Ok(Some(status)) = child.try_wait() {
                self.child = None;
                if let Ok(mut data) = self.display.lock() {
                    data["active"] = json!(false);
                    data["state"] = json!(if status.success() { "Saved" } else {
                        "Stopped. Check the link and output path before resuming."
                    });
                }
            }
        }
        self.display.lock().map(|v| v.clone()).unwrap_or_default()
    }

    pub(super) fn pause(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let result = child.wait();
            if let Ok(mut data) = self.display.lock() {
                data["active"] = json!(false);
                data["state"] = json!(if result.is_ok_and(|s| s.success()) { "Saved" } else { "Paused" });
            }
        }
    }

    pub(super) fn launch(&mut self, url: Option<Url>) -> Result<(), &'static str> {
        self.snapshot();
        if self.child.is_some() { return Err("Pause the current download first"); }
        let helper = std::env::current_exe().map_err(|_| "Browser path unavailable")?
            .with_file_name(if cfg!(windows) { "scorch-get.exe" } else { "scorch-get" });
        if !helper.is_file() { return Err("Install scorch-get beside the browser executable"); }
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = dirs::download_dir() { dialog = dialog.set_directory(folder); }
        let output: PathBuf = if url.is_some() {
            let Some(path) = dialog.set_title("Save download as").set_file_name("download.bin").save_file()
                else { return Ok(()) };
            path
        } else {
            let Some(path) = dialog.set_title("Select your saved .scorch checkpoint")
                .add_filter("Scorch checkpoint", &["scorch"]).pick_file()
                else { return Ok(()) };
            if path.extension().and_then(|v| v.to_str()) != Some("scorch") {
                return Err("Choose a .scorch file");
            }
            path.with_extension("")
        };
        if output.exists() { return Err("Choose a new filename. Existing files are kept."); }
        if cfg!(windows) && !output.as_os_str().to_string_lossy().is_ascii() {
            return Err("This build needs an ASCII output path on Windows");
        }
        let mut cmd = Command::new(helper);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.arg(if url.is_some() { "--stdin" } else { "--resume" })
            .arg(&output).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
            .map_err(|_| "Could not launch scorch-get")?;
        if let (Some(url), Some(mut pipe)) = (url, child.stdin.take()) {
            if pipe.write_all(url.as_str().as_bytes()).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Could not send the download link");
            }
        }
        self.display = Arc::new(Mutex::new(json!({
            "active":true, "state":"Connecting", "done":0, "total":0,
            "name":output.file_name().unwrap_or_default().to_string_lossy()
        })));
        let display = self.display.clone();
        if let Some(pipe) = child.stdout.take() {
            std::thread::spawn(move || {
                let mut parts = [0u64; 8];
                for line in io::BufReader::new(pipe).lines().map_while(Result::ok) {
                    let Ok(mut data) = display.lock() else { break };
                    if data["active"] != true { break; }
                    let fields: Vec<_> = line.split_ascii_whitespace().collect();
                    match fields.as_slice() {
                        ["START", lanes, total] => {
                            data["total"] = json!(total.parse::<u64>().unwrap_or(0));
                            data["lanes"] = json!(lanes);
                            data["state"] = json!(if *total == "0" { "Single stream · restarts from zero" } else { "Downloading" });
                        }
                        ["LIMIT", lanes] => data["lanes"] = json!(lanes),
                        ["PART", lane, bytes] => {
                            if let Ok(index) = lane.parse::<usize>() && let Some(slot) = parts.get_mut(index) {
                                *slot = bytes.parse().unwrap_or(0);
                                data["done"] = json!(parts.iter().sum::<u64>());
                                if data["total"] != 0 { data["state"] = json!("Downloading"); }
                            }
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
}

impl Drop for Launcher {
    fn drop(&mut self) { self.pause(); }
}
