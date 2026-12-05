# A33: GL reporting and period-close routes (extends A2, A3, A6)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (reports 3ac79bd; period transition 1fc83f5); not filed
Source: the server section of [gl.md](../domains/gl.md). The routes below are copied from there.

## Problem
GL reporting and period close are in the engine but have no HTTP routes.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| GET | /gl/accounts | accountant, viewer, admin | 200 `{"accounts":[{id,code,name,type}]}` | 401, 403 | VERIFIED `http.rs:56`, `:124` |
| GET | /gl/accounts/{id}/balance | accountant, viewer, admin | 200 `{id,code,debits,credits,balance,version}` | 401, 403, 404 | VERIFIED `http.rs:57`, `:146` |
| POST | /gl/journal | accountant, admin | 201 `{"transaction_id"}` | 400, 401, 403, 409, 422 | VERIFIED `http.rs:58`, `:192` |
| GET | /gl/periods | read roles | 200 `{"periods":[{id,name,status}]}` | 401, 403 | PROPOSED A6, A33 |
| POST | /gl/periods/{id}/transition | per table above | 200 period | 403, 404, 409, 422 | PROPOSED A33 |
| GET | /gl/reports/trial-balance | read roles | 200 `{period, rows:[{account, debits, credits}]}` | 401, 403 | PROPOSED A3, A33; engine exists `reporting.rs:89` |
| GET | /gl/reports/income-statement | read roles | 200 | 401, 403 | PROPOSED A33; engine `reporting.rs:120` |
| GET | /gl/reports/balance-sheet | read roles | 200 | 401, 403 | PROPOSED A33; engine `reporting.rs:161` |
| GET | /gl/journal | read roles | 200 page of transactions | 401, 403 | PROPOSED A2 |

Journal body (VERIFIED `http.rs`, `PostRequest`): `{"period":"2026-12","memo":"","entries":[{"account":"<uuid>","side":"debit|credit","amount":"100.00"}]}`.
Validation on the server: period non-empty; at least two legs; each leg positive and at minor-unit
scale; debits equal credits. A closed or locked period returns 409 `period <p> is closed or locked`
(`http.rs:83`). Error bodies are JSON `{"error"}`. `version` in the balance is opaque.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
