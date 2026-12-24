// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use anyhow::{ensure, Result};
use clap::Parser;
use scorch_bench::{median, merge, save, text::flow_env, verify_flow, Browser, BrowserArgs, SITES};
use serde_json::{json, Value};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    browser: BrowserArgs,
}

fn validate(site: &str, a: &Value, b: &Value) -> Result<()> {
    for r in [a, b] {
        ensure!(
            r["origin"] == site.trim_end_matches('/')
                && r["title"].as_str().is_some_and(|s| !s.trim().is_empty())
                && r["text"].as_u64().unwrap_or(0) >= 50
                && r["broken"].is_u64(),
            "Unexpected document"
        );
    }
    ensure!(
        a["title"] == b["title"] && a["broken"].as_u64() >= b["broken"].as_u64(),
        "Title or image regression"
    );
    Ok(())
}

fn main() -> Result<()> {
    let args = Args::parse().browser;
    std::fs::create_dir_all(&args.output)?;
    let mut rows = vec![];
    for site in SITES {
        let mut ratios = vec![];
        for i in 0..4 {
            let mut modes = ["stock-flow", "ignite-flow"];
            if i % 2 == 1 {
                modes.reverse();
            }
            let mut pair = json!({});
            for m in modes {
                let b = Browser::open(&args.binary, &args.cwd, flow_env(m), None)?;
                let ms = b.navigate(site, 90)?;
                let mut row=b.wait(r##"
if (document.readyState !== 'complete') return null;
const nav = performance.getEntriesByType?.('navigation')?.[0];
return {origin: location.origin, title: document.title,
  text: document.body?.innerText?.length || 0, images: document.images.length,
  broken: Array.from(document.images).filter(i => i.complete && i.currentSrc && !i.naturalWidth).length,
  loadMs: nav?.loadEventEnd || null, protocol: nav?.nextHopProtocol || null};
"##,45)?;
                merge(&mut row, verify_flow(m, &b.finish()?)?);
                merge(&mut row, json!({"trial":i,"mode":m,"navigationMs":ms}));
                pair[m] = row.clone();
                rows.push(row);
                save(args.output.join("site-summary.json"), &json!(rows))?;
            }
            validate(site, &pair["stock-flow"], &pair["ignite-flow"])?;
            ratios.push(
                pair["ignite-flow"]["navigationMs"].as_f64().unwrap()
                    / pair["stock-flow"]["navigationMs"].as_f64().unwrap(),
            );
        }
        println!(
            "{site} median paired navigation time ratio {}",
            median(ratios)
        );
    }
    Ok(())
}

#[test]
fn require_usable_document() {
    let site = SITES[0];
    let a = json!({"origin":"https://servo.org","title":"Servo","text":100,"broken":0});
    validate(site, &a, &a).unwrap();
    for (k, v) in [
        ("origin", json!("https://other")),
        ("title", json!("")),
        ("broken", json!(1)),
        ("text", json!(2)),
    ] {
        let mut b = a.clone();
        b[k] = v;
        assert!(validate(site, &a, &b).is_err());
    }
}
