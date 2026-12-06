# A15: Quality and compliance vertical (qms)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (qms crate); not filed
Source: the server section of [qms.md](../domains/qms.md). The routes below are copied from there.

## Problem
New server vertical for inspections, nonconformances and records.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /qms/checklists | quality_manager write | CRUD (F1 to F5) | |
| CRUD | /qms/inspections | inspector | CRUD; items carry result and note | 412 |
| POST | /qms/inspections/{id}/complete | inspector | 200 pass or fail | 409 |
| CRUD | /qms/nonconformances | inspector raise | CRUD | |
| POST | /qms/nonconformances/{id}/transition | see states | 200 | 403, 409, 422 |
| CRUD | /qms/actions | quality_manager | corrective and preventive actions | |
| CRUD | /qms/documents | quality_manager | controlled documents with revision | |
| POST | /qms/documents/{id}/approve | quality_manager | 200 new revision effective | 409 |
| GET | /qms/trace?lot= | auditor and up | 200 lot history across domains | 404 |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
