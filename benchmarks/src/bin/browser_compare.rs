// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use anyhow::{ensure, Context, Result};
use clap::Parser;
use scorch_bench::{
    digest, local_get, markers, merge, process_memory, report, verify_flow, Browser, Env, Fixture,
    SITES,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const MODES: [&str; 8] = [
    "servo",
    "reference",
    "flow",
    "graph",
    "cache",
    "default",
    "combined",
    "baseline",
];
const LIVE: [&str; 4] = ["servo", "default", "combined", "baseline"];
const SCRIPT: &str = r##"if (!window.scorchSettled) return null;
if (document.readyState !== 'complete' || !document.body) return null;
const paint = performance.getEntriesByType('paint');
const nav = performance.getEntriesByType('navigation')[0];
const at = name => paint.find(e => e.name === name)?.startTime ?? null;
const images = Array.from(document.images);
const box = document.querySelector('figure')?.getBoundingClientRect();
return {origin: location.origin, title: document.title,
  text: document.body.innerText.length, images: images.length,
  decoded: images.filter(i => i.complete && i.naturalWidth > 0).length,
  broken: images.filter(i => i.complete && i.currentSrc && !i.naturalWidth).length,
  swatches: images.filter(i => i.naturalWidth === 32 && i.naturalHeight === 32).length,
  figureWidth: box?.width ?? null,
  firstPaintMs: at('first-paint'), fcpMs: at('first-contentful-paint'),
  firstByteMs: nav?.responseStart || null,
  responseMs: nav?.responseStart && nav.responseEnd > nav.responseStart
    ? nav.responseEnd - nav.responseStart : null,
  afterResponseMs: nav?.responseEnd && nav.domInteractive > nav.responseEnd
    ? nav.domInteractive - nav.responseEnd : null,
  loadMs: nav?.loadEventEnd || null};
"##;
fn features(m: &str) -> &'static [&'static str] {
    match m {
        "servo" | "reference" | "default" | "baseline" => &[],
        "flow" => &["FLOW"],
        "graph" => &["FLOW", "GRAPH"],
        "cache" => &["CACHE"],
        "combined" => &["FLOW", "GRAPH", "CACHE"],
        _ => unreachable!(),
    }
}

fn environment(m: &str) -> Env {
    let mut env = Env::from([("LIBGL_ALWAYS_SOFTWARE".into(), "1".into())]);
    if m != "servo" {
        let painter = if matches!(m, "default" | "combined" | "baseline") {
            "optimized"
        } else {
            "reference"
        };
        env.insert("SCORCH_BENCH_RENDER".into(), painter.into());
        env.insert("SCORCH_BENCH_POLICIES".into(), "1".into());
        env.insert("SCORCH_BENCH_FLOW".into(), "1".into());
        for k in features(m) {
            env.insert(format!("SCORCH_EXPERIMENTAL_{k}"), "1".into());
        }
    }
    env
}

fn proof(m: &str, log: &str) -> Result<Value> {
    let env = environment(m);
    let render = env.get("SCORCH_BENCH_RENDER").map(String::as_str);
    ensure!(
        markers(log, "Scorch Render benchmark: ").collect::<BTreeSet<_>>()
            == render.into_iter().collect(),
        "Unexpected Render path"
    );
    let mut out = verify_flow(
        if features(m).contains(&"FLOW") {
            "ignite-flow"
        } else {
            "stock-flow"
        },
        log,
    )?;
    out["render"] = json!(render.unwrap_or("stock"));
    for (k, msg) in [
        ("GRAPH", "Scorch Graph: ranked resource"),
        ("CACHE", "Scorch Cache: partitioned key"),
    ] {
        ensure!(
            log.contains(msg) == features(m).contains(&k),
            "Unexpected {k} path"
        );
        out[k] = json!(log.contains(msg));
    }
    Ok(out)
}

