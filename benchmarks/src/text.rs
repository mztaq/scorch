// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use crate::{markers, median, merge, p95, verify_flow, Browser, BrowserArgs, Env};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const SCRIPT: &str = r##"
const r = window.scorchResult;
if (!r || document.readyState !== 'complete') return null;
const images = Array.from(document.images);
if (images.some(i => !i.complete)) return null;
const nav = performance.getEntriesByType
  ? performance.getEntriesByType('navigation')[0] : null;
return Object.assign({}, r, {
  imageCount: images.length,
  imagesOk: images.every(i => i.naturalWidth === 32 && i.naturalHeight === 32),
  loadMs: nav && nav.loadEventEnd > 0 ? nav.loadEventEnd - nav.startTime : null
});
"##;
const CASES: [(&str, u64, u64, u64); 4] = [
    ("ascii4k", 4096, 4096, 4096),
    ("mixed4k", 4096, 409 * 5, 4090),
    ("ascii64k", 256, 65536, 65536),
    ("mixed64k", 256, 6553 * 5, 65530),
];
const STATES: [&str; 2] = ["fresh-process", "repeat-navigation"];
pub const FLOW: [&str; 3] = ["stock-flow", "legacy-flow", "ignite-flow"];
const METRICS: [&str; 6] = [
    "webdriverNavigationMs",
    "domMs",
    "layoutMs",
    "computeMs",
    "loadMs",
    "flowImageMs",
];

fn text_metrics() -> impl Iterator<Item = String> {
    CASES
        .into_iter()
        .map(|(name, ..)| format!("text_{name}_ns_per_read"))
}

fn validate(row: &mut Value, flow: bool) -> Result<()> {
    ensure!(
        row["cells"] == 256
            && row["imageCount"] == 16
            && row["imagesOk"] == true
            && row["width"].as_f64() == Some(64.0)
            && row["color"] == "rgb(12, 34, 56)"
            && row["sum"] == (0..200000).map(|n| n % 97).sum::<i32>(),
        "Incorrect fixture content"
    );
    for k in ["domMs", "layoutMs", "computeMs"] {
        ensure!(row[k].as_f64().is_some_and(|v| v >= 0.0), "Invalid {k}");
    }
    ensure!(
        row.get("flowFixture").map_or(Some(false), Value::as_bool) == Some(flow),
        "Wrong fixture"
    );
    if flow {
        ensure!(
            row["textCases"] == json!({}) && row["flowImageMs"].as_f64().is_some_and(|v| v >= 0.0),
            "Invalid Flow measurements"
        );
        return Ok(());
    }
    ensure!(
        row["textCases"]
            .as_object()
            .context("Missing text cases")?
            .len()
            == 4,
        "Unexpected text cases"
    );
    for (name, min, units, _) in CASES {
        let case = &row["textCases"][name];
        let n = case["reads"].as_u64().context("Invalid reads")?;
        let ms = case["ms"].as_f64().context("Invalid time")?;
        ensure!(
            (min..=16777216).contains(&n)
                && n % 8 == 0
                && case["checksum"] == n * units + n / 8 * 448,
            "Incorrect reads or checksum for {name}"
        );
        ensure!(
            ms >= 0.0 && (ms >= 100.0 || n == 16777216),
            "Short sample for {name}"
        );
        row[format!("text_{name}_ns_per_read")] =
            json!((ms >= 100.0).then_some(ms * 1e6 / n as f64));
    }
    Ok(())
}

fn backend<'a>(mode: &str, log: &'a str) -> Result<&'a str> {
    let names: BTreeSet<_> = markers(log, "Scorch text benchmark backend: ").collect();
    ensure!(names.len() == 1, "Missing or mixed backend proof");
    let name = *names.first().unwrap();
    ensure!(
        matches!(
            (mode, name),
            ("scalar", "BloodScalar") | ("native", "Avx2" | "Neon")
        ),
        "Unexpected text backend for {mode}"
    );
    Ok(name)
}

fn calls(rows: &[Value], log: &str) -> Result<Value> {
    let mut counts = BTreeMap::<u64, u64>::new();
    for s in markers(log, "Scorch text benchmark calls: ") {
        let mut words = s.split_whitespace();
        let size = words.next().context("Missing size")?.parse()?;
        let n = words.next().context("Missing count")?.parse::<u64>()?;
        ensure!(words.next().is_none(), "Invalid text proof");
        let entry = counts.entry(size).or_default();
        *entry = (*entry).max(n);
    }
    for (name, _, _, size) in CASES {
        let expected = rows
            .iter()
            .map(|r| r["textCases"][name]["reads"].as_u64().unwrap() / 8)
            .sum::<u64>();
        ensure!(
            counts.get(&size).copied().unwrap_or(0) >= 1u64 << expected.ilog2(),
            "Missing call milestone for {name}"
        );
    }
    Ok(json!(counts))
}

