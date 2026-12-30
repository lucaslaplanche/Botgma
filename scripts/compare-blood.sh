#!/usr/bin/env bash
# Compares the Blood engine (blood-engine/) with the Rust one, character for character.
# What they draw (crates/botgma-core/examples/compare_blood.rs):
#   scripts/compare-blood.sh [random <count> [first seed]]
#   scripts/compare-blood.sh maquette <project>/botgma [runs]    # times both engines too
# What they keep on disk and answer (crates/botgma-core/examples/compare_store.rs):
#   scripts/compare-blood.sh store [scripts <folder> | random <count> [first seed] | together <changes>]
#   scripts/compare-blood.sh store time <project>/botgma [runs]
# What their MCP servers answer (crates/botgma-core/examples/compare_tools.rs):
#   scripts/compare-blood.sh tools [random|code <count> [first seed] | calls <file> | commands <count>]
# The code, tokens and hook of a maquette (crates/botgma-core/examples/compare_code.rs):
#   scripts/compare-blood.sh code [random <count> [first seed] | maquette <project>/botgma [runs] | cases]
# Their Figma imports (crates/botgma-core/examples/compare_figma.rs):
#   scripts/compare-blood.sh figma [fig|rest|broken <count> [first seed] | file <path> | time [layers]]
# What the app asks of them (crates/botgma-core/examples/compare_app):
#   scripts/compare-blood.sh app [random <count> [first seed] | maquette <project>/botgma]
# The pixels of their images (crates/botgma-core/examples/compare_images.rs):
#   scripts/compare-blood.sh images [random <count> [first seed] | maquette <project>/botgma | files <svg>...]
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/blood"
mkdir -p "$out"
# The Claude Code hook is known by the name of its program.
(cd "$root" && blood build botgma.main --release -o "$out/botgma")
example=compare_blood default=(random 100) servers=("$out/botgma")
case "${1:-}" in
  store)
    default=(scripts "$root/blood-engine/fixtures/store")
    ;;
  tools)
    "$root/scripts/blood-resources.sh" "$out/resources"
    cargo build --locked --manifest-path "$root/Cargo.toml" -p botgma
    servers=("$root/target/debug/botgma" "$out/botgma" "$out/resources")
    ;;
  figma)
    default=(fig 100)
    ;;
  app)
    "$root/scripts/blood-resources.sh" "$out/resources"
    servers=("$out/botgma" "$out/resources")
    ;;
esac
case "${1:-}" in
  store | tools | code | figma | app | images)
    example="compare_$1"
    shift
    ;;
esac
if [ $# -eq 0 ]; then set -- "${default[@]}"; fi
# Times are only worth reading as the app is built, which takes longer.
profile=dev folder=debug
if [ "$1" = time ] || { [ "$1" = maquette ] && [ "${3:-1}" -gt 1 ]; }; then profile=release folder=release; fi
cargo build --profile "$profile" --locked --manifest-path "$root/Cargo.toml" -p botgma-core --example "$example"
"$root/target/$folder/examples/$example" "${servers[@]}" "$@"
