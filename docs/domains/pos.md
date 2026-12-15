# Retail point of sale (pos)

Crate: tpt-app-erp-pos      Wave: 1      Server: ready (one route: sale)
Asks: A10, A32              Status: design draft

Rate cards (ask A34, `docs/domains/rates.md`): shipping, promotions, loyalty accrual, tax code mapping. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Ring sales at a register: lines, split tender, tax, discounts and loyalty. The server engine also
supports returns, exchanges, drawer reconciliation and an offline sync log, but only `/sale` is
exposed over HTTP today.

- Cashier: rings sales quickly, takes cash and card, never makes a tender mistake.
- Shift lead: reconciles the drawer, authorises returns.
- Store manager: reviews sales and exceptions.

## 2. Roles and permissions
No role is checked by the server on `/pos/sale` today (F8). PROPOSED roles for A10 and A32:

| Role | Ring sale | Return or exchange | Reconcile drawer | View sales |
|------|-----------|--------------------|------------------|-----------|
| cashier | yes | no | no | own shift |
| shift_lead | yes | yes | yes | yes |
| admin | yes | yes | yes | yes |

## 3. Server contract
| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| POST, PUT | /pos/sale | any authenticated (F8) | 200 `SaleOutcome` | 500 plain text (F7) | VERIFIED `http.rs:57` (route), `:397` (handler `sale`) |
| POST | /pos/returns | shift_lead, admin | 201 refund split | 404, 409, 422 | VERIFIED A32 (tpt-erp-rust edd7a97, `http.rs:58`) |
| POST | /pos/exchanges | shift_lead, admin | 201 refund and new sale | 404, 409, 422 | VERIFIED A32 (edd7a97), `http.rs:59` |
| GET | /pos/sales/{txn_id} | cashier own, lead | 200 record | 401, 403, 404 | VERIFIED A32 (edd7a97), `http.rs:61`; another cashier's sale is 404 |
| POST | /pos/drawer/reconcile | shift_lead, admin | 200 variance | 409, 422 | VERIFIED A32 (edd7a97), `http.rs:62` |
| GET | /pos/loyalty/{customer} | cashier, lead | 200 points | 404 | VERIFIED A32 (edd7a97), `http.rs:63`; a customer with no activity has zero points |

Sale request (VERIFIED `lib.rs:61` (`SaleLine`), `:71` (`SaleTender`)): `{"lines":[{"item":"<id>","name":"","qty":1,"unit_price":{"amount":"5.00","currency":"USD"},"tax":{"amount":"0.00","currency":"USD"}}],
"tenders":[{"kind":"Cash","amount":{"amount":"5.00","currency":"USD"}}]}`. `unit_price`, `tax` and tender
`amount` are exact `Money` (A32); the server still accepts bare whole units for one release. Tender kinds (`tender.rs:20`): Cash, Card, GiftCard, StoreCredit.
Response (`lib.rs:69`): `{txn_id, subtotal, tax, discount, total, status, applied_tenders[], pricing_applied}`
with money as `Money` objects. Status values are the transaction states below.

## 4. Entities, money and state machines
- Sale line: item id, name, qty (u32), `unit_price` (i64 major units), `tax` (i64 major units).
- Tender: kind, amount (i64 major units). A split is apportioned so applied shares sum exactly to the
  total at the minor unit (`tender.rs`, `split_total`).
- Transaction status (`txn.rs:79`): Cart, Tendering, Authorized, Captured, Voided, Refunded, Returned.
  The engine drives `Cart => Tendering => Authorized => Captured => Returned`. The full transition
  list, confirmed from `txn.rs` on 2026-12-16 (A32 is built): Cart to Tendering; Tendering to Authorized
  or Voided; Authorized to Captured or Voided; Captured to Refunded, Voided or Returned.
- Money: the register sends `Money` objects and accepts cents (A32, done in the app on 2026-12-11).

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /pos/sale | Register: lines grid (K9), tender panel, totals | SignedIn |
| /pos/sales/:id | Sale receipt view | SignedIn; after A32 |
| /pos/returns | Return and exchange | shift_lead, admin; after A32 |
| /pos/drawer | Drawer reconcile | shift_lead, admin; after A32 |

The register layout is touch first: large buttons, a numeric keypad, and every action reachable by
keyboard (spec 8.3). States: a sale in flight shows a spinner and locks the lines; an error banner keeps
the basket so the cashier can retry.

## 6. Flows and validation
Sale: add lines, choose tenders, check "tenders cover the total", submit, show the receipt summary.

| Rule | Client (advisory) | Server (authoritative) |
|------|-------------------|------------------------|
| Tenders cover total | sum of offered amounts | split, `Underfunded` error (500 today) |
| Quantity at least 1 | stepper | engine |
| Totals and tax | display only, from server response | engine |
| Cash change | computed for display | not stored |

Double submit: the register disables Total while in flight and keeps a local `pending` flag. No
idempotency key exists. A timeout after submit must not auto-retry; show "Sale may have posted. Check
today's sales before ringing it again." That needs `GET /pos/sales` (A32).

Offline: the engine has an offline log (`sync.rs`), but the app is online only in v1 (spec 1.2).

## 7. Cross-domain links
- Posting (server side): sale posts revenue, tax payable, and cash or card clearing to the ledger.
  Account names: decided 2026-12-16 as per-tenant configuration, not fixed in the engine (see the TODO).
- Links to `/inv/items/{id}` for stock; inbound from `crm` (customer). Return of a sale links to
  `/oms/orders` only when both modules are mounted.

## 8. Module layout
`tpt-app-erp-pos`: `lib.rs`, `api.rs`, `register.rs`, `tender.rs`, `returns.rs`, `drawer.rs`. Message
type `PosMsg`. Nav: Register (SignedIn), Returns (shift_lead), Drawer (shift_lead).

## 9. Template notes
Must stay: no local totals as truth, disabled submit in flight, the retry warning, the role gates.
May change: register layout, tender kinds shown, receipt text, loyalty display, barcode input source.

## 10. Tests and acceptance
Unit: split-tender display, cash-change maths with `Decimal`. Screens: register states, underfunded
tender, forbidden return for a cashier. Contract: the sale route with each tender kind; a plain-text
500 is mapped to `ApiError::Internal` until A10. Acceptance: ring a split-tender sale and see the
server totals.

## 11. Risks, legal notes and open questions
- F9: no cents. This blocks real retail use until fixed.
- Card payments: the app must not handle card numbers. Tender kind `Card` is a record of an external
  terminal approval; PCI scope stays with the terminal and gateway. Decided 2026-12-16: the server records the
  terminal approval code, last four digits, gateway reference and amount, never the card number or security code.
- A barcode scanner library must pass the licence check (spec 15.3). A browser keyboard-wedge scanner
  needs no library.
- Open: tax rules and rounding by jurisdiction are a tax rate card (`docs/domains/rates.md`).
