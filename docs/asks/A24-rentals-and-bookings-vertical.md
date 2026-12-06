# A24: Rentals and bookings vertical (rent)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (b35dfee), not filed
Source: the server section of [rent.md](../domains/rent.md). The routes below are copied from there.

## Problem
New server vertical for rental items, bookings and returns.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /rent/resources | rental_manager write | CRUD (F1 to F5); kind, rate card | |
| CRUD | /rent/customers | agent | CRUD | |
| GET | /rent/availability?resource=&from=&to= | viewer and up | `{free:bool, conflicts:[...]}` | 422 |
| CRUD | /rent/bookings | agent | CRUD | 409 (conflict), 412 |
| POST | /rent/bookings/{id}/confirm, /cancel | agent | 200 (deposit and fees computed) | 409 |
| POST | /rent/bookings/{id}/checkout, /checkin | agent | 200 condition notes | 409 |
| POST | /rent/bookings/{id}/charges | agent, manager | 201 extra charge | 422 |
| GET | /rent/bookings/{id}/quote | agent | `{rent, deposit, fees, total}` as `Money` | 422 |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
