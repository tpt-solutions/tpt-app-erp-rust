# A21: Field service vertical (fsm)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (0694ee5), not filed
Source: the server section of [fsm.md](../domains/fsm.md). The routes below are copied from there.

## Problem
New server vertical for jobs, technicians and visits.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /fsm/customers, /fsm/sites, /fsm/equipment | dispatcher write | CRUD (F1 to F5) | |
| CRUD | /fsm/jobs | dispatcher | CRUD | 412 |
| POST | /fsm/jobs/{id}/assign | dispatcher | 200 | 409 (technician busy) |
| POST | /fsm/jobs/{id}/transition | see states | 200 | 403, 409 |
| POST | /fsm/jobs/{id}/time, /parts | technician | 201 | 409, 422 |
| POST | /fsm/jobs/{id}/signoff | technician | 200 signature reference | 409 |
| POST | /fsm/jobs/{id}/invoice | office | 201 invoice id in `ar` | 409 |
| GET | /fsm/schedule?day= | dispatcher | 200 jobs by technician | |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
