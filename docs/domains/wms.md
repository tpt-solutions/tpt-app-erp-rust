# Warehouse and 3PL (wms)

Crate: tpt-app-erp-wms      Wave: 3      Server: engine only (no HTTP routes)
Asks: A7                    Status: design accepted by the owner 2026-12-10; server routes live (tpt-erp-rust 7c5924f);
app crate `tpt-app-erp-wms` built with stock by bin, receiving, bin pick, pallet detail and move, cycle counts, the wave planner, and the pick list in route order (not enabled in the default build).
The pick list needs `GET /waves/{id}` on the server (branch `wms-wave-route` in tpt-erp-rust, not merged yet).

## 1. Purpose and personas
Run a warehouse at bin level: receive into lots, put away on pallets, pick efficiently, count, and
replenish. The engine is event-sourced and has IoT ingestion. `inv` holds company-wide quantity and
value; `wms` holds the physical detail. A third-party logistics provider uses `wms` per client tenant.

- Receiver: books deliveries into lots and pallets.
- Picker: follows pick routes on a handheld.
- Warehouse supervisor: waves, counts, replenishment, exceptions.

## 2. Roles and permissions (PROPOSED)
| Role | View stock | Receive and putaway | Pick | Count and adjust | Plan waves |
|------|-----------|---------------------|------|------------------|-----------|
| viewer | yes | no | no | no | no |
| receiver | yes | yes | no | no | no |
| picker | yes | no | yes | no | no |
| supervisor | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A7; engine functions are VERIFIED)
| Method | Path | Engine function | Notes |
|--------|------|-----------------|-------|
| GET | /wms/stock?item=&bin= | `on_hand`, `lots`, `version` (`inventory.rs:434`, `:734`) | page of stock by key |
| POST | /wms/receipts | `receive_lot` (`inventory.rs:490`) | lot number, quantity, bin |
| POST | /wms/picks | `pick`, `pick_from_lot`, `pick_from_pallet` (`:572`, `:645`, `:815`) | 409 on insufficient stock |
| POST | /wms/pallets | `create_pallet` (`:749`) | LPN with lines |
| POST | /wms/pallets/{lpn}/move | `move_pallet` (`:789`) | to bin |
| GET | /wms/pallets/{lpn} | `pallet` (`:966`) | |
| POST | /wms/counts | `generate_count_task` (`:973`) | per bin |
| POST | /wms/counts/{id}/reconcile | `reconcile_count` (`:989`) | reason-coded adjustment |
| GET | /wms/serials/{sn} | `serial_location` (`:741`) | where is this serial |
| POST | /wms/waves | picking route strategies, `picking.rs` | returns ordered bins, compares strategies |
| GET | /wms/ingest/stats | `run_pipeline` stats (`ingest.rs:84`) | scanner and sensor feed health |

Movement types (VERIFIED `inventory.rs:65`): Received(u32), Picked(u32), Adjusted(i64), and a reason-coded
Adjustment. Reasons (`:91`): Receipt, Pick, Transfer, CycleCount, Damage, Found, Manual. Writes carry a
version for optimistic concurrency (`apply_versioned`, `:393`), so the HTTP layer returns 412 on conflict.

## 4. Entities, money and state machines
- Stock key: item (sku), bin, optional lot. Lot: number, quantity, receipt date, expiry. Pallet: LPN, lines, bin.
  Serial: number and its location. Count task: bin, expected lines.
- Quantities are integers in the engine. Fractional units are out of scope until the engine changes.
- No money fields; valuation is `inv`. Putaway and pick tasks have status `Open => InProgress => Done`
  (PROPOSED; the engine has no task entity).

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /wms/stock | Stock by bin, lot (K1, K2, K12) | SignedIn |
| /wms/receive | Receiving (scan or key) | receiver, supervisor, admin |
| /wms/pick | Pick list in route order (handheld layout) | picker, supervisor, admin |
| /wms/pallets/:lpn | Pallet detail and move | SignedIn |
| /wms/counts | Cycle counts | supervisor, admin |
| /wms/waves | Wave planner: compare route strategies | supervisor, admin |

Handheld screens are single column, large targets, and keyboard-wedge scanner input. States include a
"scanner offline" banner when the ingest stats show a stalled feed.

## 6. Flows and validation
Receive to lot, put away to bin, pick to order, count and reconcile. The engine never lets a bin go
negative; the app shows the 409 message.

| Rule | Client | Server |
|------|--------|--------|
| Lot required for tracked item | form | 422 |
| Pick not above on hand | display | 409 |
| Count variance needs a reason | form | 422 |
| Stale version | reload prompt | 412 |

## 7. Cross-domain links
- Inbound: `proc` receipts, `oms` pick requests. Outbound: `inv` stock levels, `tms` loads, `ar` 3PL storage billing.
- Posting is `inv` valuation; `wms` itself has no ledger postings.

## 8. Module layout
`tpt-app-erp-wms`: `lib.rs`, `api.rs`, `stock.rs`, `receiving.rs`, `picking.rs`, `pallets.rs`, `counts.rs`, `waves.rs`.
Message type `WmsMsg`. Uses K12 (lot trace tree) from the widgets crate.

## 9. Template notes
Must stay: server-owned stock, versioned writes, reason-coded adjustments. May change: bin naming, scanner
input source, label text, count rules, wave strategy display.

## 10. Tests and acceptance
Screens: receive, pick shortage, stale version. Contract (after A7): receipt then pick. Acceptance: a lot is
received, a pallet moved, a pick routed and a count reconciled.

## 11. Risks, legal notes and open questions
- Unblocked: the A7 routes are live on the server (tpt-erp-rust 7c5924f). The crate may now be scaffolded.
- Hazardous goods and food-safety recall rules are not modelled; lot trace supports a recall report only.
- Open: units are integers. Is that acceptable for bulk or weighed goods? Until the engine takes fractional
  units, the K11 scale entry cannot feed a receipt: the receive screen takes whole numbers only, and
  says so on the screen. Accepting a weighed receipt would round a stored quantity, which the rules forbid.
