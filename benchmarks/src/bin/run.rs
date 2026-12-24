// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
use anyhow::{ensure, Result};
use clap::Parser;
use scorch_bench::{save, text::*, BrowserArgs, Fixture};
use serde_json::{json, Value};
use std::fs;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    browser: BrowserArgs,
    #[arg(long)]
    fixture: std::path::PathBuf,
    #[arg(long)]
    revision: String,
    #[arg(long, default_value_t = 7)]
    runs: usize,
    #[arg(long, conflicts_with = "compare_flow")]
    compare_text_backends: bool,
    #[arg(long)]
    compare_flow: bool,
}

fn main() -> Result<()> {
    let a = Args::parse();
    let (flow, text) = (a.compare_flow, a.compare_text_backends);
    ensure!(
        (1..=100).contains(&a.runs) && (!(flow || text) || a.runs >= 5),
        "Use 1 to 100 trials and at least five for comparisons"
    );
    let dir = &a.browser.output;
    fs::create_dir_all(dir)?;
    let modes: &[&str] = if flow {
        &FLOW
    } else if text {
        &["scalar", "native"]
    } else {
        &["stock"]
    };
    let log = |m: &str| {
        dir.join(if m == "stock" {
            "servo.log".to_owned()
        } else {
            format!("servo-{m}.log")
        })
    };
    for m in modes {
        fs::write(log(m), "")?;
    }
    let mut samples = vec![];
    let mut proofs = json!({});
    let result = (|| -> Result<()> {
        let fixture = Fixture::start(&a.fixture)?;
        let url = format!("{}/{}", fixture.origin, if flow { "?flow=1" } else { "" });
        if text {
            for &m in modes {
                let path = dir.join(format!("servo-{m}-proof.log"));
                fs::write(&path, "")?;
                proofs[m] = pair(&a.browser, &url, &path, 0, m, true)?[0]["textCallProof"].clone();
                println!("Verified {m} text hook calls {}", proofs[m]);
            }
        }
        for i in 0..a.runs {
            let mut order = modes.to_vec();
            if flow {
                order.rotate_left(i % modes.len());
            }
            if (if flow { i / modes.len() } else { i }) % 2 == 1 {
                order.reverse();
            }
            for m in order {
                samples.extend(pair(&a.browser, &url, &log(m), i, m, false)?);
                println!("Validated trial {}/{} ({m})", i + 1, a.runs);
            }
        }
        Ok(())
    })();
    let mut report = json!({"schema":4,"engine":if text||flow {"scorch-overlay"} else {"stock-servo"},
        "revision":a.revision,"platform":std::env::consts::OS,"machine":std::env::consts::ARCH,
        "cpuCount":std::thread::available_parallelism()?.get(),"requestedPairs":a.runs,
        "complete":samples.len()==2*a.runs*modes.len(),"samples":samples});
    let key = if flow {
        "pairedFlowLatencyRatios"
    } else {
        "pairedTextSpeedups"
    };
    if flow || text {
        for &m in modes {
            report["summary"][m] = summarize(&samples, m);
        }
        report[key] = comparison(&samples, flow);
        if text {
            report["textCallProofs"] = proofs;
        } else {
            let processes: Vec<Value> = samples
                .iter()
                .filter(|r| r["state"] == "fresh-process")
                .map(|r| {
                    let mut row = json!({});
                    for k in [
                        "trial",
                        "mode",
                        "flowProcessAdmissions",
                        "flowProcessWaitUs",
                        "flowProcessWaitP95Us",
                        "flowProcessWaitMaxUs",
                    ] {
                        row[k] = r[k].clone();
                    }
                    row
                })
                .collect();
            report["flowProcesses"] = json!(processes);
        }
    } else {
        report["summary"] = summarize(&samples, "stock");
    }
    save(dir.join("results.json"), &report)?;
    result?;
    println!("{:#}", report["summary"]);
    if text || flow {
        println!("{:#}", report[key]);
        if flow {
            println!("{:#}", report["flowProcesses"]);
        }
        require(&report[key], flow)?;
    }
    Ok(())
}
