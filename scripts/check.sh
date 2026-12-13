#!/bin/sh
# The one local check: generator format, lints and tests, plus the committed card files.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/viggomeesters/target}"
manifest="$root/tools/activity-card/Cargo.toml"
cargo fmt --manifest-path "$manifest" -- --check
cargo clippy --quiet --locked --manifest-path "$manifest" --all-targets -- -D warnings
cargo test --quiet --locked --manifest-path "$manifest"
for card in "$root/assets/activity-dark.svg" "$root/assets/activity-light.svg"; do
  xmllint --noout "$card"
  if grep -Eq 'NaN|gh[opsu]_[A-Za-z0-9]{20,}|github_pat_|@[A-Za-z0-9.-]+\.[a-z]{2,}' "$card"; then
    echo "check: unexpected content in $card" >&2
    exit 1
  fi
done
for path in $(grep -o 'assets/[A-Za-z0-9._-]*' "$root/README.md" | sort -u); do
  [ -f "$root/$path" ] || { echo "check: README references missing $path" >&2; exit 1; }
done
total=$(sed -n 's/.*<desc id="d">\([0-9,]*\) contributions.*/\1/p' "$root/assets/activity-light.svg")
if [ -z "$total" ] || ! grep -q "$total contributions" "$root/README.md"; then
  echo "check: README image description does not match the card total ($total)" >&2
  exit 1
fi
if cmp -s "$root/assets/activity-dark.svg" "$root/assets/activity-light.svg"; then
  echo "check: dark and light variants are identical" >&2
  exit 1
fi
echo "check: ok"
