#!/usr/bin/env bash
# CI guards: every tracked source file is at most 250 lines, the crate forbids unsafe code, the
# default build has no dependencies on any system, and every pin we show names this version exactly.
set -euo pipefail
limit=250
offenders=0
bad() { echo "::error::$1"; offenders=$((offenders + 1)); }
while IFS= read -r file; do
  lines=$(wc -l < "$file" | tr -d '[:space:]')
  [ "$lines" -le "$limit" ] || bad "${file} has ${lines} lines (limit ${limit})"
done < <(git ls-files '*.rs' '*.js' '*.mjs' '*.sh' '*.yml' '*.md' ':!:CHANGELOG.md')
for root in src/lib.rs src/main.rs; do
  grep -q '^#!\[forbid(unsafe_code)\]' "$root" || bad "${root}: missing #![forbid(unsafe_code)]"
done
if git grep -n -E '\bunsafe\b' -- 'src/*.rs' | grep -v 'forbid(unsafe_code)'; then
  bad "the word unsafe appears in crate sources"
fi
packages=$(cargo tree --locked -e normal,build --prefix none --target all | sed 's/ (.*//' | sort -u | wc -l | tr -d '[:space:]')
[ "$packages" = 1 ] || bad "the default build has $((packages - 1)) dependencies, not 0"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if git grep -n -E 'cargo install [^`]*cargo-afield' -- '*.md' '*.txt' '*.toml' | grep -v "cargo-afield@=${version}\b"; then
  bad "an install command does not pin cargo-afield@=${version}"
fi
[ "$offenders" -eq 0 ] || { echo "${offenders} guard failure(s)"; exit 1; }
echo "guards: all clear"