fn ticks(stat: &str) -> Result<u64> {
    let mut fields = stat
        .rsplit_once(')')
        .context("Missing comm")?
        .1
        .split_whitespace();
    let user = fields.nth(11).context("Missing utime")?.parse::<u64>()?;
    Ok(user + fields.next().context("Missing stime")?.parse::<u64>()?)
}

fn verify(row: &mut Value, origin: &str, local: bool) -> Result<()> {
    ensure!(
        row["origin"] == origin
            && row["title"].as_str().is_some_and(|s| !s.trim().is_empty())
            && row["text"].as_u64().unwrap_or(0) >= 50,
        "Missing document or unexpected origin"
    );
    if local {
        ensure!(
            row["title"] == "Colour atlas"
                && row["swatches"] == 16
                && row["images"] == 16
                && row["figureWidth"].as_f64() == Some(203.0)
                && row["broken"] == 0,
            "Incorrect fixture images or geometry"
        );
    }
    for k in ["firstPaintMs", "fcpMs", "loadMs"] {
        if !row[k].as_f64().is_some_and(|n| n > 0.0) {
            row[k] = Value::Null;
        }
    }
    ensure!(
        !local || (!row["firstPaintMs"].is_null() && !row["fcpMs"].is_null()),
        "Missing fixture paint timing"
    );
    Ok(())
}

struct Case<'a> {
    site: &'a str,
    origin: &'a str,
    dir: &'a Path,
    hz: f64,
}
impl Case<'_> {
    fn settled(&self, browser: &Browser, local: bool) -> Result<Value> {
        browser.execute(
            "window.scorchSettled=false; requestAnimationFrame(()=>requestAnimationFrame(()=>window.scorchSettled=true)); return true;",
            json!([]),
        )?;
        let mut row = browser.wait(SCRIPT, 12)?;
        verify(&mut row, self.origin, local)?;
        Ok(row)
    }

    // Run only after the measured first and repeat visits. Extra tabs
    // must never change a timing, screenshot or cache request count.
    fn three_tabs(&self, browser: &Browser) -> Result<f64> {
        ensure!(browser.tab_count()? == 1, "Unexpected initial tab count");
        for n in 2..=3 {
            browser.open_tab()?;
            browser.navigate(&format!("{}/atlas?visit=tab{n}", self.origin), 10)?;
            self.settled(browser, true)?;
            ensure!(browser.tab_count()? == n, "Incorrect tab count");
        }
        Ok(process_memory(browser.pid())["VmRSS"]
            .as_f64()
            .context("Missing tab RSS")?
            / 1024.0)
    }

    fn visit(&self, binary: &Path, m: &str, trial: i32) -> Result<Vec<Value>> {
        let browser = Browser::open(binary, binary.parent().unwrap(), environment(m), None)?;
        let initial_rss = process_memory(browser.pid())["VmRSS"]
            .as_f64()
            .context("Missing initial RSS")?
            / 1024.0;
        let site = self.site;
        let local = site == "atlas";
        let mut rows = vec![];
        let cpu = || {
            ticks(&fs::read_to_string(format!(
                "/proc/{}/stat",
                browser.pid()
            ))?)
        };
        let assets = || -> Result<i64> {
            Ok(local_get(&format!("{}/asset-count", self.origin))?
                .trim()
                .parse()?)
        };
        for state in states(site) {
            let url = if local {
                format!("{}/atlas?visit={state}", self.origin)
            } else {
                format!("{}/", self.origin)
            };
            let count = if local { assets()? } else { 0 };
            let start = cpu()?;
            let ms = browser.navigate(&url, 60)?;
            let cost = (cpu()? - start) as f64 * 1000.0 / self.hz;
            let memory = process_memory(browser.pid());
            let rss = memory["VmRSS"].as_f64().context("Missing RSS")? / 1024.0;
            let peak = memory["VmHWM"].as_f64().context("Missing peak RSS")? / 1024.0;
            let mut row = self.settled(&browser, local)?;
            let name = format!("{site}-{trial}-{m}-{state}.png");
            let (hash, size) = browser.capture(&self.dir.join(&name))?;
            if local {
                row["assetRequests"] = json!(assets()? - count);
            }
            let title = row.as_object_mut().unwrap().remove("title").unwrap();
            row["titleHash"] = json!(digest(title.as_str().unwrap().as_bytes()));
            merge(
                &mut row,
                json!({"navigationMs":ms,"cpuMs":cost,"rssMiB":rss,"screenshot":name,"pixels":hash,
                "size":size,"site":site,"trial":trial,"state":state,"mode":m,"startupMs":(state=="first").then_some(browser.startup)}),
            );
            row["peakRssMiB"] = json!(peak);
            if state == "first" {
                row["initialRssMiB"] = json!(initial_rss);
            }
            rows.push(row);
        }
        if local && LIVE.contains(&m) {
            let repeat = rows.last_mut().context("Missing repeat visit")?;
            match self.three_tabs(&browser) {
                Ok(rss) => repeat["threeTabRssMiB"] = json!(rss),
                Err(_) => {
                    repeat["threeTabRssMiB"] = Value::Null;
                    println!("::warning::Missing three-tab RSS for {m} round {trial}");
                }
            }
        }
        let evidence = proof(m, &browser.finish()?)?;
        for r in &mut rows {
            r["processProof"] = evidence.clone();
        }
        Ok(rows)
    }
}

