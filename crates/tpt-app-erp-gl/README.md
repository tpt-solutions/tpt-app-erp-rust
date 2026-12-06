# tpt-app-erp-gl

The general-ledger module for TPT App ERP. It adds three screens to a build: the chart of
accounts, one account's balance, and the journal entry form. It is built on the `Module` contract
in [`tpt-app-erp-core`](../tpt-app-erp-core/).

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## Status

Scaffold. Each screen returns its frame and states that no data is loaded. The screens are not
yet wired to the API client in the core (`api::gl`). That wiring is milestone M1.

| Screen | Route | Access | Purpose (spec) |
|--------|-------|--------|----------------|
| Chart of accounts | `/gl` | Signed in | List accounts (UC2) |
| Account balance | `/gl/accounts/:id` | Signed in | Show one account's balance (UC3) |
| Post journal entry | `/gl/journal/new` | Roles `accountant`, `admin` | Enter a balanced journal entry (UC4) |

The journal form is shown only to roles that may post. The core enforces this role gate on the
route and on the nav link. The server enforces it again.

## Enabling the module

The root package chooses its modules in `tpt-app-erp.toml`:

```toml
enabled_modules = ["gl"]
```

The build script checks the id. At startup, `app::modules` in the root package turns each enabled
id into a module with `module_for`, so `"gl"` becomes a `GlModule`.

## Public API

| Item | Purpose |
|------|---------|
| `GlModule` | The module. `id()` is `"gl"`. Provides the nav links and screens above. |
| `accounts()` | The chart-of-accounts screen tree. |
| `balance(account_id)` | The balance screen tree for one account id. |
| `journal()` | The journal entry screen tree. |

The screen functions return `UITree<Msg>` from AppFront. They do not fetch data yet.

## Adding to the module

1. Add the screen's data call to `tpt_app_erp_core::api::gl`, with its request and response types.
2. Load it with `api::load_into` from the screen, replacing the frame.
3. Keep the route and access rule in `screens()` and `nav()` the same. Do not check the session in
   the screen function; the core already does.
4. Add a test in `tests/` at the root package, or a unit test here, and run the checks below.

Amounts use `Decimal` from `rust_decimal`. Never use floating point for money.

## Testing

```bash
cargo test -p tpt-app-erp-gl
cargo clippy -p tpt-app-erp-gl --all-targets -- -D warnings
```

The module's route and role behaviour is also tested from the root package in
`tests/modules.rs` and `tests/screens.rs`.

## Versioning

The version is shared across the workspace. Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

## Licence

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
