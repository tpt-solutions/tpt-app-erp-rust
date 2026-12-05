# A12: Receivables and billing vertical (ar)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in db22dcc; not filed
Source: the server section of [ar.md](../domains/ar.md). The routes below are copied from there.

## Problem
New server vertical for invoices, receipts and aging.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /ar/customers | biller, admin write | CRUD (F1 to F5) | |
| CRUD | /ar/invoices | biller write while Draft | CRUD, row has ETag | 412 |
| POST | /ar/invoices/{id}/issue | biller | 200 invoice (number assigned, ledger posted) | 409, 422 |
| POST | /ar/invoices/{id}/void | admin | 200 | 409 |
| POST | /ar/invoices/{id}/payments | collector | 201 payment | 409 (overpay), 422 |
| POST | /ar/credit-notes | biller | 201 | 422 |
| GET | /ar/ageing | viewer and up | `{buckets:[{label, amount}], customers:[...]}` | |
| GET | /ar/customers/{id}/statement | viewer and up | 200 | 404 |

Invoice body: `{"customer":"<id>","date":"2026-12-05","due":"2027-01-04","lines":[{"description":"","qty":"2","unit_price":{"amount":"10.00","currency":"USD"},"tax_code":"S"}]}`.
Response adds `number`, `subtotal`, `tax`, `total`, `paid`, `balance`, `status` as `Money` objects. The server
computes tax and totals (`gl/src/tax.rs` pattern); the app shows them.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