fn states(site: &str) -> Vec<&'static str> {
    if site == "atlas" {
        vec!["first", "repeat"]
    } else {
        vec!["first"]
    }
}
fn order<'a>(modes: &[&'a str], index: i32) -> Vec<&'a str> {
    let mut v = modes.to_vec();
    if index >= 0 {
        if (index as usize / modes.len()) % 2 == 1 {
            v.reverse();
        }
        v.rotate_left(index as usize % modes.len());
    }
    v
}

#[derive(Parser)]
struct Args {
    #[arg(long)]
    servo: PathBuf,
    #[arg(long)]
    scorch: PathBuf,
    #[arg(long)]
    baseline: Option<PathBuf>,
    #[arg(long)]
    fixture: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    live: bool,
}

fn benchmark(
    a: &Args,
    local: &str,
    mut visit: impl FnMut(&Case<'_>, &Path, &str, i32) -> Result<Vec<Value>>,
) -> Result<()> {
    let dir = &a.output;
    fs::create_dir_all(dir)?;
    let stock = digest(&fs::read(&a.servo)?);
    let current = digest(&fs::read(&a.scorch)?);
    let mut sha = json!({"servo":stock, "scorch":current});
    ensure!(
        sha["servo"] != sha["scorch"],
        "Need distinct browser binaries"
    );
    if let Some(path) = &a.baseline {
        sha["baseline"] = json!(digest(&fs::read(path)?));
    }
    let hz = String::from_utf8(Command::new("getconf").arg("CLK_TCK").output()?.stdout)?
        .trim()
        .parse::<u64>()?;
    ensure!(hz > 0, "Invalid clock ticks");
    let mut manifest = json!({"revision":include_str!("../../../engine/servo-revision.txt").trim(),"sha256":sha,
        "commit":std::env::var("GITHUB_SHA").ok(),"machine":std::env::consts::ARCH,"runnerImage":std::env::var("ImageVersion").ok(),
        "cpuCount":std::thread::available_parallelism()?.get(),"clockTicksPerSecond":hz,"live":a.live,"softwareGL":true,"warmups":[]});
    let mut local_modes = &MODES[..];
    let mut live_modes = &LIVE[..];
    if a.baseline.is_none() {
        local_modes = &MODES[..MODES.len() - 1];
        live_modes = &LIVE[..LIVE.len() - 1];
    } else {
        manifest["baselineCommit"] = json!(std::env::var("SCORCH_BASELINE_SHA").ok());
    }
    for &mode in local_modes {
        manifest["features"][mode] = json!(features(mode));
    }
    let mut cases = vec![("atlas", local, local_modes, local_modes.len() as i32)];
    if a.live {
        for url in SITES {
            let origin = url.trim_end_matches('/');
            let rounds = 2 * live_modes.len() as i32;
            let site = origin.trim_start_matches("https://");
            cases.push((site, origin, live_modes, rounds));
        }
    }
    let (mut groups, mut rows, mut errors) = (vec![], Vec::<Value>::new(), vec![]);
    for (site, origin, modes, rounds) in cases {
        let case = Case {
            site,
            origin,
            dir,
            hz: hz as f64,
        };
        for i in -1..rounds {
            for mode in order(modes, i) {
                let bin = match mode {
                    "servo" => &a.servo,
                    "baseline" => a.baseline.as_ref().context("Missing baseline")?,
                    _ => &a.scorch,
                };
                match visit(&case, bin, mode, i) {
                    Ok(batch) => {
                        println!("{site} {i} {mode} {}", batch[0]["navigationMs"]);
                        if i < 0 {
                            manifest["warmups"].as_array_mut().unwrap().extend(batch);
                        } else {
                            rows.extend(batch);
                        }
                    }
                    Err(e) => {
                        // Only emit fixed diagnostics. Remote text and error bodies stay private.
                        let msg = e.to_string();
                        let reason = if [
                            "Missing ",
                            "Incorrect ",
                            "Unexpected ",
                            "Browser failed",
                            "Requested ",
                        ]
                        .iter()
                        .any(|prefix| msg.starts_with(*prefix))
                        {
                            msg.chars().take(120).collect::<String>()
                        } else {
                            "Browser visit failed".into()
                        };
                        let item = json!({"site":site,"mode":mode,"trial":i,"reason":reason});
                        println!("::warning::{site} {i} {mode} {reason}");
                        if i < 0 {
                            manifest["warmups"].as_array_mut().unwrap().push(item);
                        } else {
                            errors.push(item);
                        }
                    }
                }
                report::checkpoint(dir, &groups, &rows, &errors, &manifest)?;
            }
            if i >= 1 && !rows.iter().any(|r| r["site"] == site) {
                break;
            }
        }
        for state in states(site) {
            let g = report::summarize(&rows, site, state, modes, rounds)?;
            if g["missing"] != json!([]) {
                println!("::warning::Missing visits for {site} {state}");
            }
            for (label, pair) in g["comparisons"].as_object().unwrap() {
                if pair["incompatible"] != json!([]) {
                    println!("::warning::Incompatible visits for {site} {state} {label}");
                }
                for (k, v) in pair["metrics"].as_object().unwrap() {
                    if v["warning"] == true {
                        println!(
                            "::warning::Review {site} {state} {label} {k} +{:.1}% across {} pairs",
                            100.0 * (v["ratio"].as_f64().unwrap() - 1.0),
                            v["n"]
                        );
                    }
                }
            }
            groups.push(g);
        }
        report::publish(dir, &groups, &rows, &errors, &manifest)?;
        ensure!(
            groups.iter().all(|g| g["problems"] == json!([])),
            "Fixture validation failed. Inspect errors.json and screenshots."
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let a = Args::parse();
    let fixture = Fixture::start(&a.fixture)?;
    benchmark(&a, &fixture.origin, |case, bin, m, i| case.visit(bin, m, i))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mode_isolation() {
        for m in MODES {
            let e = environment(m);
            assert_eq!(e["LIBGL_ALWAYS_SOFTWARE"], "1");
            for k in ["GRAPH", "FLOW", "CACHE"] {
                assert_eq!(
                    e.contains_key(&format!("SCORCH_EXPERIMENTAL_{k}")),
                    match k {
                        "GRAPH" => matches!(m, "graph" | "combined"),
                        "FLOW" => matches!(m, "flow" | "graph" | "combined"),
                        _ => matches!(m, "cache" | "combined"),
                    }
                );
            }
            if m == "servo" {
                assert_eq!(e.len(), 1);
            } else {
                assert_eq!(
                    e["SCORCH_BENCH_RENDER"] == "optimized",
                    matches!(m, "default" | "combined" | "baseline")
                );
            }
        }
    }
    #[test]
    fn balanced_rotation() {
        for modes in [&LIVE[..], &MODES[..]] {
            for j in 0..modes.len() {
                assert_eq!(
                    (0..modes.len())
                        .map(|i| order(modes, i as i32)[j])
                        .collect::<BTreeSet<_>>()
                        .len(),
                    modes.len()
                );
            }
        }
        assert_eq!(
            (0..8)
                .map(|i| order(&LIVE, i))
                .collect::<BTreeSet<_>>()
                .len(),
            8
        );
    }
    #[test]
    fn verify_policy_paths() {
        let render = "Scorch Render benchmark: optimized\n";
        let flow =
            "Scorch Flow benchmark: profile=tuned\nScorch Flow benchmark: admitted wait_us=7\n";
        let graph = "Scorch Graph: ranked resource\n";
        let cache = "Scorch Cache: partitioned key\n";
        let all = format!("{render}{flow}{graph}{cache}");
        assert_eq!(proof("servo", "").unwrap()["render"], "stock");
        assert_eq!(environment("baseline"), environment("default"));
        assert_eq!(proof("baseline", render).unwrap()["render"], "optimized");
        assert_eq!(proof("combined", &all).unwrap()["flowProcessAdmissions"], 1);
        for item in [flow, graph, cache, render] {
            assert!(proof("combined", &all.replace(item, "")).is_err());
        }
        for m in ["servo", "reference"] {
            assert!(proof(m, render).is_err());
        }
        for item in [flow, graph, cache] {
            assert!(proof("default", &format!("{render}{item}")).is_err());
        }
    }
    #[test]
    fn linux_cpu_ticks() {
        assert_eq!(
            ticks("12 (a ) b) S 1 2 3 4 5 6 7 8 9 10 31 16 9").unwrap(),
            47
        );
    }
    #[test]
    fn geometry_and_paint() {
        let mut a = json!({"origin":"http://localhost","title":"Colour atlas","text":99,"images":16,"swatches":16,"figureWidth":203,"broken":0,"firstPaintMs":11,"fcpMs":12,"loadMs":null});
        verify(&mut a, "http://localhost", true).unwrap();
        for key in [
            "origin",
            "images",
            "broken",
            "fcpMs",
            "firstPaintMs",
            "figureWidth",
        ] {
            let mut b = a.clone();
            b[key] = Value::Null;
            assert!(verify(&mut b, "http://localhost", true).is_err());
        }
    }
    #[test]
    fn warmup_separation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let args = Args {
            servo: root.join("servo"),
            scorch: root.join("scorch"),
            baseline: None,
            output: root.into(),
            fixture: root.join("unused"),
            live: false,
        };
        fs::write(&args.servo, "a").unwrap();
        fs::write(&args.scorch, "b").unwrap();
        fs::write(root.join("sample.png"), "png").unwrap();
        benchmark(&args,"http://localhost",|_,_,m,i|{
        Ok(states("atlas").into_iter().map(|s|json!({"mode":m,"state":s,"site":"atlas","trial":i,"pixels":"x","size":[800,600],
            "assetRequests":16,"navigationMs":if i<0 {9999} else {100},"screenshot":"sample.png"})).collect())
    }).unwrap();
        let read =
            |p: &str| serde_json::from_slice::<Value>(&fs::read(root.join(p)).unwrap()).unwrap();
        let manifest = read("manifest.json");
        let warm = manifest["warmups"].as_array().unwrap();
        assert_eq!(warm.len(), 14);
        assert!(warm.iter().all(|r| r["trial"] == -1));
        let rows = read("samples.json");
        assert_eq!(rows.as_array().unwrap().len(), 98);
        assert!(rows
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["navigationMs"] == 100));
        assert!(!read("summary.json").to_string().contains("9999"));
    }
}
