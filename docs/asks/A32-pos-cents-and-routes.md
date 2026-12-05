# A32: POS sales cannot carry cents, and most POS engine paths have no HTTP route

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Checked against source: 2026-12-05
Labels (suggested): api, pos, correctness, breaking-change

Status: IMPLEMENTED on master in edd7a97 (both parts; part 1 keeps a one-release integer fallback). Not filed.

This issue has two parts. Part 1 is a correctness bug and should land first. Part 2 adds routes.

## Part 1: amounts are whole major units

### Problem
The `/pos/sale` request carries prices, tax and tender amounts as `i64` **major units**. A $4.99
item cannot be sent. A register that can only price whole dollars cannot sell most real goods. The
engine itself works in exact `Money<Usd>`, so the limit is only in the wire type.

### Evidence
| Where | What |
|-------|------|
| `examples/pos/src/lib.rs:51-58` | `SaleLine { unit_price: i64, tax: i64, ... }` with the comment "price and tax in major units, e.g. dollars" |
| `examples/pos/src/lib.rs:60-65` | `SaleTender { amount: i64 }` "amount in major units" |
| `examples/pos/src/lib.rs:240-241`, `:301` | `Money::<Usd>::from_major(l.unit_price)`, `from_major(t.amount)` |
| `crates/tpt-erp-primitives/src/money.rs:258-265` | `Money` already serialises as `{"amount":"24.50","currency":"USD"}` |
| `examples/oms/src/checkout.rs:31-36` | OMS checkout already takes `unit_price: Money<Usd>` |

### Proposal
Use the `Money` wire shape for `unit_price`, `tax` and tender `amount`, matching OMS checkout and
the `TptApi` entities, so one client type serves both:

```json
{"lines":[{"item":"<id>","name":"Mug","qty":2,"unit_price":{"amount":"4.99","currency":"USD"},"tax":{"amount":"0.80","currency":"USD"}}],
 "tenders":[{"kind":"Card","amount":{"amount":"10.78","currency":"USD"}}]}
```

- Reject a currency other than the tenant's with 422.
- Reject a value with more decimal places than the currency's minor unit with 422, as GL does.
- For one release, accept a bare integer for each field and treat it as major units, with a
  `Deprecation` response header. Remove it in the next minor version.

### Acceptance (part 1)
- A sale with `unit_price` `4.99` and a card tender of `10.78` returns totals exact to the cent.
- A three-decimal amount is refused with a JSON 422 naming the rule (needs A10).
- The existing whole-unit tests still pass during the deprecation window.

## Part 2: routes for engine paths that already exist

### Problem
The engine implements returns, exchanges, drawer reconciliation, loyalty and an offline sync log,
but `/pos/sale` is the only route. A browser register can ring sales and nothing else.

### Evidence
`PosApp::router` mounts one route (`examples/pos/src/lib.rs:488-492`, `route` at `:490`). The engine functions without
a route: `return_sale` (`:392`), `exchange` (`:431`), drawer reconciliation (`examples/pos/src/tender.rs`),
loyalty (`examples/pos/src/loyalty.rs`), sync log (`examples/pos/src/sync.rs`).

### Proposal
| Method | Path | Roles (suggested) | Maps to |
|--------|------|-------------------|---------|
| GET | /pos/sales/{txn_id} | cashier (own), shift_lead, admin | stored sale record |
| GET | /pos/sales?date=&terminal= | shift_lead, admin | page of sales, needed to answer "did my sale post?" |
| POST | /pos/returns | shift_lead, admin | `return_sale` |
| POST | /pos/exchanges | shift_lead, admin | `exchange` |
| POST | /pos/drawer/reconcile | shift_lead, admin | drawer reconciliation, returns the variance |
| GET | /pos/loyalty/{customer} | cashier, shift_lead, admin | points balance |

- Errors in the JSON shape from A10.
- Accept a client-supplied `Idempotency-Key` header on `POST /pos/sale`, `/returns` and
  `/exchanges`. A repeat with the same key and body returns the first response. A repeat with the
  same key and a different body returns 409. Without this, a network timeout forces the cashier to
  guess whether the sale posted.

### Acceptance (part 2)
- Each route has a test for success, 403 for the wrong role, and one rule failure.
- A repeated sale with the same `Idempotency-Key` creates one transaction.
- tpt-app-erp-rust's POS module can ring a sale, take a return and reconcile a drawer with no
  client-side workaround.

## Compatibility
Part 1 is breaking for clients that send integers once the deprecation window ends. Part 2 only adds
routes.

## Out of scope
Card terminal integration, offline operation in the browser, tax computation (stays in the server and its plugins).
