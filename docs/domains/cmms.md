# Maintenance (cmms)

Crate: tpt-app-erp-cmms      Wave: 3      Server: new vertical
Asks: A16                    Status: server built (tpt-erp-rust cmms crate); app crate not started

## 1. Purpose and personas
Keep equipment running: asset register, preventive schedules, work orders, parts, and downtime.
Sets the work-order pattern that `fsm` and `con` reuse.

- Technician: sees assigned work orders, records time and parts.
- Maintenance planner: schedules preventive work, assigns, orders parts.
- Plant manager: reads downtime and backlog.

## 2. Roles and permissions (PROPOSED)
| Role | View | Raise request | Plan and assign | Complete work | Edit assets |
|------|------|---------------|-----------------|---------------|-------------|
| requester | own | yes | no | no | no |
| technician | assigned | yes | no | yes | no |
| planner | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A16)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /cmms/assets | planner write | CRUD (F1 to F5) | |
| CRUD | /cmms/schedules | planner | preventive rules (interval by days or meter) | |
| CRUD | /cmms/work-orders | see roles | CRUD | 412 |
| POST | /cmms/work-orders/{id}/transition | see states | 200 | 403, 409, 422 |
| POST | /cmms/work-orders/{id}/time | technician | 201 time entry | 422 |
| POST | /cmms/work-orders/{id}/parts | technician | 201 part use (stock issue posted) | 409 |
| POST | /cmms/assets/{id}/meter | technician | 201 reading | 422 |
| GET | /cmms/assets/{id}/downtime | viewer and up | 200 `{events, total}` | |
| GET | /cmms/backlog | planner | 200 | |

## 4. Entities, money and state machines
- Asset: id, tag, name, location, parent asset, criticality, fixed-asset link, active. Meter reading: asset, value, time.
- Work order: id, asset, kind (breakdown, preventive, inspection), priority, assignee, status, labour and parts cost (`Money`).
- Work order: `Requested => Approved`, `Approved => Scheduled`, `Scheduled => InProgress`, `InProgress => OnHold`,
  `OnHold => InProgress`, `InProgress => Completed`, `Completed => Closed`, `Requested => Rejected`.
- Time is hours as decimal strings. Cost totals are server-computed.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /cmms/work-orders | Table and board (K1, K2, K6) | SignedIn |
| /cmms/work-orders/:id | Detail: tasks, time, parts, history | SignedIn |
| /cmms/my-work | Technician list: the orders the server returns to the technician (`my_work.rs`) | technician, planner, admin |
| /cmms/assets | Asset tree and detail (K1, K14) | SignedIn |
| /cmms/schedules | Preventive schedules | planner, admin |
| /cmms/assets/:id/downtime | Breakdown downtime of one asset: each finished breakdown and the total hours | planner, admin |
| /cmms/backlog | Backlog and downtime | planner, admin |

## 6. Flows and validation
Request, approve, schedule, work, complete, close. Preventive schedules generate work orders on the server.

| Rule | Client | Server |
|------|--------|--------|
| Cannot complete without time entry (configurable) | warn | 422 |
| Part issue not above stock | warn | 409 |
| Meter readings never decrease | warn | 422 |

Double submit: disable time and part entries in flight, because they add cost.

## 7. Cross-domain links
- Posting (server): parts issue Dr Maintenance expense, Cr Inventory; labour cost to expense.
- Links: `fa` asset records, `inv` parts, `fsm` customer-site equivalent, `qms` safety findings, `psa` none.

## 8. Module layout
`tpt-app-erp-cmms`: `lib.rs`, `api.rs`, `assets.rs`, `work_orders.rs`, `schedules.rs`, `downtime.rs`. Message type `CmmsMsg`. Uses K13 (calendar) and K14.

## 9. Template notes
Must stay: server-generated preventive orders, stock-checked part use, status transitions on the server. May change:
asset fields, priorities, work order kinds, checklists, downtime categories.

## 10. Tests and acceptance
Screens: technician sees only assigned orders, forbidden approve. Contract: work order to completion with a part
issue. Acceptance: a preventive order appears on schedule and closes with cost.

## 11. Risks, legal notes and open questions
- Safety-critical maintenance (lifts, pressure vessels) has legal inspection duties. The app records, it does not certify.
- Lockout and tagout steps are checklists only.
- Open: meter-based schedules need reliable readings; IoT feed is a later option over MQTT.
