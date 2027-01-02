// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use crate::{median, save};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

const METRICS: [(&str, &str); 17] = [
    ("startupMs", "Start"),
    ("navigationMs", "Nav"),
    ("firstByteMs", "TTFB"),
    ("responseMs", "Transfer"),
    ("afterResponseMs", "To interactive"),
    ("loadMs", "Load"),
    ("firstPaintMs", "Paint"),
    ("fcpMs", "FCP"),
    ("cpuMs", "CPU"),
    ("initialRssMiB", "Blank RSS"),
    ("rssMiB", "RSS"),
    ("peakRssMiB", "Peak RSS"),
    ("threeTabRssMiB", "3 tabs"),
    ("tenTabRssMiB", "10 tabs"),
    ("scrollMedianMs", "Scroll p50"),
    ("scrollP95Ms", "Scroll p95"),
    ("assetRequests", "GETs"),
];
const PAIRS: [(&str, &str); 12] = [
    ("default", "baseline"),
    ("immediate", "default"),
    ("immediate", "baseline"),
    ("default", "servo"),
    ("combined", "servo"),
    ("combined", "default"),
    ("combined", "baseCombined"),
    ("baseCombined", "baseline"),
    ("default", "reference"),
    ("flow", "reference"),
    ("graph", "flow"),
    ("cache", "reference"),
];

fn paired(rows: &[(&Value, &Value)], key: &str) -> Value {
    let mut ratios = vec![];
    let mut deltas = vec![];
    for (a, b) in rows {
        if let (Some(x), Some(y)) = (b[key].as_f64(), a[key].as_f64()) {
            if x > 0.0 && y > 0.0 {
                ratios.push(x / y);
                deltas.push(x - y);
            }
        }
    }
    let n = ratios.len();
    if n == 0 {
        return json!({"n":0,"ratio":null,"warning":false});
    }
    let slower = deltas.iter().filter(|&&v| v > 0.0).count();
    let ratio = median(ratios);
    let delta = median(deltas);
    let floor = if key == "cpuMs" { 20.0 } else { 5.0 };
    json!({"n":n,"ratio":ratio,"medianDelta":delta,"slower":slower,
        "warning":n>=5 && ratio>=1.10 && delta>=floor && slower*5>=4*n})
}

fn compatible(a: &Value, b: &Value) -> bool {
    if a["size"] != b["size"] || a["titleHash"] != b["titleHash"] {
        return false;
    }
    if a["site"] == "atlas" {
        return a["pixels"] == b["pixels"];
    }
    let (Some(x), Some(y)) = (a["text"].as_f64(), b["text"].as_f64()) else {
        return false;
    };
    a["broken"].is_u64()
        && b["broken"].is_u64()
        && b["broken"].as_u64() <= a["broken"].as_u64()
        && a["images"] == b["images"]
        && (x - y).abs() <= x * 0.05
}

