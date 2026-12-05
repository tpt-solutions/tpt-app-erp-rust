#!/usr/bin/env bash
# Wasm bundle size gate (spec 13). Measures the gzipped size of the release .wasm in the dist
# directory and compares it with the baseline in scripts/wasm-size-baseline.txt. Fails when the
# bundle is more than 10% larger than the baseline.
#
# Usage:
#   scripts/wasm-size.sh [dist-dir]             check against the baseline (default: dist)
#   scripts/wasm-size.sh --update [dist-dir]    record the current size as the new baseline
#
# Gzip level 9 with no name header, so the figure does not depend on file names or timestamps.

set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
baseline_file="$here/wasm-size-baseline.txt"
threshold_percent=10

update=0
if [[ "${1:-}" == "--update" ]]; then
    update=1
    shift
fi
dist="${1:-dist}"

shopt -s nullglob
wasm_files=("$dist"/*_bg.wasm)
shopt -u nullglob
if [[ ${#wasm_files[@]} -ne 1 ]]; then
    echo "error: expected exactly one *_bg.wasm in '$dist', found ${#wasm_files[@]}." >&2
    echo "Run 'trunk build --release' first." >&2
    exit 2
fi

wasm="${wasm_files[0]}"
current=$(gzip -9 -n -c "$wasm" | wc -c | tr -d ' ')
raw=$(wc -c < "$wasm" | tr -d ' ')
echo "wasm: $(basename "$wasm")"
echo "raw bytes:     $raw"
echo "gzip -9 bytes: $current"

if [[ $update -eq 1 ]]; then
    {
        echo "# Gzipped size in bytes of the release wasm bundle (gzip -9 -n)."
        echo "# Updated with: scripts/wasm-size.sh --update. Update only in a reviewed change."
        echo "$current"
    } > "$baseline_file"
    echo "baseline updated: $current"
    exit 0
fi

if [[ ! -f "$baseline_file" ]]; then
    echo "error: no baseline at $baseline_file. Record one with --update." >&2
    exit 2
fi

baseline=$(grep -v '^#' "$baseline_file" | tr -d '[:space:]')
limit=$(( baseline + baseline * threshold_percent / 100 ))
echo "baseline:      $baseline"
echo "limit (+${threshold_percent}%): $limit"

if (( current > limit )); then
    delta=$(( (current - baseline) * 100 / baseline ))
    echo "FAIL: bundle is ${delta}% larger than the baseline (limit ${threshold_percent}%)." >&2
    exit 1
fi
echo "PASS"
