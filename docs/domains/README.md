# Base domains

Design for the 25 base domains this app ships. Each is a module crate (`tpt-app-erp-<id>`) over a
server vertical in `tpt-erp-rust`. Customers use a module as a template, or write their own.

Status: design draft. Written against `tpt-erp-rust` source on 2026-12-05. Items marked VERIFIED
cite a file and line in `tpt-erp-rust`. Items marked PROPOSED do not exist yet. Items marked TO
CONFIRM are unchecked. Where code and a doc disagree, the code wins (spec 0.3).

Start with [shared-kit.md](shared-kit.md) for the UI pieces the domains share, and
[_template.md](_template.md) for the section list every domain doc follows. Fees, rates, discounts
and tax are edited as data by the customer, not coded per domain: see [rates.md](rates.md).
Draft issue text for the framework asks is in [../asks/](../asks/).

## 1. The 25 domains

| # | Id | Domain | Server today | Wave | Doc |
|---|----|--------|--------------|------|-----|
| 1 | gl | General ledger | ready | 0 | [gl.md](gl.md) |
| 2 | oms | E-commerce orders and catalog | ready | 1 | [oms.md](oms.md) |
| 3 | pos | Retail point of sale | ready | 1 | [pos.md](pos.md) |
| 4 | tms | Fleet and dispatch | ready (score only) | 1 | [tms.md](tms.md) |
| 5 | inv | Inventory | new vertical (A11) | 2 | [inv.md](inv.md) |
| 6 | ar | Receivables and billing | new vertical (A12) | 2 | [ar.md](ar.md) |
| 7 | ap | Payables | new vertical (A13) | 2 | [ap.md](ap.md) |
| 8 | proc | Procurement | new vertical (A14) | 2 | [proc.md](proc.md) |
| 9 | wms | Warehouse and 3PL | engine only (A7) | 3 | [wms.md](wms.md) |
| 10 | mes | Manufacturing | engine only (A7) | 3 | [mes.md](mes.md) |
| 11 | qms | Quality and compliance | new vertical (A15) | 3 | [qms.md](qms.md) |
| 12 | cmms | Maintenance | new vertical (A16) | 3 | [cmms.md](cmms.md) |
| 13 | crm | CRM and sales | new vertical (A17) | 4 | [crm.md](crm.md) |
| 14 | subs | Subscriptions and recurring billing | new vertical (A18) | 4 | [subs.md](subs.md) |
| 15 | fa | Fixed assets | new vertical (A19) | 4 | [fa.md](fa.md) |
| 16 | psa | Projects and time | new vertical (A20) | 4 | [psa.md](psa.md) |
| 17 | fsm | Field service | new vertical (A21) | 5 | [fsm.md](fsm.md) |
| 18 | con | Construction | new vertical (A22) | 5 | [construction.md](construction.md) |
| 19 | re | Property and real estate | new vertical (A23) | 5 | [re.md](re.md) |
| 20 | rent | Rentals and bookings | new vertical (A24) | 5 | [rent.md](rent.md) |
| 21 | brew | Craft beverage production | new vertical (A25) | 6 | [brew.md](brew.md) |
| 22 | scrap | Scrap and recycling yards | new vertical (A26) | 6 | [scrap.md](scrap.md) |
| 23 | aqua | Aquaculture and hatcheries | new vertical (A27) | 6 | [aqua.md](aqua.md) |
| 24 | marina | Marinas and boatyards | new vertical (A28) | 6 | [marina.md](marina.md) |
| 25 | nurs | Nurseries and horticulture | new vertical (A29) | 6 | [nurs.md](nurs.md) |

Asks to `tpt-erp-rust` for the four existing verticals, which need more routes before their
modules can go beyond a sketch: A10 (consistent errors and role checks), A30 (TMS fleet routes),
A31 (OMS returns and backorders), A32 (POS returns, drawer and loyalty), A33 (GL reporting and
period close), A34 (customer-editable rate cards, [rates.md](rates.md)). A1 to A9 are in spec section 10.

