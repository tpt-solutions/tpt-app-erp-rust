# Compatibility matrix

Written for: the team that picks an app release and a server release to run together.

This is the filled-in form of spec section 3.5. Add a row for each app release. A cell that is not
yet known says TO CONFIRM and is not guessed.

## App and server

| App version | Framework (tpt-appfront) | erp-server release | erp-server contract | Notes |
|-------------|--------------------------|--------------------|---------------------|-------|
| 0.1.x (unreleased) | tpt-appfront `v0.2.0` (rev `58d0ea8`, pinned in `Cargo.toml`) | tpt-erp-rust 0.1.0 at commit `08a3627` (master, 2026-12-11; no tag) | spec 3.3 (`scripts/contract-test.py`) and the domain routes (`scripts/domain-contract-test.py`) | Checked 2026-12-14 against a local build of that commit: contract 0 failures; domain 0 failures, 84 validation notes. Which modules ship is set by `enabled_modules` in `tpt-app-erp.toml`. |

## Crates in the workspace

| Crate | Version | Role |
|-------|---------|------|
| `tpt-app-erp-core` | 0.1.0 | Shell, sessions, API client, money, shared UI. Public types are `#[non_exhaustive]`, so a later minor release can add fields and variants. |
| `tpt-app-erp-gl` | 0.1.0 | General-ledger module. Uses `NavLink::new` and the core `Module` trait. |
| `tpt-app-erp-rust` | 0.1.0 | Composition root: picks the modules. Not published (spec 12). |

## Rules for filling in a row

- Pin the framework by revision in `Cargo.toml`. A row names that revision.
- The server column names the erp-server release the contract was checked against. Until the
  framework names its releases (spec 3.5, TO CONFIRM), write the commit or tag used.
- A row is complete only when the contract test (spec 11) passes against that server release. Until
  then the row says so in Notes.
- A breaking change to the core's public types is a new minor version before 1.0, and a new row.
