#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# Run after mach build on Linux/macOS. Packaging copies the finished shell
# into its own staging directory. Cargo builds the test under deps/.
set -euo pipefail
./mach package --profile production &
package_pid=$!
test_status=0
cargo test --locked -p servo-base --lib --profile production test_utf16_length || test_status=$?
package_status=0
wait "$package_pid" || package_status=$?
echo "Package exit code: $package_status, Unicode test exit code: $test_status"
if (( package_status != 0 )); then
    exit "$package_status"
fi
exit "$test_status"
