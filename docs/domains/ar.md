# Receivables and billing (ar)

Crate: tpt-app-erp-ar      Wave: 2      Server: new vertical
Asks: A12                  Status: server built (tpt-erp-rust db22dcc); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): late fee, interest, early-pay discount. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Invoice customers, record payments, and chase what is owed. `ar` sets the header-and-lines document
pattern (shared kit K9) that `ap`, `proc` and `oms` reuse.

- Biller: creates and issues invoices and credit notes.
- Collector: records payments, sends reminders, reads the ageing report.
- Owner: checks who owes what.

## 2. Roles and permissions (PROPOSED)
| Role | View | Create and issue | Record payment | Void or credit |
|------|------|------------------|----------------|----------------|
| viewer | yes | no | no | no |
| biller | yes | yes | no | no |
| collector | yes | no | yes | no |
| admin | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A12)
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

## 4. Entities, money and state machines
- Customer: id, name, terms (days), credit limit (`Money`), contact, tax id, active.
- Invoice: header plus lines as above. Payment: id, invoice, amount (`Money`), method, date, reference.
- Invoice status: `Draft => Issued`, `Issued => PartiallyPaid`, `Issued => Paid`, `PartiallyPaid => Paid`,
  `Issued => Voided`, `Draft => Cancelled`. Overdue is derived from the due date, not a state.
- Money: line math is `qty x unit_price` rounded to the minor unit by the server. The client previews with `Decimal`.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /ar/invoices | Invoice table with status filter (K1, K2, K6) | SignedIn |
| /ar/invoices/new, /ar/invoices/:id | Invoice editor (K9, K4, K5) | biller, admin |
| /ar/invoices/:id/pay | Record payment (K3, K4) | collector, admin |
| /ar/customers | Customer table and form | SignedIn |
| /ar/ageing | Ageing report | SignedIn |

## 6. Flows and validation
Create a draft, add lines, issue. Issuing locks the document and posts it. Record a payment against an
issued invoice. Credit notes reverse part or all of an invoice.

| Rule | Client | Server |
|------|--------|--------|
| At least one line | editor | 422 |
| Quantities and prices positive | fields | 422 |
| Edit only while Draft | hide edit | 409 |
| Payment not above balance | warn | 409 |
| Invoice numbers sequential, no gaps | none | server assigns on issue |

Double submit: disable Issue and Pay in flight. Issue is idempotent on the server by invoice id
(second call returns 409 already issued), which makes retry safe. Decided 2026-12-16: the server's 409 stands, and the client treats it as already issued (see the TODO).

## 7. Cross-domain links
- Posting (server): issue Dr Accounts receivable, Cr Revenue, Cr Tax payable. Payment Dr Cash or bank, Cr Receivable.
- Inbound: `oms`, `subs`, `psa`, `fsm`, `rent`, `re` create invoices. Outbound links to `/gl` and `/crm/accounts/{id}`.

## 8. Module layout
`tpt-app-erp-ar`: `lib.rs`, `api.rs`, `invoices.rs`, `customers.rs`, `payments.rs`, `ageing.rs`. Message type `ArMsg`.
Nav: Invoices, Customers, Ageing.

## 9. Template notes
Must stay: server-computed totals, Draft-only editing, payment guards. May change: invoice fields,
numbering display, tax code picker, terms options, reminder wording.

## 10. Tests and acceptance
Unit: line preview math with exact decimals. Screens: draft edit, issued read-only, forbidden issue.
Contract: issue then pay, and an overpay 409. Acceptance: create, issue, part-pay, pay in full; ageing updates.

## 11. Risks, legal notes and open questions
- Tax treatment, invoice legal content, e-invoicing and number-sequence rules vary by country. The app
  shows what the server produces and claims no compliance.
- PDF output: produce on the server, link to it. A client PDF crate needs a licence check.
- Late fees are a rate card (`docs/domains/rates.md`); dunning stays policy on the server.