pub fn flow_env(mode: &str) -> Env {
    let mut env = Env::from([("SCORCH_BENCH_FLOW".into(), "1".into())]);
    if mode != "stock-flow" {
        env.insert("SCORCH_EXPERIMENTAL_FLOW".into(), "1".into());
        env.insert(
            "SCORCH_BENCH_FLOW_PROFILE".into(),
            (if mode == "legacy-flow" {
                "legacy"
            } else {
                "tuned"
            })
            .into(),
        );
    }
    env
}

pub fn pair(
    args: &BrowserArgs,
    url: &str,
    log: &Path,
    index: usize,
    mode: &str,
    proof: bool,
) -> Result<Vec<Value>> {
    let flow = FLOW.contains(&mode);
    let mut env = Env::new();
    if flow {
        env = flow_env(mode);
    } else if mode != "stock" {
        env.insert("SCORCH_BENCH_TEXT_BACKEND".into(), mode.into());
        if proof {
            env.insert("SCORCH_BENCH_TEXT_PROOF".into(), "1".into());
        }
    }
    let browser = Browser::open(&args.binary, &args.cwd, env, Some(log))?;
    let mut rows = Vec::new();
    for state in STATES {
        if state == STATES[1] {
            browser.navigate("about:blank", 45)?;
        }
        let ms = browser.navigate(url, 45)?;
        let mut row = browser.wait(SCRIPT, 45)?;
        validate(&mut row, flow)?;
        merge(
            &mut row,
            json!({"trial":index,"state":state,"webdriverNavigationMs":ms}),
        );
        rows.push(row);
    }
    let messages = browser.finish()?;
    if mode != "stock" {
        let mut fields = if flow {
            verify_flow(mode, &messages)?
        } else {
            json!({"backend":backend(mode,&messages)?})
        };
        fields["mode"] = json!(mode);
        if proof {
            fields["textCallProof"] = calls(&rows, &messages)?;
        }
        for row in &mut rows {
            merge(row, fields.clone());
        }
    }
    Ok(rows)
}

pub fn summarize(rows: &[Value], mode: &str) -> Value {
    let mut out = json!({});
    for state in STATES {
        out[state] = json!({});
        for k in METRICS.into_iter().map(str::to_owned).chain(text_metrics()) {
            let v: Vec<_> = rows
                .iter()
                .filter(|r| r["state"] == state && (mode == "stock" || r["mode"] == mode))
                .filter_map(|r| r[&k].as_f64())
                .collect();
            if !v.is_empty() {
                out[state][k] = json!({"n":v.len(),"median":median(v.clone()),"p95":p95(v)});
            }
        }
    }
    out
}

pub fn comparison(rows: &[Value], flow: bool) -> Value {
    let mut out = json!({});
    let pairs = &[(FLOW[0], FLOW[1]), (FLOW[0], FLOW[2]), (FLOW[1], FLOW[2])];
    let modes: &[(&str, &str)] = if flow { pairs } else { &[("scalar", "native")] };
    for state in STATES {
        for &(a, b) in modes {
            let mut result = json!({});
            let metrics: Vec<_> = if flow {
                ["webdriverNavigationMs", "loadMs", "flowImageMs"]
                    .map(String::from)
                    .to_vec()
            } else {
                text_metrics().collect()
            };
            for key in metrics {
                let mut ratios = vec![];
                for row in rows
                    .iter()
                    .filter(|r| r["state"] == state && r["mode"] == a)
                {
                    let other = rows.iter().find(|r| {
                        r["state"] == state && r["mode"] == b && r["trial"] == row["trial"]
                    });
                    if let (Some(x), Some(y)) =
                        (row[&key].as_f64(), other.and_then(|r| r[&key].as_f64()))
                    {
                        if x > 0.0 && y > 0.0 {
                            ratios.push(if flow { y / x } else { x / y });
                        }
                    }
                }
                let mut entry = json!({"n":ratios.len()});
                if ratios.len() >= 5 {
                    entry[if flow {
                        "medianLatencyRatio"
                    } else {
                        "medianSpeedup"
                    }] = json!(median(ratios));
                } else if !flow {
                    entry["reason"] = json!("insufficient resolved pairs");
                }
                result[key] = entry;
            }
            if flow {
                out[state][format!("{b}/vs/{a}")] = result;
            } else {
                out[state] = result;
            }
        }
    }
    out
}

