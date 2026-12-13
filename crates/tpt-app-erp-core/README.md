# tpt-app-erp-core

The shell that every TPT App ERP build shares. It owns the parts that do not depend on a domain:
sessions and sign-in, the client for the `erp-server` API, exact money handling, the shared UI kit,
the lines editor, the admin event view, and the `Module` contract that domain modules implement.

A domain build is a set of modules on top of this crate. For example, `tpt-app-erp-gl` adds the
general-ledger screens, `tpt-app-erp-wms` adds the warehouse screens, and the root
`tpt-app-erp-rust` package chooses which modules ship.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).
> It is documented here so a module author knows what the shell provides.

## What it provides

| Area | Module | What it does |
|------|--------|--------------|
| Application shell | `app` | `Module` trait, `NavLink`, `Screen`, `Access`, `Update`, the route table, the sign-in view, and `mount` for the browser. |
| Sessions | `auth` | Reads claims from a token: expiry, tenant and roles. Role lists `POSTING_ROLES` and `READING_ROLES`. `SessionStore` keeps the session in memory. |
| Sign-in | `auth::pkce`, `auth::oidc` | OpenID Connect authorization-code sign-in with PKCE: verifier, S256 challenge, `state` check and the authorization URL. Reads `GET /auth/config` from the server. |
| Server client | `api` | `ApiClient` over a `Transport` trait, `ApiError` with status mapping and retry rules, and the GL request and response types. `FetchTransport` is the browser `fetch` transport. `call_session` reads the bearer from the session and signs out on expiry or a 401. |
| API diagnostics | `api::diagnostics` | A bounded ring of recent API failures (variant and time only), shown in the diagnostics panel. |
| Money | `money` | Exact decimal parsing, minor-unit checks (USD, two decimal places), formatting and a balance check. No floating point anywhere. |
| Shared UI kit | `kit` | Pieces K1 to K10: paged and sortable listing, filters from the server's OpenAPI document, the form submit guard, server errors next to a form, money wire shapes, the entity picker, the status badge and transitions, the version conflict view, CSV export and import, and the route link. Logic is plain Rust and tested on the host. |
| Lines editor | `lines` | The shared model for amount rows (kit K9). `ar`, `ap` and `proc` edit lines through it, and it never assumes a ledger. |
| Admin events | `events` | A live view of the server's event bus for `admin` tokens, read with `fetch` as server-sent events. The view states that the bus is not tenant-isolated. |
| UI | `ui` | Shared screen pieces such as `alert` and `not_connected`, built on AppFront. |
| Config | `config` | `API_BASE`, read from the `TPT_API_URL` build-time variable (default `/api`). Holds no secrets. The OIDC client id comes from `tpt-app-erp.toml` through the root package's build script. |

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

A module that links to another domain uses the kit's `links` helper. It returns a link only when a
mounted module serves that path, so a build without that module shows plain text and never a dead
link.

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
- **Exact money.** Amounts are `Decimal` end to end. Stored values are never rounded; display uses
  `money::format_amount`.
- **Tokens stay in memory.** The session is not written to browser storage. The token is redacted
  from `Debug` output. The PKCE verifier and state live in memory only.
- **Stable public types.** Public enums and structs are `#[non_exhaustive]`, so new fields and
  variants are not breaking changes before 1.0.
- **Logic before views.** Kit pieces and the session rules are plain Rust with host tests. The view
  is a small function that returns a `UITree`.

## Platform support

The crate builds for the host (tests run there) and for `wasm32-unknown-unknown`, which is the
target of the browser build. The browser transport (`api::browser::FetchTransport`), the
`wasm-bindgen` glue and the `getrandom` browser feature exist only on `wasm32`. On the host,
`api::DefaultTransport` is `UnconnectedTransport`, so host tests never reach the network.

## Testing

```bash
cargo test -p tpt-app-erp-core
cargo clippy -p tpt-app-erp-core --all-targets -- -D warnings
```

Tests use `tpt-appfront` with its `test` feature for screen checks. The workspace-wide commands
are in the root [README](../../README.md).

## Open items

- The nightly end-to-end run against a real `erp-server` is not yet in CI. See
  [TODO.md](../../TODO.md).
- `kit::csv` import has no mounted route to check its report shape against yet.
- The kit's versioned-edit path (K7) carries `If-Match` and `ETag` through the transport, but no
  screen sends a versioned edit yet.

## Versioning

The version is shared across the workspace (`version.workspace = true`). Before 1.0, a breaking
change to a public type is a new minor version. Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

## Licence

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
