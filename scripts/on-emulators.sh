#!/usr/bin/env bash
# What CI does with two running emulators, emulator-5554 and emulator-5556.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export AFIELD_TEST_DEVICE=emulator-5554
cargo test --locked --test on_device --test with_tools -- --ignored --test-threads=1
echo "== the same without the adb server, with the feature direct"
adb kill-server
AFIELD_TEST_DEVICE=127.0.0.1:5555 cargo test --locked --features direct --test on_device -- --ignored --test-threads=1
adb start-server
adb -s emulator-5554 wait-for-device
adb -s emulator-5556 wait-for-device
echo "== both emulators at once"
cd tests/fixtures/kitchen
said=$(cargo afield --all test --test files 2>&1) || { echo "$said"; exit 1; }
for serial in emulator-5554 emulator-5556; do
  grep -qF -- "--- $serial (ok) ---" <<<"$said" || { echo "$serial did not run"; echo "$said"; exit 1; }
done
cargo afield --all --split nextest run
cd ../../..
echo "== the test workspace of cargo-dinghy"
scripts/dinghy-workspace.sh emulator-5554
