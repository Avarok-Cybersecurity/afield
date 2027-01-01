#!/usr/bin/env bash
# Package the crate twice, from two copies in different places, and compare the files byte by byte.
# After a release: `scripts/reproducible.sh <version>` compares with what crates.io serves.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name="cargo-afield-$version.crate"
for copy in one two/deeper; do
  mkdir -p "$work/$copy"
  git archive HEAD | tar -x -C "$work/$copy"
  (cd "$work/$copy" && cargo package --no-verify --locked --quiet --target-dir "$work/$copy-target")
done
ours="$work/one-target/package/$name"
cmp "$ours" "$work/two/deeper-target/package/$name"
echo "two copies give the same $name"
[ $# = 0 ] && exit 0
curl -fsSL -A 'reproducible.sh' "https://static.crates.io/crates/cargo-afield/cargo-afield-$1.crate" -o "$work/theirs"
# The published one also holds .cargo_vcs_info.json, which names the commit.
mkdir "$work/a" "$work/b"
tar -xzf "$ours" -C "$work/a"
tar -xzf "$work/theirs" -C "$work/b"
rm -f "$work/b/cargo-afield-$1/.cargo_vcs_info.json"
diff -r "$work/a" "$work/b"
echo "crates.io serves these files for $1"