pub fn summarize(
    samples: &[Value],
    site: &str,
    state: &str,
    modes: &[&str],
    rounds: i32,
) -> Result<Value> {
    let mut lookup = BTreeMap::new();
    for r in samples
        .iter()
        .filter(|r| r["site"] == site && r["state"] == state)
    {
        let key = (
            i32::try_from(r["trial"].as_i64().context("Missing trial")?)?,
            r["mode"].as_str().context("Missing mode")?,
        );
        ensure!(lookup.insert(key, r).is_none(), "Duplicate trial");
    }
    let mut missing = vec![];
    for i in 0..rounds {
        for &m in modes {
            if !lookup.contains_key(&(i, m)) {
                missing.push(format!("{i}/{m}"));
            }
        }
    }
    let mut problems = vec![];
    if site == "atlas" {
        if !missing.is_empty() {
            problems.push("incomplete fixture");
        }
        let mut rows = lookup.values();
        if !rows
            .next()
            .is_some_and(|a| rows.all(|b| a["pixels"] == b["pixels"] && a["size"] == b["size"]))
        {
            problems.push("fixture screenshot mismatch");
        }
        if state == "first" && lookup.values().any(|r| r["assetRequests"] != 16) {
            problems.push("unexpected fresh-profile request count");
        }
        if state == "repeat"
            && samples.iter().filter(|r| r["site"] == site).any(|r| {
                lookup
                    .values()
                    .next()
                    .is_some_and(|x| x["pixels"] != r["pixels"])
            })
        {
            problems.push("first and repeat screenshots differ");
        }
    }
    let mut medians = json!({});
    for &m in modes {
        let rows: Vec<_> = lookup.values().filter(|r| r["mode"] == m).collect();
        medians[m] = json!({"n":rows.len()});
        for (k, _) in METRICS {
            let v: Vec<_> = rows.iter().filter_map(|r| r[k].as_f64()).collect();
            medians[m][k] = json!((!v.is_empty()).then(|| median(v)));
        }
    }
    let mut comparisons = json!({});
    for (candidate, control) in PAIRS {
        if !modes.contains(&candidate) || !modes.contains(&control) {
            continue;
        }
        let mut pairs = vec![];
        let mut rejected = vec![];
        let mut changed = vec![];
        for i in 0..rounds {
            if let (Some(&a), Some(&b)) = (lookup.get(&(i, control)), lookup.get(&(i, candidate))) {
                if a["pixels"] != b["pixels"] {
                    changed.push(i);
                }
                if compatible(a, b) {
                    pairs.push((a, b));
                } else {
                    rejected.push(i);
                }
            }
        }
        let mut metrics = json!({});
        for (k, _) in METRICS {
            if k != "assetRequests" {
                metrics[k] = paired(&pairs, k);
            }
        }
        comparisons[format!("{candidate}/{control}")] = json!({"n":pairs.len(),"incompatible":rejected,"differentPixels":changed,"metrics":metrics});
    }
    Ok(
        json!({"site":site,"state":state,"rounds":rounds,"medians":medians,
        "comparisons":comparisons,"missing":missing,"problems":problems}),
    )
}

