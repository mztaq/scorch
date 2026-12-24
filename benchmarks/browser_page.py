# SPDX-License-Identifier: MPL-2.0
"""Offline, script-free mobile view of the same measurements as summary.json."""
from base64 import b64encode
from html import escape

from browser_report import METRICS

HEADER = """<!doctype html>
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
</header>"""


def table(medians, keys):
    parts = ["<table><tr><th>Mode</th><th>n</th>"]
    parts.extend(f"<th>{METRICS[k]}</th>" for k in keys)
    parts.append("</tr>")
    for mode, vals in medians.items():
        style = ' class="rep"' if mode == "default" else ""
        parts.append(f"<tr{style}><td>{escape(mode)}</td><td>{vals['n']}</td>")
        for key in keys:
            value = vals[key]
            parts.append("<td>" + ("–" if value is None else f"{value:.1f}") + "</td>")
        parts.append("</tr>")
    return "".join(parts) + "</table>"


def page(output, groups, rows, manifest):
    parts = [HEADER, "<p>Nav measures navigation. Paint marks the first paint. FCP marks the "
             "first contentful paint. Times are medians in ms. A dash means insufficient data.</p>"]
    for group in groups:
        site, state = group["site"], group["state"]
        title = "Local colour atlas" if site == "atlas" else site
        parts.append(f"<h2>{escape(title)} · {escape(state)} visit</h2>")
        problems = list(group["problems"])
        if group["missing"]:
            problems.append(f"{len(group['missing'])} missing visits")
        for name, pair in group["comparisons"].items():
            if pair["incompatible"]:
                problems.append(f"{name} excluded {len(pair['incompatible'])} mismatched pairs")
            for key, item in pair["metrics"].items():
                if item["warning"]:
                    problems.append(f"{name} {METRICS[key]} +{item['ratio'] - 1:.1%} · review")
        parts.extend(f'<p class="alert">{escape(msg)}</p>' for msg in problems)
        medians = group["medians"]
        parts.append(table(medians, ("navigationMs", "firstPaintMs", "fcpMs")))
        parts.append("<details><summary>Startup, CPU and memory</summary><p>Start ends when WebDriver "
                     "is ready. CPU covers navigation. RSS measures resident memory in MiB after "
                     "navigation. Both cover the main process. GETs count image requests at the server.</p>")
        keys = [key for key in ("startupMs", "cpuMs", "rssMiB", "assetRequests")
                if any(m[key] is not None for m in medians.values())]
        parts.append(table(medians, keys) + "</details>")
        parts.append("<details><summary>Paired changes</summary><p>Positive values mean higher cost. "
                     "Only comparable rounds enter each ratio. At least five pairs are required.</p>"
                     "<table><tr><th>Mode / control</th><th>Pairs</th><th>Nav</th><th>FCP</th></tr>")
        for name, pair in group["comparisons"].items():
            parts.append(f"<tr><td>{escape(name)}</td><td>{pair['n']}/{group['rounds']}</td>")
            for key in ("navigationMs", "fcpMs"):
                item = pair["metrics"][key]
                value = f"{item['ratio'] - 1:+.1%}" if item["n"] >= 5 else "–"
                parts.append(f"<td>{value}</td>")
            parts.append("</tr>")
        parts.append("</table></details>")
        if state != "first":
            continue
        shots = [r for r in rows if r["site"] == site and r["state"] == state
                 and r["mode"] in ("servo", "default", "combined") and r["trial"] == 0]
        if shots:
            parts.append('<details><summary>First round screenshots</summary><div class="shots">')
            for row in shots:
                name = escape(row["mode"])
                data = b64encode((output / row["screenshot"]).read_bytes()).decode()
                parts.append(f'<figure><figcaption>{name}</figcaption>'
                             f'<img alt="{name} screenshot" src="data:image/png;base64,{data}"></figure>')
            parts.append("</div></details>")
    parts.append("<footer>Servo is unmodified. Default is Scorch as shipped in this prototype. "
                 "Reference uses Scorch with the original paint path. Flow and Cache build on reference. "
                 "Graph includes Flow. Combined enables Flow, Graph and Cache with the default renderer. "
                 "Live pages and hosted runners vary. These tests measure neither GPU speed nor display FPS."
                 f"<p>Servo revision {escape(manifest['revision'][:12])}</p></footer></html>")
    (output / "Scorch-comparison.html").write_text("\n".join(parts))
