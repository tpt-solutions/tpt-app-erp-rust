# A13: Payables vertical (ap)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (ap crate); not filed
Source: the server section of [ap.md](../domains/ap.md). The routes below are copied from there.

## Problem
New server vertical for supplier bills and payments.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /ap/vendors | ap_clerk write | CRUD (F1 to F5) | |
| POST | /ap/vendors/{id}/bank-change | ap_clerk | 202 pending change | 422 |
| POST | /ap/vendors/{id}/bank-change/approve | approver | 200 | 403 (same user), 409 |
| CRUD | /ap/bills | ap_clerk while Draft | CRUD | 412 |
| POST | /ap/bills/{id}/submit | ap_clerk | 200 | 409, 422 |
| POST | /ap/bills/{id}/approve | approver | 200 (ledger posted) | 403 (own bill), 409 |
| POST | /ap/bills/{id}/reject | approver | 200 | 409 |
| POST | /ap/payments | treasurer | 201 payment | 409, 422 |
| GET | /ap/bills/{id}/match | viewer and up | `{po, receipt, variances:[...]}` | 404 |
| GET | /ap/ageing | viewer and up | buckets | |

Bill body mirrors the `ar` invoice with `vendor`, `vendor_ref`, `date`, `due`, `lines`, and an optional `po` id.
Totals are server-computed `Money` objects.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