### Waves

Waves follow dependency. A later wave may post to an earlier one, never the reverse.

- Wave 0: gl. The ledger every other domain posts to.
- Wave 1: oms, pos, tms. Server routes exist; screens need the shared kit.
- Wave 2: inv, ar, ap, proc. New server verticals; they set the document-lines pattern.
- Wave 3: wms, mes, qms, cmms. Need A7 for wms and mes; lot trace and time series appear here.
- Wave 4: crm, subs, fa, psa. Build on ar, inv and gl.
- Wave 5: fsm, con, re, rent. Reuse the booking grid and work-order patterns.
- Wave 6: the niche set: brew, scrap, aqua, marina, nurs. See section 4.

Do not build a module before its server routes exist. A module whose server vertical is only
PROPOSED stays at its design doc.

### Dependency graph

An arrow means "posts to or links to". Cross-links use route paths only (section 3, rule 6).

```
ar, ap, pos, oms, fa, subs, psa, con, re, rent, brew, scrap, marina  ->  gl
proc -> ap, inv        oms -> inv, tms        wms -> inv        mes -> inv, qms
cmms -> fa, inv        fsm -> cmms, ar        crm -> oms, ar    subs -> ar
aqua -> inv, qms       nurs -> inv            brew -> inv, qms  scrap -> inv, tms
```

## 2. Verified server facts that shape every domain

These were checked in `tpt-erp-rust` on 2026-12-05.

| # | Fact | Source |
|---|------|--------|
| F1 | `TptApi` gives every entity: `GET` list, `GET /{id}`, `POST`, `PUT /{id}`, `DELETE /{id}`, `GET /openapi.json`, `GET /docs`, `GET /export.csv`, `POST /import.csv`. | `crates/tpt-erp-macros/src/tpt_api.rs:232-237`, `:96-99` |
| F2 | List responses are `{"items":[],"page":1,"per_page":20,"total":0}`. Defaults are page 1 and 20 per page. The cap is 1000. | `crates/tpt-erp-entity/src/repository.rs:33`, `:60` |
| F3 | `GET /{id}` returns an `ETag` (the row version, quoted). `PUT /{id}` takes `If-Match`. A stale version returns **412**, not 409. | `crates/tpt-erp-macros/src/tpt_api.rs:17-18`, `:170` |
| F4 | CRUD errors are JSON `{"error": "<message>"}`. Internal errors send the fixed text `internal error`. | `crates/tpt-erp-macros/src/tpt_api.rs:161-177` |
| F5 | `Money<C>` is `{"amount":"24.50","currency":"USD"}` on the wire. The amount is a decimal string. | `crates/tpt-erp-primitives/src/money.rs:258-265` |
| F6 | GL legs use bare decimal strings (`"amount":"100.00"`), not the `Money` object. | `examples/gl/src/http.rs` (`EntryRequest`) |
| F7 | `POST /oms/checkout` and `POST /pos/sale` return **plain-text** error bodies with status **500** for every failure. `POST /tms/dispatch/score` returns a plain-text **503** when no plugin is loaded. None use the JSON `{"error"}` shape. | `examples/oms/src/checkout.rs:230`, `examples/pos/src/lib.rs:509`, `examples/tms/src/lib.rs:131` |
| F8 | Those three handlers check no role. Any authenticated principal can call them. GL checks roles in every handler. | same files; `examples/gl/src/http.rs:124`, `:146` |
| F9 | POS `unit_price`, `tax` and tender `amount` are `i64` in **major units**. A POS sale cannot carry cents. | `examples/pos/src/lib.rs:52-65` |
| F10 | `erp-server` mounts only GL, OMS, POS and TMS. WMS and MES have no HTTP routes. | `examples/erp-server/src/lib.rs:66` |
| F11 | The doc comment at the top of `erp-server` says GL accounts are open to "any authenticated principal". The handlers require `accountant`, `viewer` or `admin`. The code is right; the comment is stale. | `examples/gl/src/http.rs:124`, `:146` |
| F12 | Role names in use: GL `accountant`, `viewer`, `admin`; OMS `staff`, `admin` (anyone else is a customer). | `examples/gl/src/http.rs:33`, `examples/oms/src/catalog.rs:141` |

