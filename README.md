# TPT App ERP Rust

The browser client for [TPT ERP](https://github.com/tpt-solutions/tpt-erp-rust). It signs in,
shows the chart of accounts and balances, and posts journal entries, against a running
`erp-server`. It is a client only: it holds no ledger and enforces no rule the server does not
also enforce.

Design lives in [spec.txt](spec.txt). Read section 0 first.

## Status

Milestone M0 (scaffold) is in place. The pure logic for milestone M1 is built and tested:

- Exact money: parsing, formatting and the balance check (`src/money.rs`).
- Session reading from the token, with expiry and role checks (`src/auth/`).
- Error model and request/response types for the GL calls (`src/api/`).
- Route table: sign-in, role gate on posting, not-found, sign-out (`src/app.rs`).

Working against a server:

- The browser transport (`FetchTransport`, the app's default client) runs the GL screens against
  a live `erp-server`. Checked 2026-12-16 with a local `erp-server` build, the dev server's `/api`
  proxy and headless Chrome, signed in with an accountant token: the chart of accounts, trial
  balance, income statement, balance sheet and periods all load, with no console errors or
  exceptions. A journal entry posted from the form was accepted (201) and appears in the reports.
  These were one-off checks, not yet part of CI.

## Crates

This repository is a Cargo workspace. Each crate has its own README and changelog.

| Crate | Path | Role | Docs |
|-------|------|------|------|
| `tpt-app-erp-rust` | `.` | This app: the composition root that chooses the modules to ship | this README, [CHANGELOG.md](CHANGELOG.md) |
| `tpt-app-erp-core` | [crates/tpt-app-erp-core](crates/tpt-app-erp-core/) | Shell, sessions, API client, exact money, the `Module` contract | [README](crates/tpt-app-erp-core/README.md), [CHANGELOG](crates/tpt-app-erp-core/CHANGELOG.md) |
| `tpt-app-erp-gl` | [crates/tpt-app-erp-gl](crates/tpt-app-erp-gl/) | General-ledger module: chart of accounts, balances, journal posting | [README](crates/tpt-app-erp-gl/README.md), [CHANGELOG](crates/tpt-app-erp-gl/CHANGELOG.md) |
| `tpt-app-erp-widgets` | [crates/tpt-app-erp-widgets](crates/tpt-app-erp-widgets/) | Optional widgets: scale entry, lot trace, booking grid, time series, rate card editor (module `rates`) | [README](crates/tpt-app-erp-widgets/README.md), [CHANGELOG](crates/tpt-app-erp-widgets/CHANGELOG.md) |
| `tpt-app-erp-wms` | [crates/tpt-app-erp-wms](crates/tpt-app-erp-wms/) | Warehouse module (wms): stock, receiving, picking, pallets, cycle counts, wave planning | [README](crates/tpt-app-erp-wms/README.md), [CHANGELOG](crates/tpt-app-erp-wms/CHANGELOG.md) |

None of the crates is published to crates.io yet (`publish = false`). Each crate's `Cargo.toml`
sets `readme`, `keywords` and `categories` for when that changes.

## Prerequisites

- Rust, installed with [rustup](https://rustup.rs). `rust-toolchain.toml` pins the compiler and
  installs it on first use.
- [trunk](https://trunkrs.dev) for the browser build: `cargo install trunk`.
- cargo-deny for the licence check: `cargo install cargo-deny`.
- [just](https://just.systems) runs the common tasks: `cargo install just`. Run `just` to list them.
- A checkout of tpt-appfront, for local development (see below).

## Build and test

The `justfile` holds the commands. CI runs the same ones.

```bash
just check                       # fmt, clippy, tests (incl. the docs check), cargo-deny
just audit                       # RustSec advisories (also in CI)
just size                       # release bundle, then the +10% size gate (spec 13)
just sbom                        # CycloneDX SBOM into sbom/
just serve                       # trunk dev server on http://127.0.0.1:8080
```

Without `just`, the same commands are `cargo test --workspace --all-targets`, `cargo clippy
--workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `cargo deny check`,
`trunk build --release` and `bash scripts/wasm-size.sh dist`.

## Configure the build

`tpt-app-erp.toml` sets the app name, the header text, the enabled modules and the nav labels.
`build.rs` reads it at build time and fails the build on a bad value (an unknown module, an empty
name, a nav label for a path that is not a route). The file holds no secrets. The API base URL is
set with `TPT_API_URL`, as before.

## One-click local start

To run the server and the app together with every domain module on, with a sign-in token ready:

1. Clone `tpt-erp-rust` next to this repository, so the two folders sit side by side.
2. Build the launcher once (needs Rust): `cargo build --release --manifest-path tools/launcher/Cargo.toml`, then copy `tools/launcher/target/release/tpt-erp.exe` to the repository root as `TPT-ERP.exe`.
3. Double-click `TPT-ERP.exe` (or `start-local.cmd`, which runs `scripts/start-local.ps1` and needs no build). The first run takes a few minutes. When it says it is running, the token is on the clipboard; paste it into the sign-in box. The app opens at http://127.0.0.1:8080/.

Close the window (or press Ctrl+C) to stop both servers. Logs are in `logs/`.

**Docker backup**, if the Windows launcher does not work: put `TPT_JWT_SECRET=<at least 32 bytes>` in a `.env` file here, then run `docker compose up --build`. In another terminal, run `node scripts/mint-token.mjs` and paste the token it prints. The app is at http://127.0.0.1:8080/ and the server at http://127.0.0.1:3000/.

## Run against a local erp-server

In `tpt-erp-rust`, start the server with a secret of at least 32 bytes:

```bash
export TPT_JWT_SECRET=$(openssl rand -hex 32)
cargo run -p erp-server          # listens on 127.0.0.1:3000
```

Mint a development token for a tenant and role:

```bash
tpt token mint --tenant acme --roles accountant --secret "$TPT_JWT_SECRET"
```

Start the app. Its dev server proxies `/api/...` to the server on port 3000:

```bash
trunk serve                      # http://127.0.0.1:8080
```

Paste the token on the sign-in screen. The token is kept in memory only, so a reload signs you
out.

To see every domain module on a local build, run `just serve-all` instead of `trunk serve`. It
builds with `tpt-app-erp.dev.toml` (every module listed, every feature on). Mint a token for the
role the screens need; construction uses `project_manager`, `foreman` or `accounts`, and marina
uses `dockmaster`. The shipped `tpt-app-erp.toml` stays at `gl` only, so a release build is unchanged.

## Deploying

The bundle is static files behind a reverse proxy that forwards `/api/` to `erp-server`. The CSP
must be generated from the bundle you deploy. See [docs/deploy.md](docs/deploy.md) and
[docs/compatibility.md](docs/compatibility.md) for which server release a build works with.
Recorded manual checks are in [docs/manual-checks.md](docs/manual-checks.md).

## Local development against tpt-appfront

`Cargo.toml` pins tpt-appfront to a git revision so a clean clone builds. To work on the framework
at the same time, check out tpt-appfront next to this repo and uncomment the `[patch]` block at the
bottom of `Cargo.toml`.

## Decisions

- Memory-only token storage (spec 6.4). Nothing is written to browser storage.
- Development sign-in with a pasted token. OIDC sign-in is milestone M2.
- Amounts are exact decimals end to end. No floating point.
- Currency is USD (two decimal places) for v1.
- Accounting periods are free text. The server defines which periods are valid.
- The app depends on the framework by git revision, and on no Apache-only crate (spec 15).

## Licence

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Dependencies
must be permissive: the licence allow-list in `deny.toml` excludes Apache-only crates.
