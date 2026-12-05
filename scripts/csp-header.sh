#!/usr/bin/env bash
# Prints the Content-Security-Policy value for the current release bundle (spec 6.5).
#
# Trunk writes an inline <script type="module"> loader into dist/index.html. Its hash changes on
# every build, so the CSP must be generated from the bundle that is deployed. The browser also
# needs 'wasm-unsafe-eval' to compile the wasm module under a CSP without 'unsafe-eval'.
#
# Usage: scripts/csp-header.sh [dist-dir]     (default: dist)
# Paste the output into the static host's Content-Security-Policy header. See docs/deploy.md.

set -euo pipefail

dist="${1:-dist}"
index="$dist/index.html"

if [[ ! -f "$index" ]]; then
    echo "error: $index not found. Run 'trunk build --release' first." >&2
    exit 2
fi

# Exact text between the loader's <script type="module"> and </script>. The hash must cover it
# byte for byte, so the extraction does not trim it.
loader_hash=$(perl -0777 -ne 'print $1 if /<script type="module">(.*?)<\/script>/s' "$index" \
    | openssl dgst -sha256 -binary | openssl base64 -A)

if [[ -z "$loader_hash" ]]; then
    echo "error: no inline <script type=\"module\"> loader found in $index." >&2
    echo "If Trunk changed its output, update this script and docs/deploy.md together." >&2
    exit 3
fi

echo "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'sha256-$loader_hash'; connect-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'"
