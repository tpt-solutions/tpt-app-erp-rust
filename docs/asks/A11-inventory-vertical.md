# A11: Inventory vertical (inv)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in 463c3c3 (with the additions in inv.md section 3); not filed
Source: the server section of [inv.md](../domains/inv.md). The routes below are copied from there.

## Problem
New server vertical for stock: items, locations, moves, counts and valuation.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /inv/items | see above | CRUD (F1 to F5) | 400, 403, 404, 412 |
| CRUD | /inv/locations | admin | CRUD | |
| GET | /inv/stock | viewer and up | page of `{item, location, on_hand, reserved, available}` | 401, 403 |
| POST | /inv/moves | storekeeper, admin | 201 move | 409 (would go negative), 422 |
| GET | /inv/moves | viewer and up | page of moves | |
| POST | /inv/counts | storekeeper | 201 count sheet | |
| POST | /inv/counts/{id}/submit | storekeeper | 200 variances | 409, 422 |
| POST | /inv/counts/{id}/approve | admin | 200 adjustments posted | 409 |
| GET | /inv/valuation | viewer and up | 200 `{items:[{item, qty, unit_cost, value}], total}` | |

Move body: `{"item":"<id>","from":"<loc|null>","to":"<loc|null>","qty":"5","reason":"receipt|issue|transfer|adjustment|damage|found|count","lot":"optional"}`.
Quantities are decimal strings (units can be fractional). Reason codes mirror the engine in
`examples/wms/src/inventory.rs` (`Reason`, VERIFIED enum: Receipt, Pick, Transfer, CycleCount, Damage, Found, Manual).

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
