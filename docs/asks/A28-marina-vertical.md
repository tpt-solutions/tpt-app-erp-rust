# A28: Marina vertical (marina)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (62e9137), not filed
Source: the server section of [marina.md](../domains/marina.md). The routes below are copied from there.

## Problem
New server vertical for berths, slips and yard jobs.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /marina/berths, /marina/vessels, /marina/owners | dockmaster write | CRUD (F1 to F5) | |
| GET | /marina/berths/availability?from=&to=&loa=&beam=&draft= | viewer and up | berths that fit and are free | 422 |
| CRUD | /marina/bookings | dockmaster | CRUD | 409 (conflict), 412 |
| POST | /marina/bookings/{id}/arrive, /depart | dockmaster | 200 | 409 |
| CRUD | /marina/haulouts | yard_manager | lifts, storage slots, dates | 409 |
| CRUD | /marina/work-orders | yard_manager | CRUD; labour, parts | |
| POST | /marina/meters/readings | dockmaster | 201 (power, water) | 422 |
| POST | /marina/billing-runs | office | 202 run (seasonal and utilities) | 409 |
| GET | /marina/bookings/{id}/quote | dockmaster | `{rate, utilities, tax, total}` as `Money` | 422 |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
