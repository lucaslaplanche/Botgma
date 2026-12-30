#!/usr/bin/env bash
# Draws maquettes with the Rust engine and the Blood one (blood-engine/) and compares the SVG,
# character for character (crates/botgma-core/examples/compare_blood.rs):
#   scripts/compare-blood.sh [random <count> [first seed]]
#   scripts/compare-blood.sh maquette <project>/botgma [runs]    # times both engines too
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/blood"
mkdir -p "$out"
(cd "$root/blood-engine" && blood build engine.main --release -o "$out/engine")
if [ $# -eq 0 ]; then set -- random 100; fi
# Times are only worth reading as the app is built, which takes longer.
profile=dev folder=debug
if [ "$1" = maquette ] && [ "${3:-1}" -gt 1 ]; then profile=release folder=release; fi
cargo build --profile "$profile" --locked --manifest-path "$root/Cargo.toml" -p botgma-core --example compare_blood
"$root/target/$folder/examples/compare_blood" "$out/engine" "$@"
