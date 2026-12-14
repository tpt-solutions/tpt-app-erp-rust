# Manufacturing (mes)

Crate: tpt-app-erp-mes      Wave: 3      Server: engine only (no HTTP routes)
Asks: A7                    Status: server built (tpt-erp-rust mes crate, routes 7c5924f); app crate not started

## 1. Purpose and personas
Plan material needs from a bill of materials, run work through the shop floor, and measure how well
machines perform. The engine covers MRP explosion, a work-in-process state machine, defect codes,
rework loops and OEE.

- Planner: explodes a BOM, sees shortages and lead time.
- Operator: moves units through stations and records defects.
- Quality inspector: dispositions defects.
- Plant manager: reads OEE.

## 2. Roles and permissions (PROPOSED)
| Role | Plan (MRP) | Advance WIP | Record defect | Disposition | View OEE |
|------|-----------|-------------|---------------|-------------|----------|
| viewer | no | no | no | no | yes |
| planner | yes | no | no | no | yes |
| operator | no | yes | yes | no | yes |
| inspector | no | yes (inspect) | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A7; engine functions are VERIFIED)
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

## 4. Entities, money and state machines
- WIP state (VERIFIED `wip.rs:47`): Raw, Machined, Welded, Assembled, Inspected, Reworking, Quarantined, Finished, Scrapped.

```
Raw => Machined   Raw => Welded   Machined => Assembled   Welded => Assembled   Assembled => Inspected
Inspected => Finished   Inspected => Scrapped   Inspected => Quarantined   Inspected => Reworking
Reworking => Assembled   Reworking => Quarantined
```
- Defect: code, category, severity, disposition (recommended by `recommended_disposition`, `defects.rs:198`).
- Part and BOM costs, if added, are `Money` objects; the engine has none today.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /mes/mrp | BOM tree and plan (K1, K6) | planner, admin |
| /mes/wip | WIP board by state (K6), units from `GET /mes/wip` | SignedIn |
| /mes/machines/:id/oee | OEE for a machine: availability, performance, quality, OEE; operators record a run | viewer and up (record: operator, admin) |
| /mes/wip/:id | Unit detail: state, rework cycles, defects, and the actions the state and role allow | viewer, planner, operator, inspector, admin |
| /mes/defects/new | Record defect | operator, inspector, admin |
| /mes/oee | OEE per machine (K14) | SignedIn |

The WIP board shows allowed next states only (K6), taken from the transition list above; the server
still decides.

## 6. Flows and validation
Create a unit, advance through stations, inspect, finish or rework. Rework has a budget; when it is
exhausted only Scrap or Quarantine are allowed (`wip.rs:61` error).

| Rule | Client | Server |
|------|--------|--------|
| Only legal next states offered | from list | 409 on illegal |
| Rework budget | display remaining | `ReworkError` |
| OEE inputs consistent | field checks | clamped to [0, 1] |

## 7. Cross-domain links
- Inbound: `proc` supplies parts; `inv` provides on-hand for MRP. Outbound: finished goods into `inv`; defects into `qms`.
- Posting (server, PROPOSED): finish Dr Finished goods, Cr Work in process; scrap Dr Scrap expense, Cr Work in process.

## 8. Module layout
`tpt-app-erp-mes`: `lib.rs`, `api.rs`, `mrp.rs`, `wip.rs`, `defects.rs`, `oee.rs`. Message type `MesMsg`. Uses K14.

## 9. Template notes
Must stay: server-side transitions, rework budget display, OEE shown as ratios. May change: station names,
defect code lists, BOM depth display, board layout, OEE targets.

## 10. Tests and acceptance
Screens: illegal advance, exhausted rework, empty BOM. Contract (after A7): explode and advance. Acceptance:
explode a BOM, run a unit to Finished and one through rework, read OEE.

## 11. Risks, legal notes and open questions
- Unblocked: the A7 routes are live on the server (tpt-erp-rust 7c5924f). Machine telemetry (`telemetry.rs`) arrives over MQTT on the server; the app reads OEE only.
- Industry rules (medical, aerospace traceability) are out of scope; `qms` carries the records.
- Open: floats appear in OEE; keep them out of any money or quantity totals.
