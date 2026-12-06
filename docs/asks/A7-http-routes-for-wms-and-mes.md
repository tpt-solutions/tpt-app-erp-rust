# A7: HTTP routes for WMS and MES

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (7c5924f, wms and mes routes); not filed
Source: the server section of [wms.md](../domains/wms.md), [mes.md](../domains/mes.md). The routes below are copied from there.

## Problem
Unblocks wms and mes (wave 3). Both engines exist in tpt-erp-rust; neither has HTTP routes (fact F10).
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

### From wms.md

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

### From mes.md

| Method | Path | Engine function | Notes |
|--------|------|-----------------|-------|
| POST | /mes/mrp/explode | `MrpEngine::explode` (`mrp.rs:61`) | body: BOM tree, demand; returns plan |
| GET | /mes/mrp/{plan}/shortages | `shortages` (`mrp.rs:129`) | part and quantity |
| CRUD | /mes/parts, /mes/boms | new entities | CRUD (F1 to F5) |
| CRUD | /mes/work-orders | new entity | |
| POST | /mes/wip | create item | state `Raw` |
| POST | /mes/wip/{id}/advance | `WipItem::advance` (`wip.rs:93`) | body `{to}`; 409 on illegal jump |
| POST | /mes/wip/{id}/defects | `record_defect` (`:99`) | defect code, severity, note |
| POST | /mes/wip/{id}/rework | `enter_rework`, `complete_rework` (`:107`, `:119`) | rework budget |
| POST | /mes/wip/{id}/finish, /scrap, /quarantine | `finish`, `scrap`, `quarantine` (`:125` to `:137`) | |
| GET | /mes/machines/{id}/oee | `ProductionRun::oee` (`oee.rs:46`) | availability, performance, quality, oee |
| GET | /mes/defect-codes | `lookup_code` (`defects.rs:164`) | |

MRP node (VERIFIED `mrp.rs:20`): part, `qty_per`, `lead_time_days`, `on_hand`, children. Plan output has gross
and net requirements per part and a critical-path lead time. OEE inputs (`oee.rs:13`): planned time, run time,
ideal cycle time, total count, good count; output factors in [0, 1]. These are ratios, not money, so numbers
are acceptable on the wire.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
