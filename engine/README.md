# Experimental Servo desktop baseline

The first desktop milestone builds the official Servo 0.9.0 source at the immutable revision in servo-revision.txt. The overlay changes the window title, Windows metadata and desktop/Windows icons, preserving upstream source headers, license and packaging. The underlying winit/egui navigation and WebRender/SpiderMonkey integration come from upstream servoshell. This is not yet Scorch's custom native UI, and the package and executable names may still refer to Servo. macOS bundle branding is not yet changed. The overlay also wires Ignite into Servo's UTF-16 string-length calculation, using AVX2 on supported x86-64 hosts and NEON on Apple Silicon, with the original upstream fallback. No integrated browser-level speedup has been established.

## Reproduce

Install Rust, uv, Python, Git and the upstream platform prerequisites described at https://book.servo.org/building/building.html.

From the Scorch root:

```sh
git clone https://github.com/servo/servo.git upstream-servo
git -C upstream-servo checkout --detach d3c09dcb1e33f1106af961a2bb2e9db953b1edf8
python scripts/prepare_servo.py upstream-servo
cd upstream-servo
./mach bootstrap --yes --skip-lints --skip-nextest
./mach build --locked --profile production
./mach package --profile production
```

On Windows use PowerShell and .\\mach in place of ./mach. Install LLVM (clang, clang++ and llvm-lib) and put its bin directory on PATH, or set LLVM_PATH to the LLVM installation directory.

Use the Experimental Servo desktop Actions workflow to build and download packages. This expensive build is separate from the lightweight Rust workspace CI. Do not publish these packages as production browser releases. Check navigation, JavaScript, TLS errors, tabs and rendering on each desktop OS before claiming the baseline is functional. Verify upstream third-party license distribution and sandbox limitations before any public release.

## Next milestones

- Complete and verify the desktop builds; document the actual artifact paths and platform issues.
- Move the maintained shell changes into a dedicated Scorch-owned interface with a clear upstream update strategy.
- Add a deterministic local fixture suite and record an unmodified Servo baseline.
- Integrate bounded Ignite Flow and Graph through engine-level hooks; preserve cache rules, origin isolation, TLS and server backpressure.
- Implement memory, rendering and privacy features incrementally with reproducible measurements.
