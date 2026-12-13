#!/bin/sh
# Fetch public activity data with the existing gh login and render both card variants.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cache="${XDG_CACHE_HOME:-$HOME/.cache}/viggomeesters"
mkdir -p "$cache" "$root/assets"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$cache/target}"
gh api graphql -f login=viggomeesters -f query="$(cat "$root/tools/activity-card/query.graphql")" > "$cache/data.json"
cargo run --quiet --locked --manifest-path "$root/tools/activity-card/Cargo.toml" -- "$cache/data.json" "$root/assets"
