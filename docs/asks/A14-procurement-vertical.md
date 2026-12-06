# A14: Procurement vertical (proc)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (proc crate); not filed
Source: the server section of [proc.md](../domains/proc.md). The routes below are copied from there.

## Problem
New server vertical for purchase requests, orders and receipts.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /proc/suppliers | buyer write | CRUD (F1 to F5) | |
| CRUD | /proc/requisitions | requester own | CRUD | 412 |
| POST | /proc/requisitions/{id}/submit, /approve, /reject | requester, approver | 200 | 403, 409 |
| POST | /proc/requisitions/{id}/to-po | buyer | 201 PO | 409 |
| CRUD | /proc/orders | buyer while Draft | CRUD | 412 |
| POST | /proc/orders/{id}/submit, /approve, /cancel, /close | see states | 200 | 403, 409 |
| POST | /proc/orders/{id}/receipts | receiver | 201 receipt (stock moves posted) | 409 (over-receipt), 422 |
| GET | /proc/orders/{id}/receipts | viewer and up | list | |

PO body: `{"supplier":"<id>","expected":"2026-12-20","lines":[{"item":"<id>","qty":"10","unit_cost":{"amount":"4.00","currency":"USD"}}]}`.
Receipt body: `{"lines":[{"line":1,"qty":"6","lot":"optional"}]}`.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
