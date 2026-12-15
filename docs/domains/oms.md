# E-commerce orders and catalog (oms)

Crate: tpt-app-erp-oms      Wave: 1      Server: ready (catalog CRUD, orders CRUD, checkout)
Asks: A10, A31              Status: design draft

Rate cards (ask A34, `docs/domains/rates.md`): shipping, promotions, loyalty accrual, tax code mapping. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Manage the product catalog, see orders, and check out a basket. The server runs a saga that
reserves stock, applies a promotion, posts the sale to the ledger, and ships.

- Merchandiser (staff): maintains products and prices.
- Order desk (staff): looks up orders, handles returns and backorders.
- Customer: browses the catalog and places orders. Never edits an existing order.

## 2. Roles and permissions
| Role | List and read products | Change products | Create order | Update or delete order | Checkout |
|------|------------------------|-----------------|--------------|------------------------|----------|
| staff, admin | yes | yes | yes | yes | yes |
| any other role (customer) | yes | no | yes | no | yes (F8) |

VERIFIED: `examples/oms/src/catalog.rs:145` (`STAFF_ROLES`), policies `CatalogAuth` and `CustomerAuth`
at `:133` (products) and `:138` (orders) and below (re-checked 2026-12-16 against tpt-erp-rust). The checkout handler checks no role (F8).

## 3. Server contract
| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| GET, POST | /oms/products | see section 2 | list page (F2); 201 row | 401, 403 | VERIFIED `catalog.rs:133` |
| GET, PUT, DELETE | /oms/products/{id} | see section 2 | row with ETag | 401, 403, 404, 412 | VERIFIED |
| GET, POST | /oms/orders | see section 2 | list page; 201 row | 401, 403 | VERIFIED `catalog.rs:138` |
| GET, PUT, DELETE | /oms/orders/{id} | staff for write | row with ETag | 401, 403, 404, 412 | VERIFIED |
| GET | /oms/products/export.csv, /oms/orders/export.csv | List policy | CSV | 401, 403 | VERIFIED (F1) |
| POST | /oms/checkout | any authenticated (F8) | 200 `CheckoutOutcome` | 500 plain text (F7) | VERIFIED `checkout.rs:245` (route), `:262` (handler) |
| POST | /oms/orders/{id}/transition | staff | 200 order | 409, 422 | VERIFIED `operations.rs` (A31, tpt-erp-rust 2211ff1) |
| POST | /oms/orders/{id}/returns | customer own, staff | 201 return | 409, 422 | VERIFIED `operations.rs` (A31, 2211ff1) |
| POST | /oms/returns/{id}/authorize, `/receive`, `/refund` | staff | 200 return (refund adds `transaction_id`) | 404, 409, 500 | VERIFIED `operations.rs` (A31, tpt-erp-rust, this commit) |
| POST | /oms/returns/{id}/reject | staff | 200 return | 404, 409 | VERIFIED `operations.rs` (tpt-erp-rust d49e4cc); requested returns only, a reject after authorisation is refused until stock and refund rules are decided |
| POST | /oms/backorders/fulfill | staff | 200 outcome | 409 | VERIFIED `operations.rs` (A31, 2211ff1); engine in `saga.rs` |

Checkout body (VERIFIED `checkout.rs:39`): a bare JSON array `[{"sku":"<id>","qty":2,"unit_price":{"amount":"10.00","currency":"USD"}}]`.
Response (VERIFIED `checkout.rs:47`): `{status, transaction_id, subtotal, discount, total, promo_applied, backorders:[{sku,qty}]}`

Backorder fulfilment body: `{"lines": [{"sku", "qty"}]}`, the same `{sku, qty}` pairs. The server prices each line from the catalog, so the client sends no price (spec 16.1: the server is authoritative for money).
with money as `Money` objects. Every error is HTTP 500 with a plain-text message (F7), so the
client cannot tell a short-stock failure from a server fault until A10 is done.

