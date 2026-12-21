# Roadmap

1. Integrate a pinned Servo engine and native navigation shell with security boundaries.
2. Establish baseline tests and repeatable benchmarks.
3. Implement bounded Ignite Flow and dependency-aware Ignite Graph; compare against unmodified Servo.
4. Integrate adblock-rust and site controls.
5. Add local predictions, partitioned caching, memory and render scheduling.
6. Expand website compatibility and sandbox/security tests.
7. Implement extension APIs incrementally and optional VPN integration.
8. Package signed builds for Windows, Linux and macOS after security review.

Performance is a goal, not a claim. Measure LCP, FCP, INP, startup, memory, CPU and correctness under reproducible network profiles. Compare with Servo and mainstream browsers; report distributions and regressions.
