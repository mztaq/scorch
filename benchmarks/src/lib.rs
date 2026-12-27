// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub mod report;
pub mod text;
pub const SITES: [&str; 2] = ["https://servo.org/", "https://www.w3.org/"];
pub type Env = BTreeMap<String, String>;

#[derive(clap::Args)]
pub struct BrowserArgs {
    #[arg(long)]
    pub binary: PathBuf,
    #[arg(long)]
    pub cwd: PathBuf,
    #[arg(long)]
    pub output: PathBuf,
}

pub fn save(path: impl AsRef<Path>, data: &Value) -> Result<()> {
    Ok(fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(data)?),
    )?)
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn median(mut values: Vec<f64>) -> f64 {
    assert!(!values.is_empty());
    values.sort_by(f64::total_cmp);
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.0
}

pub fn p95(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[(95 * values.len()).div_ceil(100) - 1]
}

pub fn merge(row: &mut Value, fields: Value) {
    row.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
}

pub fn markers<'a>(log: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    log.lines()
        .filter_map(move |line| line.split_once(key).map(|(_, s)| s.trim()))
}

pub fn verify_flow(mode: &str, log: &str) -> Result<Value> {
    let profiles: BTreeSet<_> = markers(log, "Scorch Flow benchmark: profile=").collect();
    let mut waits = markers(log, "Scorch Flow benchmark: admitted wait_us=")
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    let expected = match mode {
        "stock-flow" => BTreeSet::new(),
        "legacy-flow" => BTreeSet::from(["legacy"]),
        "ignite-flow" => BTreeSet::from(["tuned"]),
        _ => anyhow::bail!("Unknown Flow mode"),
    };
    ensure!(
        profiles == expected && waits.is_empty() == expected.is_empty(),
        "Requested {mode} but observed {} admissions or unexpected profile",
        waits.len()
    );
    waits.sort_unstable();
    let n = waits.len();
    Ok(
        json!({"flowProcessAdmissions":n, "flowProcessWaitUs":waits.iter().sum::<u64>(),
        "flowProcessWaitP95Us": if n==0 {0} else {waits[(95*n).div_ceil(100)-1]},
        "flowProcessWaitMaxUs": waits.last().copied().unwrap_or(0)}),
    )
}

pub fn process_memory(pid: u32) -> Value {
    let mut out = json!({});
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    for line in status.lines() {
        if let Some((key, val)) = line.split_once(':') {
            if matches!(key, "VmRSS" | "VmHWM") {
                if let Some(kib) = val
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    out[key] = json!(kib);
                }
            }
        }
    }
    out
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Fixture {
    pub origin: String,
    _child: Process,
}

