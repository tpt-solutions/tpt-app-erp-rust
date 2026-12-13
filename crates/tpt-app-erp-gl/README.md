# tpt-app-erp-gl

The general-ledger module for TPT App ERP. It adds three screens to a build: the chart of
accounts, one account's balance, and the journal entry form. It is built on the `Module` contract
in [`tpt-app-erp-core`](../tpt-app-erp-core/), and it is the first module on that contract.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## Status

The screens are wired to `erp-server` through the core's session-aware client (`api::gl`):

- **Chart of accounts** loads `GET /gl/accounts` on first view and shows loading, empty, error and
  ready states.
- **Account balance** loads the balance for one account id from the route. It shows the server's
  figure. The module never computes a balance.
- **Journal entry** builds a balanced draft and posts it. Before a request is sent, the form
  checks that the legs balance and says why it cannot post. The check is advisory; the server
  repeats it. A submit is ignored while another is in flight, and after a successful post the
  affected data is reloaded.

The GL screens pass the parity smoke test run locally against a debug bundle. The nightly
end-to-end run against a real `erp-server` is not yet in CI (see [TODO.md](../../TODO.md)).

| Screen | Route | Access | Purpose (spec) |
|--------|-------|--------|----------------|
| Chart of accounts | `/gl` | Signed in | List accounts (UC2) |
| Account balance | `/gl/accounts/:id` | Signed in | Show one account's balance (UC3) |
| Post journal entry | `/gl/journal/new` | Roles `accountant`, `admin` | Enter a balanced journal entry (UC4) |

The journal form is shown only to roles that may post. The core enforces this role gate on the
route and on the nav link. The server enforces it again.

## Enabling the module

The root package chooses its modules in `tpt-app-erp.toml`. `gl` is always compiled in and is the
only module in the default build:

```toml
enabled_modules = ["gl"]
```

The build script checks the id. At startup, `app::modules` in the root package turns each enabled
id into a module with `module_for`, so `"gl"` becomes a `GlModule`. Nav labels can be changed in
the same file, for example `[nav_labels]` with `"/gl" = "Chart of accounts"`.

## Public API

| Item | Purpose |
|------|---------|
| `GlModule` | The module. `id()` is `"gl"`. Provides the nav links and screens above, and handles its messages in `update`. |
| `GlMsg` | The messages the screens send. They travel as `Msg::Module` and are applied in `Module::update`. |
| `state` | The loaded data and request functions: `load_accounts`, `load_balance`, `submit`, plus the draft checks (`blocking_reason`, `build_request`, `is_debit`). |
| `accounts(state)`, `balance(state, account_id)`, `journal(state)` | The screen trees, for callers that build a view without the route table. |

The screen functions return `UITree<Msg>` from AppFront. Each one starts its load the first time it
is shown.

## Adding to the module

1. Add the data call to `tpt_app_erp_core::api::gl` with its request and response types, if the
   server route is not already there.
2. Load it from the screen with `api::load_into` (or `state` loader functions, following the
   existing pattern), and show the loading, empty and error states.
3. Keep the route and access rule in `screens()` and `nav()` the same. Do not check the session in
   the screen function; the core already does.
4. Add a test in `tests/` at the root package, or a unit test here, and run the checks below.

Amounts use `Decimal` from `rust_decimal`. Never use floating point for money.

## Testing

```bash
cargo test -p tpt-app-erp-gl
cargo clippy -p tpt-app-erp-gl --all-targets -- -D warnings
```

The screens are tested from the root package in `tests/gl_screens.rs` (route, load, post and
diagnostics behaviour) and `tests/modules.rs` (module route and role behaviour).

## Versioning

The version is shared across the workspace. Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

## Licence

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
