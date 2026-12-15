# Inventory (inv)

Crate: tpt-app-erp-inv      Wave: 2      Server: new vertical
Asks: A11                   Status: screens built and tested 2026-12-16 (accepted as written); the stock table question is decision 9 in docs/design-decisions.md

## 1. Purpose and personas
Know what stock exists, where, and what it is worth. `inv` is the quantity and valuation record.
Bin-level operations (putaway, picking, pallets) belong to `wms`. A business without a warehouse
system uses `inv` alone.

- Storekeeper: receives, issues, transfers, counts stock.
- Buyer: checks availability and reorder points.
- Finance reviewer: checks stock value against the ledger.

## 2. Roles and permissions (PROPOSED)
| Role | View stock | Move stock | Adjust or count | Edit items |
|------|-----------|-----------|-----------------|-----------|
| viewer | yes | no | no | no |
| storekeeper | yes | yes | yes | no |
| buyer | yes | no | no | yes |
| admin | yes | yes | yes | yes |

## 3. Server contract (A11, built in tpt-erp-rust 463c3c3)

Built as listed. Additions beyond the table: `GET /inv/moves` (history), `GET|PUT /inv/counts/{id}` (read and enter counts; the table's count routes need these to enter quantities), `POST /inv/counts/{id}/cancel`. Serial tracking is refused until built.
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

## 4. Entities, money and state machines
- Item: id, sku, name, unit of measure, tracking (none, lot, serial), reorder point, standard cost (`Money`), active.
- Location: id, code, name, kind (warehouse, store, van, virtual).
- Move: id, item, from, to, qty, reason, lot, serial, actor, time. Append-only; an error is fixed by a reversing move.
- Stock level: derived read model. Never edited directly.
- Count sheet states: `Draft => Counting => Submitted => Approved`; `Submitted => Counting` (recount); `Draft => Cancelled`.
- Costing: average or FIFO set per tenant on the server. The app shows `unit_cost` and `value` as `Money`.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /inv/items | Item table (K1, K2, K8) | SignedIn |
| /inv/items/:id | Item detail: levels by location, moves (K1, K7) | SignedIn; edit buyer, admin |
| /inv/stock | Stock by location | SignedIn |
| /inv/moves/new | Record move (K3, K5) | storekeeper, admin |
| /inv/counts, /inv/counts/:id | Count sheets (K1, K6) | storekeeper, admin |
| /inv/valuation | Valuation | SignedIn |

## 6. Flows and validation
Receive stock: choose item, location, quantity, optional lot, submit. Count: print or open the sheet,
enter counted quantities, submit, an approver posts adjustments.

| Rule | Client | Server |
|------|--------|--------|
| Quantity positive | field | 422 |
| Cannot issue more than on hand | display warning | 409 |
| Lot required for tracked items | form requires | 422 |
| Count adjustment needs approval | hide approve | 403 |

Double submit: disable in flight. A retry after a network error could double a receipt; the server
should accept a client reference (ask A4 pattern) and the module sends one. Until then warn.

## 7. Cross-domain links
- Posting (server side): receipt Dr Inventory, Cr Goods received not invoiced (or AP); issue Dr Cost of
  goods sold, Cr Inventory; adjustment Dr or Cr Inventory variance.
- Links: `proc` receipts, `oms` and `pos` sales reduce stock, `wms` bins (route path), `mes` consumption.

## 8. Module layout
`tpt-app-erp-inv`: `lib.rs`, `api.rs`, `items.rs`, `stock.rs`, `moves.rs`, `counts.rs`, `valuation.rs`. Message
type `InvMsg`. Nav: Items, Stock, Counts, Valuation.

## 9. Template notes
Must stay: moves are append-only, levels come from the server, count approval gate. May change: item
attributes, location kinds, reason code labels, tracking options, count sheet layout.

## 10. Tests and acceptance
Screens: empty stock, negative-issue error, forbidden adjust. Contract: move then read stock. Acceptance:
receive, issue, count and see the valuation change.

## 11. Risks, legal notes and open questions
- Valuation method and its effect on tax reporting are accounting-policy choices; the app shows the
  server's number only.
- Open: do `inv` and `wms` share one stock table on the server? A11 and A7 must agree.
