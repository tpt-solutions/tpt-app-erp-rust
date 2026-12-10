# tpt-app-erp-inv

The inventory module for TPT App ERP (wave 2, docs/domains/inv.md). It adds eight screens to a
build: items, one item's levels and moves, stock by location, the stock move history, the record
move form, the valuation, count sheets, and one count sheet. It is built on the `Module` contract in
[`tpt-app-erp-core`](../tpt-app-erp-core/), like the GL and WMS modules.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## Status

- **Items** (`/inv/items`) pages through `GET /inv/items`. Each item links to its own page.
- **Item** (`/inv/items/:id`) loads that item's levels and moves.
- **Stock** (`/inv/stock`) loads `GET /inv/stock` and filters it by item and location in the app.
- **Stock moves** (`/inv/moves`) loads the newest moves, optionally for one item.
- **Record a move** (`/inv/moves/new`) checks the form before sending. A receipt goes into one
  location, an issue comes out of one, a transfer needs both, and an adjustment or count needs
  exactly one. The server repeats every check. Submit is ignored while a post is in flight.
- **Valuation** (`/inv/valuation`) shows the server's values and total. It computes none of them.
- **Count sheets** (`/inv/counts`, `/inv/counts/:id`) open a sheet for a location, save counted
  quantities, and submit, approve or cancel it. Each action is allowed only for the statuses that
  permit it, and the server decides.

Roles follow the server: `viewer`, `storekeeper`, `buyer` and `admin` may read; `storekeeper` and
`admin` may record moves and run count sheets.

Not built yet: item create and edit screens, serial tracking (the server refuses it), and the
client reference that protects a move from a double post after a network error (inv.md section 6).

## Enabling it

The module is compiled in with `--features inv` and listed in `enabled_modules` in
`tpt-app-erp.toml`. It is not in the default build.
