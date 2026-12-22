#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Compile isolated kernels, verify against bytes.count and report timings."""
import argparse
import json
import os
from pathlib import Path
import platform
import random
import shlex
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent


def run(args, **kwargs):
    return subprocess.run(args, check=True, timeout=120, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--verify-only", action="store_true")
    parser.add_argument("--sanitize", action="store_true")
    args = parser.parse_args()
    if args.sanitize and not args.verify_only:
        parser.error("sanitizer builds are correctness-only")
    rng = random.Random(20261222)
    cc = shlex.split(os.environ.get("CC", "cc"))
    cxx = shlex.split(os.environ.get("CXX", "c++"))
    have_asm = platform.system() == "Linux" and platform.machine() == "x86_64"
    kinds = ["rust", "c", "cpp"] + (["asm"] if have_asm else [])
    opt = ["-O3", "-Wall", "-Wextra", "-Werror"]
    sanitizer = ["-fsanitize=address,undefined", "-fno-omit-frame-pointer", "-fno-pie"] if args.sanitize else []
    link_sanitizer = sanitizer + (["-no-pie"] if args.sanitize else [])
    with tempfile.TemporaryDirectory(prefix="scorch-kernels-") as tmp:
        build = Path(tmp)
        run(cc + opt + sanitizer + ["-std=c11", "-c", str(ROOT / "count.c"), "-o", str(build / "c.o")])
        run(cxx + opt + sanitizer + ["-std=c++17", "-c", str(ROOT / "count.cpp"), "-o", str(build / "cpp.o")])
        objs = [str(build / "c.o"), str(build / "cpp.o")]
        define = []
        if have_asm:
            run(cc + ["-c", str(ROOT / "count_x86_64.S"), "-o", str(build / "asm.o")])
            objs.append(str(build / "asm.o"))
            define = ["-DSCORCH_X86_64_ASM"]
        run(cxx + opt + link_sanitizer + define + ["-std=c++17", str(ROOT / "driver.cpp")] + objs + ["-o", str(build / "native")])
        run(["rustc", "--edition=2021", "-C", "opt-level=3", str(ROOT / "reference.rs"), "-o", str(build / "reference")])

        def scan(kind, data, needle, offset=0, iterations=1):
            cmd = [str(build / "reference")] if kind == "rust" else [str(build / "native"), kind]
            cmd += [str(needle), str(offset), str(iterations)]
            result = json.loads(run(cmd, input=data, stdout=subprocess.PIPE).stdout)
            expected = data[offset:].count(bytes([needle]))
            if result["count"] != expected:
                raise RuntimeError(f"{kind} mismatch: {len(data)=}, {needle=}, {offset=}")
            return result["elapsed_ns"] / iterations

        cases = [(b"", 0, 0), (b"\xff" * 257, 255, 0),
                 (b"\0" * 257, 255, 0), (bytes(range(256)), 0, 0)]
        for length in (0, 1, 7, 15, 16, 17, 31, 32, 33, 63, 64, 65, 255, 256, 257, 4097):
            for offset in (0, 1, 7, 15):
                data = bytes(rng.randrange(256) for _ in range(length + offset))
                for needle in (0, 10, 255):
                    cases.append((data, needle, offset))
        for data, needle, offset in cases:
            for kind in kinds:
                scan(kind, data, needle, offset)
        print(f"Verified {len(cases)} cases across {len(kinds)} implementations", flush=True)
        report = {
            "platform": platform.platform(), "machine": platform.machine(),
            "implementations": kinds, "verified_cases_per_implementation": len(cases),
            "sanitized_c_cpp": args.sanitize,
            "assembly_instrumented": False, "results": [],
            "compilers": {
                "c": run(cc + ["--version"], stdout=subprocess.PIPE).stdout.decode().splitlines()[0],
                "cpp": run(cxx + ["--version"], stdout=subprocess.PIPE).stdout.decode().splitlines()[0],
                "rust": run(["rustc", "--version"], stdout=subprocess.PIPE).stdout.decode().strip(),
            },
        }
        if not args.verify_only:
            for size in (4096, 1048576):
                data = rng.randbytes(size)
                iterations = 1024 if size == 4096 else 128
                samples = {kind: [] for kind in kinds}
                for _ in range(7):
                    order = list(kinds)
                    rng.shuffle(order)
                    for kind in order:
                        samples[kind].append(scan(kind, data, 10, iterations=iterations))
                for kind in kinds:
                    median = statistics.median(samples[kind])
                    report["results"].append({
                        "implementation": kind, "bytes": size,
                        "iterations_per_sample": iterations,
                        "median_ns_per_scan": median,
                        "samples_ns_per_scan": samples[kind],
                    })
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
