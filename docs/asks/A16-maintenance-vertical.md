# A16: Maintenance vertical (cmms)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (cmms crate); not filed
Source: the server section of [cmms.md](../domains/cmms.md). The routes below are copied from there.

## Problem
New server vertical for work orders and maintenance plans.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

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

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