Findings F7, F8 and F9 are filed as ask A10 and A32. The spec's statement that every error body is
JSON (3.3) is true for GL and CRUD routes only.

## 3. Rules every domain follows

1. **Client only.** A module never holds a business rule the server does not also enforce
   (spec 0.1, 0.2). Checks in the app are advisory.
2. **Server shape.** A new vertical mounts at `/<id>`. Master data uses the `TptApi` CRUD contract
   (F1 to F5). Workflows are `POST /<id>/<collection>/{id}/<action>` routes that return the updated
   row. Errors are JSON `{"error"}` with the status codes GL uses: 400, 401, 403, 404, 409 (rule
   conflict), 412 (stale version), 422 (invalid).
3. **Money.** `Decimal` in memory, decimal strings on the wire, never `f64` (spec 4.4). Currency is
   USD in v1. A domain doc states which fields are `Money` objects and which are bare strings.
4. **Roles.** Roles come from the token. A new vertical reuses `admin` and `viewer`, and adds
   function roles (for example `buyer`, `dispatcher`). Role names in a PROPOSED contract are
   proposals until the server defines them.
5. **No cross-module crate dependency.** A module depends on `tpt-app-erp-core` and, if it wants
   the optional widgets, `tpt-app-erp-widgets`. It never depends on another domain crate.
6. **Cross-domain links go by path.** To open an order from a shipment, the module builds
   `/oms/orders/{id}` with the route-link helper (shared kit K10). If that route is not mounted in
   this build, the link is not shown.
7. **No Apache-only dependency.** A design that needs a PDF, barcode, map or chart crate says so,
   and the crate passes `cargo deny check` before adoption (spec 15.3).
8. **State on the server.** Balances, stock and statuses are read from the server after a change.
   They are never computed locally (spec 5.4).

## 4. The niche set (wave 6)

`brew`, `scrap`, `aqua`, `marina` and `nurs` are small, poorly served markets chosen because they
fit the framework: lot and batch tracing, state machines, sensor and scale ingestion over MQTT,
and Wasm plugins for local rules. They are public and open like the rest. The intended income is
hosting, support, onboarding and customer-specific Wasm plugins, not licence fees.

These choices come from judgement about framework fit, not from market research. Before building
any of them, test the assumptions in its section 11 with two or three real operators. Alternates
on file: grain and ag co-ops, auto salvage and dismantlers, commercial laundry and uniform routes,
aggregates and ready-mix, funeral homes.

## 5. What is not covered: HR and payroll

HR and payroll are out of scope. The risk of getting pay, tax withholding or leave rules wrong is
high and the rules differ by jurisdiction. Use a third-party payroll provider.

The integration point is the ledger. A payroll provider's run can post to the general ledger as a
balanced journal entry through `POST /gl/journal` (see [gl.md](gl.md)), and a bank feed can match
against ar and ap. No domain here stores employee pay data. The `psa` and `fsm` domains record
time and technician assignments only, as work records, not as pay.

## 6. How a customer forks a domain

1. Copy the module crate (`tpt-app-erp-<id>`) into your own repo and rename it.
2. Keep the pieces marked "must stay" in the doc's section 9 (guards, error mapping, money rules).
3. Change screens, field labels, and extra fields in the section 9 "may change" list.
4. List your module in your build's `modules()` function (spec 5.6).
5. If your server vertical differs, change only the module's `api` file. Screens never see raw
   status codes (spec 5.3).
6. Run the module's contract test against your server before shipping.
