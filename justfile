# Task runner for tpt-app-erp-rust (spec 4.5). Install with: cargo install just
# List recipes with: just --list
# The CI workflow runs the same commands; keep the two in step.

default:
    @just --list

# Format check, lint, tests, licence and advisory checks, and the docs check.
check: fmt lint test deny docs

# Apply rustfmt.
fmt-fix:
    cargo fmt --all

# Format check (no changes).
fmt:
    cargo fmt --all -- --check

# Clippy with warnings as errors.
lint:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# Host tests for every crate, including the design-docs check.
test:
    cargo test --workspace --all-targets --all-features

# Only the design-docs check (tests/docs.rs).
docs:
    cargo test --test docs

# Licences, bans, advisories and sources (deny.toml). Covers the all-features graph.
deny:
    cargo deny check

# RustSec advisories against Cargo.lock (spec 15.4).
audit:
    cargo audit

# CycloneDX SBOM for every crate, written to sbom/ (spec 15.4).
sbom:
    cargo cyclonedx --format json
    mkdir -p sbom
    find . -name '*.cdx.json' -not -path './target/*' -not -path './sbom/*' -exec mv {} sbom/ \;

# Release bundle in dist/.
wasm:
    trunk build --release

# Gate the release bundle against the size baseline (spec 13).
size: wasm
    bash scripts/wasm-size.sh dist

# Dev server with the /api proxy on http://127.0.0.1:8080.
serve:
    trunk serve

# Dev server with every domain module on: tpt-app-erp.dev.toml and every module's feature. Local use only.
serve-all:
    TPT_APP_ERP_CONFIG=tpt-app-erp.dev.toml trunk serve --features rates,wms,inv,oms,pos,tms,ar,ap,proc,mes,qms,cmms,crm,subs,fa,psa,fsm,con,re,rent,brew,scrap,aqua,marina,nurs
