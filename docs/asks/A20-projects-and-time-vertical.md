# A20: Projects and time vertical (psa)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (2526378), not filed
Source: the server section of [psa.md](../domains/psa.md). The routes below are copied from there.

## Problem
New server vertical for projects, tasks and time entries.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /psa/projects | project_manager write | CRUD (F1 to F5) | 412 |
| CRUD | /psa/tasks | project_manager | CRUD | |
| CRUD | /psa/time-entries | consultant own | CRUD while Draft | |
| POST | /psa/timesheets/{week}/submit | consultant | 200 | 409, 422 |
| POST | /psa/timesheets/{id}/approve, /reject | project_manager | 200 | 403, 409 |
| CRUD | /psa/expenses | consultant own | CRUD | |
| POST | /psa/projects/{id}/bill | finance | 201 invoice id in `ar` | 409 |
| GET | /psa/projects/{id}/budget | viewer and up | `{budget, actual, remaining}` as `Money` | |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
