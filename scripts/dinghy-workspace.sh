#!/usr/bin/env bash
# Run the test workspace of cargo-dinghy, unmodified, with afield: same configuration files, same
# `dinghy-test` crate, same results. Usage: scripts/dinghy-workspace.sh <device> [<empty directory>]
set -euo pipefail
commit=0b018107e004ee1c1b834a1104588ff1dcbb6d76 # its main branch, 0.8.7-pre
device=${1:?usage: dinghy-workspace.sh <device> [<directory>]}
dir=${2:-$(mktemp -d)}
git init -q "$dir"
git -C "$dir" fetch -q --depth 1 https://github.com/sonos/dinghy.git "$commit"
git -C "$dir" checkout -q FETCH_HEAD
cd "$dir/test-ws"
# Its own toolchain file names an older Rust without the device's standard library.
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-stable} CARGO_TARGET_DIR="$dir/target"
failures=0
expect() { # <0 or 1> <text that must appear> <cargo arguments>
  local wanted=$1 words=$2 status=0 said
  shift 2
  said=$(cargo afield -d "$device" "$@" 2>&1) || status=1
  if [ "$status" = "$wanted" ] && grep -qF -- "$words" <<<"$said"; then
    echo "ok      cargo afield $*"
  else
    printf 'FAILED  cargo afield %s (status %s)\n%s\n' "$*" "$status" "$said"
    failures=$((failures + 1))
  fi
}
# The sequence of its own CI, in its three forms.
sequence() {
  expect 0 "3 passed" test "$@" pass
  expect 0 "6 passed" test "$@" --doc
  expect 1 "1 failed" test "$@" fails
  expect 1 "2 failed" test "$@"
}
sequence
sequence -p test-app
expect 0 "1 passed" test -p test-app --features my-feature feature
expect 0 "Hello, world!" run -p test-bin
cd test-app
sequence
[ "$failures" = 0 ] || { echo "$failures failed"; exit 1; }
echo "the test workspace of cargo-dinghy passes"
