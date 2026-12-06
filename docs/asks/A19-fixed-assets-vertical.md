# A19: Fixed assets vertical (fa)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (39596b9); not filed
Source: the server section of [fa.md](../domains/fa.md). The routes below are copied from there.

## Problem
New server vertical for assets, depreciation and disposal.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /fa/categories | accountant | CRUD; method, life, residual rule | |
| CRUD | /fa/assets | accountant | CRUD with ETag | 412 |
| POST | /fa/assets/{id}/place-in-service | accountant | 200 schedule created | 409 |
| GET | /fa/assets/{id}/schedule | viewer and up | 200 `{periods:[{period, depreciation, accumulated, net}]}` | 404 |
| POST | /fa/depreciation-runs | accountant | 201 run (journal posted) | 409 (period closed or already run), 422 |
| POST | /fa/assets/{id}/dispose | accountant | 200 gain or loss | 409 |
| GET | /fa/register | viewer and up | 200 totals by category | |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
