# A23: Property and real estate vertical (re)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (4a7bd17), not filed
Source: the server section of [re.md](../domains/re.md). The routes below are copied from there.

## Problem
New server vertical for properties, units and leases.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /re/properties, /re/units, /re/tenants | property_manager write | CRUD (F1 to F5) | |
| CRUD | /re/leases | property_manager | CRUD | 412 |
| POST | /re/leases/{id}/activate, /terminate, /renew | property_manager | 200 | 409, 422 |
| POST | /re/charge-runs | property_manager | 202 run; charges created | 409 |
| POST | /re/leases/{id}/payments | bookkeeper | 201 | 409, 422 |
| GET | /re/leases/{id}/ledger | viewer and up | charges, payments, balance (`Money`) | |
| GET | /re/arrears | viewer and up | list | |
| CRUD | /re/maintenance-requests | tenant or manager | CRUD | |
| GET | /re/owners/{id}/statement | owner, manager | 200 | 404 |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
