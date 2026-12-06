# tpt-app-erp-core

The shell that every TPT App ERP build shares. It owns the parts that do not depend on a domain:
sessions read from a token, the client for the `erp-server` API, exact money handling, shared UI
pieces, and the `Module` contract that domain modules implement.

A domain build is a set of modules on top of this crate. For example, `tpt-app-erp-gl` adds the
general-ledger screens, and the root `tpt-app-erp-rust` package chooses which modules ship.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`). It
> is documented here so a module author knows what the shell provides.

## What it provides

| Area | Module | What it does |
|------|--------|--------------|
| Application shell | `app` | `Module` trait, `NavLink`, `Screen`, `Access`, route table, sign-in view, `mount` for the browser. |
| Sessions | `auth` | Reads claims from a token: expiry, tenant and roles. Role lists `POSTING_ROLES` and `READING_ROLES`. `SessionStore` keeps the session in memory. |
| Server client | `api` | `ApiClient` over a `Transport` trait, `ApiError` with status mapping and retry rules, and GL request and response types. `FetchTransport` is the browser `fetch` transport. |
| Money | `money` | Exact decimal parsing, minor-unit checks (USD, two decimal places), formatting and a balance check. No floating point anywhere. |
| UI | `ui` | Shared screen pieces such as `alert` and `not_connected`, built on AppFront. |
| Config | `config` | `API_BASE`, read from the `TPT_API_URL` build-time variable. |

## Using it from a module

A module implements `app::Module`. It declares its navigation links and its screens, and the core
applies the session, expiry and role guards to both. A module never checks sessions itself.

```rust
use tpt_app_erp_core::app::{Access, AppState, Module, NavLink, Screen};
use tpt_app_erp_core::auth::POSTING_ROLES;

struct ExampleModule;

impl Module for ExampleModule {
    fn id(&self) -> &'static str {
        "example"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new("Example", "/example", Access::SignedIn)]
    }

    fn screens(&self, _state: &AppState) -> Vec<Screen> {
        // Each screen returns a UITree built with AppFront.
        vec![Screen::new("/example", Access::Roles(POSTING_ROLES), |_| todo!())]
    }
}
```

Money amounts use `rust_decimal::Decimal`. Parse user input with `money::parse_amount` and show it
with `money::format_amount`:

```rust
use tpt_app_erp_core::money::{format_amount, parse_amount};

let amount = parse_amount("1234.50").expect("valid USD amount");
assert_eq!(format_amount(amount), "1,234.50");
```

## Design rules

- **The server decides.** This crate mirrors some server rules (for example, a journal leg must be
  positive and at the currency's scale) so a person sees a problem before a request is sent. The
  server repeats every check. Nothing here is the final word.
- **No server internals.** The crate never links the server's crates and never reads its storage.
- **Exact money.** Amounts are `Decimal` end to end.
- **Tokens stay in memory.** The session is not written to browser storage. The token is redacted
  from `Debug` output.
- **Stable public types.** Public enums and structs are `#[non_exhaustive]`, so new fields and
  variants are not breaking changes before 1.0.

## Platform support

The crate builds for the host (tests run there) and for `wasm32-unknown-unknown`, which is the
target of the browser build. The browser transport (`api::browser::FetchTransport`) and the
`wasm-bindgen` glue exist only on `wasm32`. On the host, `api::DefaultTransport` is
`UnconnectedTransport`, so host tests never reach the network.

The `fetch` transport compiles for wasm but has not yet been run in a browser against an
`erp-server`. See the root [CHANGELOG](../../CHANGELOG.md) and [TODO.md](../../TODO.md).

## Testing

```bash
cargo test -p tpt-app-erp-core
cargo clippy -p tpt-app-erp-core --all-targets -- -D warnings
```

Tests use `tpt-appfront` with its `test` feature for screen checks. The workspace-wide commands
are in the root [README](../../README.md).

## Versioning

The version is shared across the workspace (`version.workspace = true`). Before 1.0, a breaking
change to a public type is a new minor version. Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

## Licence

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
