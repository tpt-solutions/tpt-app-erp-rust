# A29: Nursery vertical (nurs)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (30f4068), not filed
Source: the server section of [nurs.md](../domains/nurs.md). The routes below are copied from there.

## Problem
New server vertical for batches, beds and plant records.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /nurs/varieties, /nurs/locations, /nurs/containers | manager write | CRUD (F1 to F5) | |
| CRUD | /nurs/batches | grower | CRUD with ETag | 412 |
| POST | /nurs/batches/{id}/transition | grower | 200 stage change (for example sown to potted) | 409, 422 |
| POST | /nurs/batches/{id}/move | grower | 200 location change, optional split | 409 |
| POST | /nurs/batches/{id}/loss | grower | 201 (count, reason) | 409 (above live count) |
| GET | /nurs/availability?from=&variety= | viewer and up | quantities by ready date | |
| POST | /nurs/orders | sales | 201 order with allocations | 409 (short), 422 |
| POST | /nurs/orders/{id}/pick, /dispatch | sales | 200 | 409 |
| POST | /nurs/batches/{id}/health-records | grower | 201 (inspection, treatment) | 422 |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
