# A31: OMS returns, order transitions and backorder fulfilment routes

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in 2211ff1 (partial: receive and refund are not routed); not filed
Source: the server section of [oms.md](../domains/oms.md). The routes below are copied from there.

## Problem
The OMS engine has these paths but no HTTP routes.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| GET, POST | /oms/products | see section 2 | list page (F2); 201 row | 401, 403 | VERIFIED `catalog.rs:129` |
| GET, PUT, DELETE | /oms/products/{id} | see section 2 | row with ETag | 401, 403, 404, 412 | VERIFIED |
| GET, POST | /oms/orders | see section 2 | list page; 201 row | 401, 403 | VERIFIED `catalog.rs:134` |
| GET, PUT, DELETE | /oms/orders/{id} | staff for write | row with ETag | 401, 403, 404, 412 | VERIFIED |
| GET | /oms/products/export.csv, /oms/orders/export.csv | List policy | CSV | 401, 403 | VERIFIED (F1) |
| POST | /oms/checkout | any authenticated (F8) | 200 `CheckoutOutcome` | 500 plain text (F7) | VERIFIED `checkout.rs:209`, `:222` |
| POST | /oms/orders/{id}/transition | staff | 200 order | 409, 422 | PROPOSED A31 |
| POST | /oms/orders/{id}/returns | customer own, staff | 201 return | 409, 422 | PROPOSED A31 |
| POST | /oms/backorders/fulfill | staff | 200 outcome | 409 | PROPOSED A31; engine exists in `saga.rs` |

Checkout body (VERIFIED `checkout.rs:31`): a bare JSON array `[{"sku":"<id>","qty":2,"unit_price":{"amount":"10.00","currency":"USD"}}]`.
Response (VERIFIED `checkout.rs:39`): `{status, transaction_id, subtotal, discount, total, promo_applied, backorders:[{sku,qty}]}`
with money as `Money` objects. Every error is HTTP 500 with a plain-text message (F7), so the
client cannot tell a short-stock failure from a server fault until A10 is done.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