## 4. Entities, money and state machines
- Product: `id`, `sku` (1 to 64 chars, required), `name` (1 to 256, required), `price` (`Money`), `stock_on_hand` (i64),
  audit fields. VERIFIED `catalog.rs`.
- Order: `id`, `customer`, `status`, `lines[{product, sku, qty, unit_price}]`, `total` (`Money`), audit.
- Order status (`catalog.rs:69`):

```
Cart => Reserved      Reserved => Paid       Paid => Fulfilled     Fulfilled => Shipped
Reserved => Cancelled Paid => Cancelled      Reserved => Backordered   Backordered => Shipped
Shipped => ReturnRequested   ReturnRequested => ReturnAuthorized   ReturnRequested => ReturnRejected
ReturnAuthorized => ReturnReceived   ReturnReceived => Refunded   ReturnReceived => ReturnRejected
```
Illegal jumps (for example `Shipped => Refunded`, `Backordered => Cancelled`) are rejected on the server.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /oms/products | Product table (K1, K2, K8) | SignedIn |
| /oms/products/new, /oms/products/:id | Product form (K3, K4, K7) | staff, admin |
| /oms/orders | Order table with status filter (K1, K2, K6) | SignedIn |
| /oms/orders/:id | Order detail: lines, status badge, actions (K6, K10) | SignedIn |
| /oms/checkout | Basket and checkout (K9, K4) | SignedIn |
| /oms/returns | Returns queue | staff, admin; after A31 |

States per screen: loading skeleton, empty ("No products"), error banner, forbidden. A stale write
(412) shows "This product changed since you opened it. Reload."

## 6. Flows and validation
Checkout: add lines, review totals, submit. On 200 show status. A `Backordered` status shows each
backordered line and quantity. Staff can later fulfil backorders (A31). Edit a product: read it,
keep the `ETag`, send `If-Match` on save, handle 412 by offering reload.

| Rule | Client (advisory) | Server (authoritative) |
|------|-------------------|------------------------|
| SKU and name lengths | field limits | CRUD validation, 400 |
| Quantity at least 1 | stepper minimum | saga |
| Stock availability | none (never local) | reservation, backorder |
| Price | decimal field, two places | checkout line price |
| Customer cannot edit orders | hide edit | 403 |

Double submit: disable Checkout while in flight. There is no idempotency key; a retry after a
network error can create a second order. Warn and offer "check orders first" (A4 applies here too).

## 7. Cross-domain links
- Outbound: checkout posts the sale to the ledger on the server (revenue and receivable or cash;
  confirm accounts in `saga.rs`). Link to `/gl/accounts/{id}` is not offered; the order shows
  `transaction_id` only.
- Links to `/inv/items/{sku}` and `/tms/trips/{id}` through K10 when those routes are mounted.
- Inbound: `crm` quotes convert to orders; `subs` creates orders.

## 8. Module layout
`tpt-app-erp-oms`: `lib.rs`, `api.rs`, `products.rs`, `orders.rs`, `checkout.rs`, `returns.rs`. Message
type `OmsMsg`. Nav: Products (SignedIn), Orders (SignedIn), Checkout (SignedIn), Returns (staff).

## 9. Template notes
Must stay: the staff and customer gates, the 412 handling, money as `Money` objects, disabled submit
in flight. May change: product fields (add attributes), order status labels, the basket layout,
promotion messaging.

## 10. Tests and acceptance
Screens: product list, order list, checkout states, forbidden for a customer on product edit.
Contract test: each route, plus a 412 case and a checkout with short stock. Accessibility on each
screen. Acceptance: staff edits a product; customer places an order; backorder shows.

## 11. Risks, legal notes and open questions
- F7 and F8 make the checkout error and permission model unreliable until A10.
- Sales tax is not computed in the app. It must come from the server (`tax.rs`).
- Open: customer identity. The order row has `customer` as an id; how does a token map to a
  customer id? Decided 2026-12-16: the identity provider sets a customer claim, which the server checks against the order's customer (see the TODO).
