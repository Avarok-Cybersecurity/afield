#!/usr/bin/env bash
# Install an Android emulator, start it without a window, and run a command when it is ready.
# COUNT=2 starts two, as emulator-5554 and emulator-5556. Linux needs access to /dev/kvm.
#   scripts/emulator.sh env AFIELD_TEST_DEVICE=emulator-5554 cargo test --test on_device -- --ignored
set -euo pipefail
sdk=${ANDROID_HOME:?the Android SDK}
api=${API:-34}
count=${COUNT:-1}
case "$(uname -m)" in arm64 | aarch64) abi=arm64-v8a ;; *) abi=x86_64 ;; esac
image="system-images;android-$api;default;$abi"
tools="$sdk/cmdline-tools/latest/bin"
export PATH="$sdk/platform-tools:$sdk/emulator:$tools:$PATH"
logs=$(mktemp -d)
export ANDROID_AVD_HOME="$logs/avd"
mkdir "$ANDROID_AVD_HOME"

# `yes` is stopped by the closed pipe; what counts is whether the packages arrived.
(yes || true) | sdkmanager --install platform-tools emulator "$image" >"$logs/sdkmanager" || { cat "$logs/sdkmanager"; exit 1; }
serials=()
stop() {
  for serial in "${serials[@]}"; do adb -s "$serial" emu kill >/dev/null 2>&1 || true; done
  wait
  rm -rf "$logs"
}
trap stop EXIT
for number in $(seq "$count"); do
  port=$((5552 + 2 * number))
  echo no | avdmanager create avd --name "afield-$number" --package "$image" >"$logs/avd-$number"
  emulator -avd "afield-$number" -port "$port" -no-window -no-audio -no-boot-anim -no-snapshot \
    -gpu swiftshader_indirect -memory 2048 >"$logs/emulator-$number" 2>&1 &
  serials+=("emulator-$port")
done
for index in "${!serials[@]}"; do
  serial=${serials[$index]}
  until [ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
    [ "$SECONDS" -lt 600 ] || { cat "$logs"/emulator-*; echo "$serial did not start" >&2; exit 1; }
    sleep 2
  done
  echo "$serial is ready after $SECONDS s"
done
"$@"