pub fn require(pairs: &Value, flow: bool) -> Result<()> {
    for state in STATES {
        if flow {
            for name in [
                "legacy-flow/vs/stock-flow",
                "ignite-flow/vs/stock-flow",
                "ignite-flow/vs/legacy-flow",
            ] {
                for key in ["webdriverNavigationMs", "flowImageMs"] {
                    ensure!(
                        pairs[state][name][key]["n"].as_u64().unwrap_or(0) >= 5,
                        "Unresolved Flow comparison {state}/{name}/{key}"
                    );
                }
            }
        } else {
            for k in text_metrics() {
                ensure!(
                    pairs[state][&k]["n"].as_u64().unwrap_or(0) >= 5,
                    "Unresolved text comparison {state}/{k}"
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentiles() {
        let rows: Vec<_> = (1..=20)
            .map(|i| json!({"state":STATES[0],"domMs":i}))
            .collect();
        assert_eq!(
            summarize(&rows, "stock")[STATES[0]]["domMs"],
            json!({"n":20,"median":10.5,"p95":19.0})
        );
    }
    #[test]
    fn absent_optional_metrics() {
        let r = summarize(&[json!({"state":STATES[1],"loadMs":null})], "stock");
        assert!(r[STATES[1]].get("loadMs").is_none());
    }
    #[test]
    fn reject_wrong_page() {
        assert!(validate(&mut json!({"cells":2}), false).is_err());
    }
    #[test]
    fn receiver_workload() {
        let script = r###"
const fs = require("fs");
const vm = require("vm");
let time = 0;
const counts = new Map();
class CharacterData {
  constructor(data) { this.data = data; }
  get length() {
    time += 0.025;
    counts.set(this, (counts.get(this) || 0) + 1);
    return this.data.length;
  }
}
function element() {
  return {
    children: [],
    appendChild(child) {
      if (child.fragment) this.children.push(...child.children);
      else this.children.push(child);
    },
    get firstElementChild() { return this.children[0]; },
    getBoundingClientRect() { return {width: 64}; }
  };
}
const window = {};
const grid = element();
vm.runInNewContext(fs.readFileSync(process.argv[1], "utf8"), {
  window, CharacterData, URLSearchParams, location: {search: ""},
  performance: {now: () => time},
  getComputedStyle: () => ({color: "rgb(12, 34, 56)"}),
  document: {
    getElementById: () => grid,
    createElement: element,
    createDocumentFragment: () => ({...element(), fragment: true}),
    createTextNode: data => new CharacterData(data)
  }
});
if (counts.size !== 32) throw Error("expected eight distinct receivers per text case");
console.log(JSON.stringify({...window.scorchResult, imageCount: 16, imagesOk: true,
  observedReads: [...counts.values()]}));
"###;
        let output = std::process::Command::new("node")
            .args(["-e", script, "fixtures/workload.js"])
            .output();
        if output
            .as_ref()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            && std::env::var_os("CI").is_none()
        {
            return;
        }
        let output = output.unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut row: Value = serde_json::from_slice(&output.stdout).unwrap();
        validate(&mut row, false).unwrap();
        for (i, (name, ..)) in CASES.into_iter().enumerate() {
            for j in 0..8 {
                assert_eq!(
                    row["observedReads"][8 * i + j],
                    row["textCases"][name]["reads"].as_u64().unwrap() / 8
                );
            }
        }
    }
    #[test]
    fn checksums_and_resolution() {
        let mut row = json!({"cells":256,"imageCount":16,"imagesOk":true,"width":64,"color":"rgb(12, 34, 56)",
        "sum":(0..200000).map(|i|i%97).sum::<i32>(),"domMs":1,"layoutMs":2,"computeMs":3});
        for (name, n, units, _) in CASES {
            row["textCases"][name] = json!({"reads":n,"ms":100,"checksum":n*units+n/8*448});
        }
        validate(&mut row, false).unwrap();
        for (name, n, ..) in CASES {
            assert_eq!(row[format!("text_{name}_ns_per_read")], 1e8 / n as f64);
        }
        let n = 16777216u64;
        row["textCases"]["ascii64k"] = json!({"reads":n,"ms":2,"checksum":n*65536+n/8*448});
        validate(&mut row, false).unwrap();
        assert!(row["text_ascii64k_ns_per_read"].is_null());
        row["textCases"]["mixed4k"]["checksum"] = json!(0);
        assert!(validate(&mut row, false).is_err());
        merge(
            &mut row,
            json!({"textCases":{},"flowFixture":true,"flowImageMs":40}),
        );
        validate(&mut row, true).unwrap();
        assert!(validate(&mut row, false).is_err());
    }
    #[test]
    fn backend_proof() {
        for name in ["BloodScalar", "Avx2", "Neon", "Unknown"] {
            let log = format!("Scorch text benchmark backend: {name}\n");
            assert_eq!(backend("scalar", &log).is_ok(), name == "BloodScalar");
            assert_eq!(
                backend("native", &log).is_ok(),
                matches!(name, "Avx2" | "Neon")
            );
        }
        assert!(backend("native", "").is_err());
        assert!(backend(
            "native",
            "Scorch text benchmark backend: Avx2\nScorch text benchmark backend: Neon"
        )
        .is_err());
    }
    #[test]
    fn flow_proof() {
        let log="Scorch Flow benchmark: profile=tuned\nScorch Flow benchmark: admitted wait_us=50\nScorch Flow benchmark: admitted wait_us=3";
        let proof = verify_flow(FLOW[2], log).unwrap();
        assert_eq!(
            proof,
            json!({"flowProcessAdmissions":2,"flowProcessWaitUs":53,"flowProcessWaitP95Us":50,"flowProcessWaitMaxUs":50})
        );
        assert_eq!(
            verify_flow(FLOW[1], &log.replace("tuned", "legacy")).unwrap(),
            proof
        );
        for mode in FLOW {
            assert_eq!(verify_flow(mode, log).is_ok(), mode == FLOW[2]);
            assert_eq!(verify_flow(mode, "").is_ok(), mode == FLOW[0]);
        }
        assert!(verify_flow(FLOW[2], &log.replace("=50", "=-1")).is_err());
    }
    #[test]
    fn reject_hoisted_getters() {
        let mut r = json!({});
        let mut log = String::new();
        for (name, _, _, size) in CASES {
            r["textCases"][name]["reads"] = json!(4096);
            log += &format!("Scorch text benchmark calls: {size} 1024\n");
        }
        let rows = [r.clone(), r];
        assert_eq!(calls(&rows, &log).unwrap()["65530"], 1024);
        assert!(calls(&rows, &log.replace("65530 1024", "65530 16")).is_err());
        assert!(calls(&rows, "").is_err());
    }
    fn flow_rows() -> Vec<Value> {
        let mut rows = vec![];
        for state in STATES {
            for i in 0..7 {
                for (mode, ms) in FLOW.into_iter().zip([100, 160, 110]) {
                    rows.push(json!({"state":state,"trial":i,"mode":mode,"loadMs":ms,"flowImageMs":10,"webdriverNavigationMs":50}));
                }
            }
        }
        rows
    }
    #[test]
    fn paired_latency() {
        let pairs = &comparison(&flow_rows(), true)[STATES[0]];
        assert_eq!(
            pairs["legacy-flow/vs/stock-flow"]["loadMs"]["medianLatencyRatio"],
            1.6
        );
        assert_eq!(
            pairs["ignite-flow/vs/legacy-flow"]["loadMs"]["medianLatencyRatio"],
            110.0 / 160.0
        );
    }
    #[test]
    fn require_navigation_and_images() {
        for key in ["flowImageMs", "webdriverNavigationMs"] {
            let mut r = flow_rows();
            require(&comparison(&r, true), true).unwrap();
            for i in [0, 3, 6] {
                r[i][key] = json!(0);
            }
            assert!(require(&comparison(&r, true), true).is_err());
        }
    }
    #[test]
    fn paired_speedups() {
        let mut rows = vec![];
        for state in STATES {
            for (i, (a, b)) in [(8, 2), (30, 10), (12, 0), (8, 2), (30, 10), (7, 2)]
                .into_iter()
                .enumerate()
            {
                for (m, x) in [("scalar", a), ("native", b)] {
                    let mut r = json!({"state":state,"trial":i,"mode":m});
                    for key in text_metrics() {
                        r[key] = json!(x);
                    }
                    rows.push(r);
                }
            }
        }
        let key = text_metrics().next().unwrap();
        let data = comparison(&rows, false);
        require(&data, false).unwrap();
        assert_eq!(data[STATES[0]][&key], json!({"n":5,"medianSpeedup":3.5}));
        rows.pop();
        let data = comparison(&rows, false);
        assert_eq!(
            data[STATES[1]][key],
            json!({"n":4,"reason":"insufficient resolved pairs"})
        );
        assert!(require(&data, false).is_err());
    }
}