impl Fixture {
    pub fn start(path: &Path) -> Result<Self> {
        let mut child = Process(
            Command::new(path.canonicalize()?)
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let mut line = String::new();
        BufReader::new(child.0.stdout.take().unwrap()).read_line(&mut line)?;
        let port: u16 = line.trim().parse()?;
        let origin = format!("http://127.0.0.1:{port}");
        ensure!(
            local_get(&format!("{origin}/health"))? == "ok",
            "Fixture unhealthy"
        );
        Ok(Self {
            origin,
            _child: child,
        })
    }
}

pub fn local_get(url: &str) -> Result<String> {
    ensure!(
        url.starts_with("http://127.0.0.1:"),
        "Expected local fixture"
    );
    Ok(ureq::AgentBuilder::new()
        .redirects(0)
        .build()
        .get(url)
        .timeout(Duration::from_secs(3))
        .call()?
        .into_string()?)
}

fn request(url: &str, method: &str, body: Value, timeout: u64) -> Result<Value> {
    let req = ureq::AgentBuilder::new()
        .redirects(0)
        .build()
        .request(method, url)
        .set("Content-Type", "application/json")
        .timeout(Duration::from_secs(timeout));
    let response = if body.is_null() {
        req.call()?
    } else {
        req.send_json(body)?
    };
    let mut result: Value = response.into_json()?;
    if result.get("value").is_some() {
        result = result["value"].take();
    }
    ensure!(result.get("error").is_none(), "WebDriver error");
    Ok(result)
}

pub struct Browser {
    child: Process,
    _profile: tempfile::TempDir,
    session: String,
    log: File,
    start_offset: u64,
    pub startup: f64,
}

impl Browser {
    pub fn open(binary: &Path, cwd: &Path, env: Env, log: Option<&Path>) -> Result<Self> {
        let profile = tempfile::tempdir()?;
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let base = format!("http://127.0.0.1:{port}");
        let log = match log {
            Some(path) => File::options()
                .create(true)
                .read(true)
                .append(true)
                .open(path)?,
            None => tempfile::tempfile()?,
        };
        let start_offset = log.metadata()?.len();
        let mut cmd = Command::new(binary.canonicalize()?);
        for (k, _) in std::env::vars_os() {
            if ["SCORCH_", "IGNITE_", "GITHUB_", "ACTIONS_", "RUNNER_"]
                .iter()
                .any(|prefix| k.to_string_lossy().starts_with(*prefix))
            {
                cmd.env_remove(k);
            }
        }
        cmd.current_dir(cwd)
            .envs(env)
            .arg("--headless")
            .arg(format!("--webdriver={port}"))
            .arg("--config-dir")
            .arg(profile.path())
            .arg("about:blank")
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?);
        let start = Instant::now();
        let mut child = Process(cmd.spawn()?);
        loop {
            ensure!(
                child.0.try_wait()?.is_none() && start.elapsed().as_secs() < 60,
                "Browser failed to start"
            );
            if request(&format!("{base}/status"), "GET", Value::Null, 2)
                .is_ok_and(|v| v["ready"] == true)
            {
                break;
            }
            sleep(Duration::from_millis(5));
        }
        let startup = start.elapsed().as_secs_f64() * 1000.0;
        let value = request(
            &format!("{base}/session"),
            "POST",
            json!({"capabilities":{"alwaysMatch":{},"firstMatch":[{}]}}),
            45,
        )?;
        let id = value["sessionId"].as_str().context("Missing session")?;
        Ok(Self {
            child,
            _profile: profile,
            session: format!("{base}/session/{id}"),
            log,
            start_offset,
            startup,
        })
    }
    pub fn pid(&self) -> u32 {
        self.child.0.id()
    }
    pub fn open_tab(&self) -> Result<()> {
        let tab = request(
            &format!("{}/window/new", self.session),
            "POST",
            json!({"type":"tab"}),
            8,
        )?;
        ensure!(tab["type"] == "tab", "Missing tab");
        let handle = tab["handle"].as_str().context("Missing tab handle")?;
        let window = format!("{}/window", self.session);
        request(&window, "POST", json!({"handle":handle}), 8)?;
        ensure!(
            request(&window, "GET", Value::Null, 5)? == handle,
            "Incorrect tab selected"
        );
        Ok(())
    }
    pub fn tab_count(&self) -> Result<usize> {
        let tabs = request(
            &format!("{}/window/handles", self.session),
            "GET",
            Value::Null,
            5,
        )?;
        let handles = tabs.as_array().context("Missing tab list")?;
        let unique: BTreeSet<_> = handles.iter().filter_map(Value::as_str).collect();
        ensure!(unique.len() == handles.len(), "Incorrect tab list");
        Ok(unique.len())
    }
    pub fn navigate(&self, url: &str, timeout: u64) -> Result<f64> {
        let start = Instant::now();
        request(
            &format!("{}/url", self.session),
            "POST",
            json!({"url":url}),
            timeout,
        )?;
        Ok(start.elapsed().as_secs_f64() * 1000.0)
    }
    pub fn execute(&self, script: &str, args: Value) -> Result<Value> {
        request(
            &format!("{}/execute/sync", self.session),
            "POST",
            json!({"script":script,"args":args}),
            45,
        )
    }
    pub fn wait(&self, script: &str, timeout: u64) -> Result<Value> {
        let start = Instant::now();
        loop {
            let row = self.execute(script, json!([]))?;
            if !row.is_null() && row != false {
                return Ok(row);
            }
            ensure!(
                start.elapsed().as_secs() < timeout,
                "Timed out waiting for page"
            );
            sleep(Duration::from_millis(100));
        }
    }
    pub fn screenshot(&self) -> Result<Vec<u8>> {
        let data = request(
            &format!("{}/screenshot", self.session),
            "GET",
            Value::Null,
            45,
        )?;
        Ok(STANDARD.decode(data.as_str().context("No screenshot")?)?)
    }
    pub fn capture(&self, path: &Path) -> Result<(String, [u32; 2])> {
        let png = self.screenshot()?;
        fs::write(path, &png)?;
        let image = image::load_from_memory(&png)?.into_rgb8();
        let mut colors = BTreeSet::new();
        for p in image.pixels() {
            colors.insert(p.0);
            if colors.len() == 3 {
                break;
            }
        }
        ensure!(
            image.width() >= 128 && image.height() >= 128 && colors.len() >= 3,
            "Blank or small screenshot"
        );
        Ok((digest(image.as_raw()), [image.width(), image.height()]))
    }
    pub fn finish(mut self) -> Result<String> {
        let _ = request(&self.session, "DELETE", Value::Null, 2);
        let _ = self.child.0.kill();
        self.child.0.wait()?;
        self.log.seek(SeekFrom::Start(self.start_offset))?;
        let mut buf = Vec::new();
        self.log.read_to_end(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }
}