const HEADER: &str = r###"<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Scorch | Browser comparison</title>
<style>
*{box-sizing:border-box}
body{margin:0 auto;padding:24px 16px 60px;max-width:920px;color:#132f3f;background:#f6f5f1;
font:16px/1.45 sans-serif;font-variant-numeric:tabular-nums}
header{border-top:5px solid #e45021;padding-top:16px}
h1{font:clamp(35px,6vw,56px)/1.1 Georgia,serif;margin:12px 0}
h2{margin:38px 0 8px;letter-spacing:-.03em}
small,footer{color:#506473}
small{font:600 12px monospace;letter-spacing:.04em}
table{width:100%;border-collapse:collapse;margin:10px 0 18px;background:white}
th,td{text-align:right;padding:9px 7px;border-bottom:1px solid #dde2e1;font-size:14px}
th{font-size:13px;color:#425c6c}
td:first-child,th:first-child{text-align:left}
tr.rep{background:#e2f3eb}
summary{cursor:pointer;padding:11px 0;font-weight:600}
details{border-bottom:1px solid #ccd4d8}
figure{margin:10px 0}img{width:100%;display:block;border:1px solid #d0d7da}
.shots{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr));gap:10px}
.alert{color:#96300c;background:#ffeadc;border-left:3px solid #e45021;padding:9px 12px}
footer{margin-top:34px;font-size:14px}p{margin:10px 0}
@media(max-width:460px){td,th{font-size:12px;padding:8px 4px}body{padding-inline:12px}}
</style>
<header><small>SCORCH / LINUX PRODUCTION</small><h1>Browser comparison</h1>
<p>Stock Servo and Scorch ran on one Linux host with software rendering.
After a warm-up round, each first visit started with a fresh profile.
The atlas also ran a second time in the same session.</p>
</header>"###;

fn number(v: &Value) -> String {
    v.as_f64().map_or_else(|| "–".into(), |v| format!("{v:.1}"))
}
fn change(v: &Value) -> String {
    if v["n"].as_u64().unwrap_or(0) < 5 {
        return "–".into();
    }
    format!("{:+.1}%", 100.0 * (v["ratio"].as_f64().unwrap() - 1.0))
}
fn len(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn checkpoint(
    dir: &Path,
    groups: &[Value],
    rows: &[Value],
    errors: &[Value],
    manifest: &Value,
) -> Result<()> {
    for (name, v) in [("summary", groups), ("samples", rows), ("errors", errors)] {
        save(dir.join(format!("{name}.json")), &json!(v))?;
    }
    save(dir.join("manifest.json"), manifest)
}

pub fn publish(
    dir: &Path,
    groups: &[Value],
    rows: &[Value],
    errors: &[Value],
    manifest: &Value,
) -> Result<()> {
    checkpoint(dir, groups, rows, errors, manifest)?;
    let mut md=String::from("# Scorch and stock Servo\n\nMedians in ms, RSS in MiB, GETs in requests. CPU and RSS cover the main process. Blank RSS follows session creation. Peak RSS is the process high-water mark through navigation. 3 and 10 tabs show RSS after verified Atlas loads following the repeat visit. Start ends at WebDriver readiness. Nav includes WebDriver overhead. FCP is first contentful paint. Positive paired changes mean higher cost.\n");
    let mut html = String::from(HEADER);
    let uploads = "Default uses pixel buffer objects on Mesa software rendering. Immediate uses the same build with direct texture uploads. Both keep native RGB conversion enabled on supported CPUs. Compare immediate/default to isolate uploads and default/baseline to check the proposed release.";
    writeln!(md, "\n{uploads}")?;
    write!(html, "<p>{uploads}</p>")?;
    if let Some(sha) = manifest["baselineCommit"].as_str() {
        let short: String = sha
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(12)
            .collect();
        let label = format!(
            "Baseline runs {short} with defaults. baseCombined runs the same revision with Flow, Graph and Cache."
        );
        writeln!(md, "\n{label}")?;
        write!(html, "<p>{label}</p>")?;
    }
    let timing = "TTFB measures navigation to first byte. Transfer ends at responseEnd. To interactive runs from responseEnd to domInteractive. Load ends at loadEventEnd. Scroll p50 and p95 measure 48 animation callback intervals in tab 10 while scrolling 1536 px down and back under software rendering. Missing timings stay blank.";
    writeln!(md, "\n{timing}")?;
    write!(html, "<p>{timing}</p>")?;
    html.push_str("<p>Nav measures navigation. Paint marks first paint. FCP marks first contentful paint. Times are medians in ms. A dash means insufficient data.</p>");
    for group in groups {
        let site = group["site"].as_str().unwrap();
        let state = group["state"].as_str().unwrap();
        writeln!(md, "\n## {site} / {state}\n")?;
        write!(
            html,
            "<h2>{} · {} visit</h2>",
            escape(if site == "atlas" {
                "Local colour atlas"
            } else {
                site
            }),
            escape(state)
        )?;
        let mut issues: Vec<_> = group["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_owned())
            .collect();
        let missing = len(&group["missing"]);
        if missing > 0 {
            issues.push(format!("{missing} missing visits"));
        }
        let med = group["medians"].as_object().unwrap();
        let keys: Vec<_> = METRICS
            .into_iter()
            .filter(|(k, _)| med.values().any(|m| !m[*k].is_null()))
            .collect();
        writeln!(
            md,
            "|Mode|n|{}|\n|---|---:|{}",
            keys.iter().map(|(_, v)| *v).collect::<Vec<_>>().join("|"),
            "---:|".repeat(keys.len())
        )?;
        for (m, row) in med {
            writeln!(
                md,
                "|{m}|{}|{}|",
                row["n"],
                keys.iter()
                    .map(|(k, _)| number(&row[*k]))
                    .collect::<Vec<_>>()
                    .join("|")
            )?;
        }
        for more in [false, true] {
            if more {
                html.push_str("<details><summary>Startup, CPU, memory and scrolling</summary><p>Start ends at WebDriver readiness. CPU covers navigation. RSS is main process memory in MiB. Blank RSS follows session creation. Peak RSS is cumulative through navigation. 3 and 10 tabs follow the repeat visit with verified Atlas loads. GETs count image requests.</p>");
            }
            html.push_str("<table><tr><th>Mode</th><th>n</th>");
            let primary = [
                "navigationMs",
                "firstByteMs",
                "responseMs",
                "afterResponseMs",
                "loadMs",
                "firstPaintMs",
                "fcpMs",
            ];
            let cols: Vec<_> = keys
                .iter()
                .copied()
                .filter(|(k, _)| primary.contains(k) != more)
                .collect();
            for (_, label) in &cols {
                write!(html, "<th>{label}</th>")?;
            }
            html.push_str("</tr>");
            for (m, row) in med {
                let class = if m == "default" { " class=\"rep\"" } else { "" };
                write!(
                    html,
                    "<tr{class}><td>{}</td><td>{}</td>",
                    escape(m),
                    row["n"]
                )?;
                for (k, _) in &cols {
                    write!(html, "<td>{}</td>", number(&row[*k]))?;
                }
                html.push_str("</tr>");
            }
            html.push_str("</table>");
            if more {
                html.push_str("</details>");
            }
        }
        html.push_str("<details><summary>Paired changes</summary><p>Positive values mean higher cost. Ratios require five matching pairs.</p><table><tr><th>Mode / control</th><th>Pairs</th><th>Nav</th><th>FCP</th><th>Nav delta (ms)</th><th>Slower nav pairs</th></tr>");
        writeln!(
            md,
            "\n|Candidate / control|Pairs|Nav|FCP|Changed screenshots|Nav delta (ms)|Slower nav pairs|\n|---|---:|---:|---:|---:|---:|---:|"
        )?;
        for (name, pair) in group["comparisons"].as_object().unwrap() {
            let n = format!("{}/{}", pair["n"], group["rounds"]);
            let timing = &pair["metrics"]["navigationMs"];
            let nav = change(timing);
            let delta = number(&timing["medianDelta"]);
            let slower = match (timing["slower"].as_u64(), timing["n"].as_u64()) {
                (Some(count), Some(total)) => format!("{count}/{total}"),
                _ => "–".into(),
            };
            let fcp = change(&pair["metrics"]["fcpMs"]);
            writeln!(
                md,
                "|{name}|{n}|{nav}|{fcp}|{}|{delta}|{slower}|",
                len(&pair["differentPixels"])
            )?;
            write!(
                html,
                "<tr><td>{}</td><td>{n}</td><td>{nav}</td><td>{fcp}</td><td>{delta}</td><td>{slower}</td></tr>",
                escape(name)
            )?;
            let bad = len(&pair["incompatible"]);
            if bad > 0 {
                issues.push(format!("{name} excluded {bad} mismatched pairs"));
            }
            for (k, label) in METRICS {
                let v = &pair["metrics"][k];
                if v["warning"] == true {
                    issues.push(format!(
                        "Review {name} {label} {} ({}/{} higher)",
                        change(v),
                        v["slower"],
                        v["n"]
                    ));
                }
            }
        }
        html.push_str("</table></details>");
        for issue in issues {
            writeln!(md, "\n- {issue}")?;
            write!(html, "<p class=\"alert\">{}</p>", escape(&issue))?;
        }
        if state == "first" {
            html.push_str(
                "<details><summary>First round screenshots</summary><div class=\"shots\">",
            );
            for r in rows.iter().filter(|r| {
                r["site"] == site
                    && r["state"] == state
                    && r["trial"] == 0
                    && matches!(
                        r["mode"].as_str(),
                        Some("servo" | "default" | "combined" | "baseline")
                    )
            }) {
                let mode = escape(r["mode"].as_str().unwrap());
                let data = STANDARD.encode(fs::read(dir.join(r["screenshot"].as_str().unwrap()))?);
                write!(html,"<figure><figcaption>{mode}</figcaption><img alt=\"{mode} screenshot\" src=\"data:image/png;base64,{data}\"></figure>")?;
            }
            html.push_str("</div></details>");
        }
    }
    let revision = manifest["revision"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(12)
        .collect::<String>();
    write!(html,"<footer>Servo is unmodified. Default runs Scorch as shipped. Reference uses scalar RGBA transforms and the original paint path for other operations. Flow and Cache build on reference. Graph includes Flow. Combined enables Flow, Graph and Cache with the default renderer. Hosted runners and live pages vary. These tests do not measure GPU speed or display FPS.<p>Servo revision {}</p></footer></html>",escape(&revision))?;
    writeln!(md,"\n{} unsuccessful visits. A dash marks unavailable data or fewer than five pairs. See the artifact for screenshots and raw samples.",errors.len())?;
    fs::write(dir.join("report.md"), md)?;
    fs::write(dir.join("Scorch-comparison.html"), html)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(site: &str, n: i32) -> Vec<Value> {
        let mut out = vec![];
        for i in 0..n {
            for m in ["servo", "default"] {
                out.push(json!({"site":site,"mode":m,"trial":i,"state":"first","pixels":"abc","size":[800,600],"titleHash":"title",
                "text":900,"broken":0,"images":16,"assetRequests":16,"navigationMs":if m=="default" {120} else {100},"fcpMs":8,"screenshot":"local.png"}));
            }
        }
        out
    }
    #[test]
    fn noise_and_insufficient_samples() {
        let cpu = |v: &[i32]| {
            let a = json!({"cpuMs":100});
            let items: Vec<_> = v.iter().map(|x| json!({"cpuMs":x})).collect();
            paired(&items.iter().map(|b| (&a, b)).collect::<Vec<_>>(), "cpuMs")
        };
        assert_eq!(cpu(&[140, 140, 140, 140, 80])["warning"], true);
        for v in [
            &[140; 4][..],
            &[111; 6],
            &[150, 80, 150, 80, 150],
            &[0, 200],
        ] {
            assert_eq!(cpu(v)["warning"], false);
        }
        assert!(cpu(&[0])["ratio"].is_null());
    }
    fn summary(r: &[Value], n: i32) -> Result<Value> {
        summarize(
            r,
            r[0]["site"].as_str().unwrap(),
            "first",
            &["servo", "default"],
            n,
        )
    }
    #[test]
    fn baseline_pairs_are_distinct_from_stock() {
        let mut samples = rows("atlas", 1);
        let mut base = samples[0].clone();
        base["mode"] = json!("baseline");
        base["navigationMs"] = json!(150);
        samples.push(base);
        let modes = ["servo", "baseline", "default"];
        let g = summarize(&samples, "atlas", "first", &modes, 1).unwrap();
        let pairs = &g["comparisons"];
        let base_ratio = &pairs["default/baseline"]["metrics"]["navigationMs"];
        let stock_ratio = &pairs["default/servo"]["metrics"]["navigationMs"];
        assert_eq!(base_ratio["ratio"], 0.8);
        assert_eq!(stock_ratio["ratio"], 1.2);
    }
    #[test]
    fn repeat_visits_compare_uploads_on_the_same_build() {
        let mut samples = rows("atlas", 1);
        samples[0]["mode"] = json!("baseline");
        let mut direct = samples[1].clone();
        direct["mode"] = json!("immediate");
        direct["navigationMs"] = json!(150);
        samples.push(direct);
        for sample in &mut samples {
            sample["state"] = json!("repeat");
            sample["assetRequests"] = json!(0);
        }
        let modes = ["default", "immediate", "baseline"];
        let group = summarize(&samples, "atlas", "repeat", &modes, 1).unwrap();
        let pairs = &group["comparisons"];
        let ratio = |name: &str| pairs[name]["metrics"]["navigationMs"]["ratio"].as_f64();
        assert_eq!(ratio("immediate/default"), Some(1.25));
        assert_eq!(ratio("default/baseline"), Some(1.2));
        assert_eq!(ratio("immediate/baseline"), Some(1.5));
    }

    #[test]
    fn compare_combined_with_the_same_settings_on_base() {
        let mut samples = rows("atlas", 1);
        for (i, mode) in ["baseCombined", "combined"].into_iter().enumerate() {
            samples[i]["mode"] = json!(mode);
            samples[i]["tenTabRssMiB"] = json!(200 - i * 20);
            samples[i]["scrollP95Ms"] = json!(20 - i * 5);
        }
        let modes = ["baseCombined", "combined"];
        let g = summarize(&samples, "atlas", "first", &modes, 1).unwrap();
        let metrics = &g["comparisons"]["combined/baseCombined"]["metrics"];
        assert_eq!(metrics["tenTabRssMiB"]["ratio"], 0.9);
        assert_eq!(metrics["scrollP95Ms"]["ratio"], 0.75);
        assert_eq!(metrics["scrollMedianMs"]["n"], 0);
    }

    #[test]
    fn pair_by_round() {
        let mut r = rows("servo.org", 6);
        r[0]["navigationMs"] = json!(1200);
        r[1]["navigationMs"] = json!(1440);
        r[2]["navigationMs"] = json!(300);
        r[3]["titleHash"] = json!("changed");
        r[5]["pixels"] = json!("animation");
        r.reverse();
        let g = summary(&r, 6).unwrap();
        let p = &g["comparisons"]["default/servo"];
        assert_eq!(p["incompatible"], json!([1]));
        assert_eq!(p["differentPixels"], json!([2]));
        assert_eq!(p["metrics"]["navigationMs"]["n"], 5);
        assert_eq!(p["metrics"]["navigationMs"]["ratio"], 1.2);
        assert_eq!(change(&p["metrics"]["navigationMs"]), "+20.0%");
    }
    #[test]
    fn pair_only_measured_memory_samples() {
        let mut samples = rows("atlas", 2);
        samples[0]["peakRssMiB"] = json!(120);
        samples[1]["peakRssMiB"] = json!(90);
        samples[2]["peakRssMiB"] = json!(100);
        let group = summary(&samples, 2).unwrap();
        let metrics = &group["comparisons"]["default/servo"]["metrics"];
        assert_eq!(metrics["peakRssMiB"]["n"], 1);
        assert_eq!(metrics["peakRssMiB"]["ratio"], 0.75);
        assert!(metrics["threeTabRssMiB"]["ratio"].is_null());
        assert!(metrics.get("assetRequests").is_none());
    }
    #[test]
    fn exclude_changed_live_visits() {
        for (k, v) in [
            ("text", json!(50)),
            ("images", json!(0)),
            ("size", json!([300, 200])),
            ("broken", json!(1)),
        ] {
            let mut r = rows("servo.org", 1);
            r[1][k] = v;
            assert_eq!(
                summary(&r, 1).unwrap()["comparisons"]["default/servo"]["n"],
                0
            );
        }
    }
    #[test]
    fn reject_bad_fixture() {
        let mut r = rows("atlas", 1);
        r.push(r[0].clone());
        assert!(summary(&r, 1).is_err());
        r.pop();
        r[1]["pixels"] = json!("different");
        r[1]["assetRequests"] = json!(0);
        let g = summary(&r, 2).unwrap();
        assert_eq!(len(&g["problems"]), 3);
        assert_eq!(g["comparisons"]["default/servo"]["n"], 0);
    }
    #[test]
    fn offline_page() {
        let dir = tempfile::tempdir().unwrap();
        let r = rows("atlas", 1);
        fs::write(dir.path().join("local.png"), "png").unwrap();
        publish(
            dir.path(),
            &[summary(&r[..1], 1).unwrap()],
            &r[..1],
            &[],
            &json!({"revision":"abcdef"}),
        )
        .unwrap();
        let page = fs::read_to_string(dir.path().join("Scorch-comparison.html")).unwrap();
        assert!(
            page.contains("data:image/png;base64,cG5n")
                && page.contains("incomplete fixture")
                && !page.contains("<script")
        );
    }
}
