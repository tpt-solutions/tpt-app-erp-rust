# tpt-app-erp-wms

The warehouse module for TPT App ERP (wms, wave 3). It adds the warehouse screens to a build: stock
at a bin, receiving a lot, picking from a bin, pallet detail and move, cycle counts, the wave
planner, and the pick list in route order. It is built on the `Module` contract in
[`tpt-app-erp-core`](../tpt-app-erp-core/), and it follows the design in
[docs/domains/wms.md](../../docs/domains/wms.md).

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## Status

- The app screens are built and tested on the host.
- The contract test passes against a real `erp-server`: `scripts/contract-test.py` runs 49 wms
  checks against the sibling server (2026-12-10, see [docs/manual-checks.md](../../docs/manual-checks.md)).
- The module is **not in the default build**. `tpt-app-erp.toml` lists only `"gl"`. Shipping it is
  a configuration change, as described below.
- The server contract in `wms.md` section 3 is still marked PROPOSED (ask A7). The engine functions
  behind it are verified.
- The pick list needs `GET /waves/{id}` on the server. That is on branch `wms-wave-route` in
  `tpt-erp-rust`, not merged yet.
- The screens are not yet checked for accessibility, so the wms item in [TODO.md](../../TODO.md)
  stays open.

## Screens

| Screen | Route | Roles that may open it | Purpose |
|--------|-------|------------------------|---------|
| Stock at a bin | `/wms/stock` | `viewer`, `receiver`, `picker`, `supervisor`, `admin` | Look up stock by bin or item. The server's answer is shown, never recomputed. |
| Receive a lot | `/wms/receive` | `receiver`, `supervisor`, `admin` | Book a delivery into a lot at a bin. |
| Pallet detail and move | `/wms/pallets/:lpn` | Any signed-in user to view; `receiver`, `supervisor`, `admin` to move | Show one pallet (LPN) and move it to another bin. |
| Pick from a bin | `/wms/pick` | `picker`, `supervisor`, `admin` | Pick stock against an order, from a bin and lot. |
| Cycle counts | `/wms/counts` | `supervisor`, `admin` | Start a count for a bin, enter the counted quantities, and reconcile with a reason. |
| Plan a wave | `/wms/waves` | `supervisor`, `admin` | Order a set of bins by walking distance for one wave. |
| Pick list | `/wms/pick-list` | `picker`, `supervisor`, `admin` | Show a planned wave's pick list in route order. |

The nav labels are set in the module's `nav()`. A build can change them with `[nav_labels]` in
`tpt-app-erp.toml`.

## Public API

| Item | Purpose |
|------|---------|
| `WmsModule` | The module, id `wms`. Provides the nav links and screens above and handles its messages in `update`. |
| `WmsMsg` | The messages the screens send. They travel as `Msg::Module` and are applied in `Module::update`. |
| `LookupField` | Which stock lookup field a change is for (`Bin` or `Item`). |
| `VIEW_ROLES`, `RECEIVE_ROLES`, `PICK_ROLES`, `COUNT_ROLES`, `PLAN_ROLES` | The role lists for each screen. The server enforces its own permissions too. |
| `state` | The loaded data and the request functions: `load_stock`, `post_receipt`, `post_pick`, `post_move`, `start_count`, `post_count`, `post_wave`, `load_pick_list`, and the checks that run before a request (`check_receipt`, `check_pick`, `check_wave`, `check_count`). |
| `stock_screen`, `receive_screen`, `pick_screen`, `wave_screen`, `pick_list_screen`, `counts_screen` | Build a screen body without the route table, for callers that place the screen themselves. |

The screens are functions of the state. A message updates the state, and the route is rendered
again from it.

## Design rules

- **The server owns the stock.** The app shows what `GET /wms/stock` returned and sends receipts,
  picks, moves, counts and waves. It never changes a quantity itself.
- **Whole quantities.** Quantities are whole numbers, as the engine stores them. The receipt and
  pick checks reject anything else before a request is sent.
- **The server decides.** The app's checks mirror some server rules so a person sees a problem
  early. The server repeats every check and returns 409 on insufficient stock or 412 on a version
  conflict.
- **Tenant isolation.** The state is scoped to the session's tenant. If the tenant changes, the old
  tenant's data is dropped first.

## Enabling the module

The root package chooses its modules in `tpt-app-erp.toml`, and the module's feature is enabled at
build time:

```toml
# tpt-app-erp.toml
enabled_modules = ["gl", "wms"]
```

```bash
trunk build --release --features wms
```

`build.rs` checks the id and refuses a listed module whose feature is off. Known ids are `gl`,
`rates` and `wms`. An unknown id fails the build.

## Testing

```bash
cargo test -p tpt-app-erp-wms
cargo clippy -p tpt-app-erp-wms --all-targets -- -D warnings
```

Screen and route tests for this module are in [`tests/wms_screens.rs`](../../tests/wms_screens.rs).
The server contract is checked by `scripts/contract-test.py` against a running `erp-server`.

## Versioning

The version is shared across the workspace. Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

## Licence

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
