# SPDX-License-Identifier: MPL-2.0
"""Paired browser comparisons. Keep remote failures separate from fixture failures."""
import json
import math
from statistics import median

METRICS = {
    "startupMs": "Start", "navigationMs": "Nav", "firstPaintMs": "Paint",
    "fcpMs": "FCP", "cpuMs": "CPU", "rssMiB": "RSS", "assetRequests": "GETs",
}
# Candidate, control. The reference is Scorch with original Servo paint paths.
PAIRS = (("default", "servo"), ("combined", "servo"), ("combined", "default"),
         ("default", "reference"), ("flow", "reference"), ("graph", "flow"),
         ("cache", "reference"))


def paired(rows, metric):
    values = [(b.get(metric), a.get(metric)) for a, b in rows]
    good = [(x, y) for x, y in values if x is not None and y is not None
            and math.isfinite(x) and math.isfinite(y) and x > 0 and y > 0]
    if not good:
        return {"n": 0, "ratio": None, "warning": False}
    ratio = median(x / y for x, y in good)
    delta = median(x - y for x, y in good)
    floor = 20 if metric == "cpuMs" else 5
    slower = sum(x > y for x, y in good)
    # Advisory only. A runner spike or a sub-tick difference is weak evidence.
    warning = (len(good) >= 5 and ratio >= 1.10 and delta >= floor
               and slower >= .8 * len(good))
    return {"n": len(good), "ratio": ratio, "medianDelta": delta,
            "slower": slower, "warning": warning}


def compatible(a, b):
    if a["size"] != b["size"] or a["titleHash"] != b["titleHash"]:
        return False
    if a["site"] == "atlas":
        return a["pixels"] == b["pixels"]
    # A changed live page invalidates the pair, even if navigation is faster.
    return (b["broken"] <= a["broken"] and b["images"] == a["images"]
            and abs(a["text"] - b["text"]) <= .05 * a["text"])


def summarize(rows, site, state, modes, rounds):
    lookup = {(r["trial"], r["mode"]): r for r in rows}
    if len(lookup) != len(rows):
        raise ValueError("Duplicate trial")
    missing = [f"{i}/{m}" for i in range(rounds) for m in modes if (i, m) not in lookup]
    problems = []
    if site == "atlas":
        if missing:
            problems.append("incomplete fixture")
        if len({(r["pixels"], tuple(r["size"])) for r in rows}) != 1:
            problems.append("fixture screenshot mismatch")
        if state == "first" and any(r["assetRequests"] != 16 for r in rows):
            problems.append("unexpected fresh-profile request count")
    medians = {}
    for mode in modes:
        samples = [r for r in rows if r["mode"] == mode]
        result = {"n": len(samples)}
        for key in METRICS:
            nums = [r[key] for r in samples if r.get(key) is not None]
            result[key] = median(nums) if nums else None
        medians[mode] = result
    comparisons = {}
    for candidate, control in PAIRS:
        if candidate not in modes or control not in modes:
            continue
        pairs = []
        rejected = []
        changed = []
        for i in range(rounds):
            a, b = lookup.get((i, control)), lookup.get((i, candidate))
            if not a or not b:
                continue
            if a["pixels"] != b["pixels"]:
                changed.append(i)
            if compatible(a, b):
                pairs.append((a, b))
            else:
                rejected.append(i)
        comparisons[candidate + "/" + control] = {
            "n": len(pairs), "incompatible": rejected, "differentPixels": changed,
            "metrics": {key: paired(pairs, key) for key in METRICS if key != "assetRequests"}}
    return {"site": site, "state": state, "rounds": rounds, "medians": medians,
            "comparisons": comparisons, "missing": missing, "problems": problems}


def markdown(groups, errors):
    lines = ["# Scorch and stock Servo", "",
             "Medians in ms, except RSS in MiB and image GET counts. CPU and RSS cover the main process.",
             "Start ends at WebDriver readiness. Nav includes WebDriver overhead. FCP is first contentful paint.",
             "Ratios use matching rounds only. Positive changes mean a higher cost. Live pages vary.", ""]
    for group in groups:
        lines.extend([f"## {group['site']} / {group['state']}", ""])
        for problem in group["problems"]:
            lines.append("**Failed** " + problem)
        if group["missing"]:
            lines.append(f"Missing visits: {len(group['missing'])}. See errors.json.")
        keys = [k for k in METRICS if any(m[k] is not None for m in group["medians"].values())]
        lines.extend(["", "|Mode|n|" + "|".join(METRICS[k] for k in keys) + "|",
                      "|---|---:|" + "---:|" * len(keys)])
        for mode, values in group["medians"].items():
            cells = ["–" if values[k] is None else f"{values[k]:.1f}" for k in keys]
            lines.append(f"|{mode}|{values['n']}|" + "|".join(cells) + "|")
        lines.extend(["", "|Candidate / control|Pairs|Nav|FCP|Changed screenshots|",
                      "|---|---:|---:|---:|---:|"])
        warnings = []
        for label, pair in group["comparisons"].items():
            metrics = pair["metrics"]
            def change(key):
                result = metrics[key]
                return f"{result['ratio'] - 1:+.1%}" if result["n"] >= 5 else "–"
            lines.append(f"|{label}|{pair['n']}/{group['rounds']}|{change('navigationMs')}|"
                         f"{change('fcpMs')}|{len(pair['differentPixels'])}|")
            for metric, value in metrics.items():
                if value["warning"]:
                    warnings.append(f"- {label} {METRICS[metric]} +{value['ratio'] - 1:.1%} "
                                    f"({value['slower']}/{value['n']} higher)")
        if warnings:
            lines.extend(["", "**Review for regression**", "", *warnings])
        lines.append("")
    lines.extend([f"Unsuccessful visits: {len(errors)}. A dash means unavailable or fewer than five pairs.",
                  "See the comparison artifact for screenshots, raw samples and per-metric pair counts."])
    return "\n".join(lines) + "\n"


def save(output, groups, rows, errors, manifest):
    for file, payload in (("samples", rows), ("errors", errors), ("summary", groups),
                          ("manifest", manifest)):
        (output / (file + ".json")).write_text(json.dumps(payload, indent=2, allow_nan=False))
    (output / "report.md").write_text(markdown(groups, errors))
