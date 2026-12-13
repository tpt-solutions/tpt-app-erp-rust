# Changelog

All notable changes to this project are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Changed
- Public types in `tpt-app-erp-core` are `#[non_exhaustive]`, so new fields and variants are not
  breaking changes. `NavLink` is built with `NavLink::new`.
- `just` is the task runner (`justfile`). Decision recorded in spec 4.5.
- The spec's CSP line is incomplete for this bundle. `scripts/csp-header.sh` generates the policy
  from the deployed build (loader hash and `'wasm-unsafe-eval'`). Spec 6.5 updated.
- Split into a Cargo workspace: `tpt-app-erp-core` (shell, sessions, API client, money, UI) and
  `tpt-app-erp-gl` (general-ledger module). The app package now only chooses its modules.
- Screens and nav are contributed by a `Module` trait. The core applies the session, expiry and
  role guards to every module screen and nav link.

### Added
- Per-crate README and CHANGELOG for every workspace crate (`tpt-app-erp-core`, `-gl`, `-widgets`,
  `-wms`), a crate index in the root README, and `readme`, `keywords` and `categories` in every
  crate's `Cargo.toml`. Each crate's changelog records only that crate's changes.
- Build-time config file `tpt-app-erp.toml`: app name, header text, enabled modules and nav labels.
  `build.rs` validates it and fails the build on a bad value. The app name is also the page title.
- Draft issue text for framework asks A7, A11 to A31 and A33 in `docs/asks/` (not filed).
- Design-docs check as a test (`tests/docs.rs`): domain headings against the template, relative
  links, shared-kit ids and framework ask ids. Runs under `cargo test`.
- Wasm size gate (`scripts/wasm-size.sh`, baseline in `scripts/wasm-size-baseline.txt`): fails
  above a 10% increase in gzipped size (spec 13).
- CI: `audit` job (`cargo audit`), size gate in `wasm-build`, and a `release` job for `v*` tags that
  publishes `dist.tar.gz` and a CycloneDX SBOM.
- Deployment guide with a reverse-proxy example (`docs/deploy.md`), a compatibility matrix
  (`docs/compatibility.md`), and a log of recorded manual checks (`docs/manual-checks.md`).
- Design docs for 25 base domains in `docs/domains/` (index, template, shared UI kit, one doc per
  domain), including a niche set (craft beverage, scrap yards, aquaculture, marinas, nurseries).
  Spec 5.7 (domain catalogue), 3.4 (server findings F7 to F9), 1.2 (no HR or payroll), and framework
  asks A10 to A33.
- Rate cards design (`docs/domains/rates.md`, ask A34, shared kit K15): fees, rates, discounts and
  tax as customer-editable, versioned data evaluated on the server.
- Draft issue text for the framework asks A10, A32 and A34 in `docs/asks/`.
- Repository scaffold: licences, `deny.toml` (licence allow-list excludes Apache-only crates),
  `rust-toolchain.toml` (1.97.0), `.gitignore`, CI workflow (fmt, clippy, test, cargo-deny, wasm).
- Design specification (`spec.txt`).
- Exact money handling: decimal parsing with minor-unit checks, formatting, balance check.
- Session reading from a token: claims only, with expiry and role checks. The token is redacted
  from `Debug` output.
- Error model for the server contract: status mapping, user messages, retry rules.
- GL request and response types, with draft checks that mirror the server's rules.
- Route table: sign-in, sign-out, role gate on journal posting, not-found.
- Browser entry point and Trunk configuration, with a `/api` development proxy.

### Added
- Browser `fetch` transport (`FetchTransport`, wasm only) and `api::load_into`, which loads a
  `Resource` through AppFront's `load_async`. Calls are now `async`; the GL calls and the
  transport trait changed signature. Not yet run in a browser.
- `.gitattributes`: text files are stored and checked out as LF.

### Fixed
- CI deny job passed `--all-features` to `cargo deny check`, which has no such flag. The
  all-features graph is set in `deny.toml`.

### Not yet
- The browser `fetch` transport. Until it lands, GL calls report a network failure.
- The GL screens (chart of accounts, balance, journal form) are frames without data.
