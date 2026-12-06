# A22: Construction vertical (con)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (2921474), not filed
Source: the server section of [construction.md](../domains/construction.md). The routes below are copied from there.

## Problem
New server vertical for projects, cost codes and retention.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /con/jobs, /con/cost-codes | project_manager write | CRUD (F1 to F5) | 412 |
| CRUD | /con/budgets | project_manager | budget lines per cost code (`Money`) | |
| CRUD | /con/subcontracts | contracts admin | CRUD | |
| CRUD | /con/change-orders | project_manager | CRUD | |
| POST | /con/change-orders/{id}/approve | project_manager | 200 budget updated | 403, 409 |
| POST | /con/costs | foreman | 201 cost entry | 422 |
| POST | /con/claims | project_manager, accounts | 201 progress claim | 409, 422 |
| GET | /con/jobs/{id}/costing | viewer and up | `{budget, committed, actual, forecast, variance}` | |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
