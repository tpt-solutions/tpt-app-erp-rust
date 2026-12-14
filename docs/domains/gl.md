# General ledger (gl)

Crate: tpt-app-erp-gl      Wave: 0      Server: ready (3 routes)
Asks: A2, A3, A6, A33      Status: design draft; scaffold crate exists

## 1. Purpose and personas
The ledger every other domain posts to. A person reads the chart of accounts and balances, and
posts balanced manual journal entries. Subledger postings (orders, bills, assets) are made by the
server verticals themselves, not by this app.

- Accountant: posts entries daily and checks balances. Needs speed and no mistakes.
- Viewer (owner, auditor): checks figures. Must never be shown a control that would fail.
- Administrator: signs in to verify the platform; also closes periods (later).

## 2. Roles and permissions
| Role | Accounts | Balance | Post journal | Period close (A33) |
|------|----------|---------|--------------|--------------------|
| viewer | yes | yes | no | no |
| accountant | yes | yes | yes | PROPOSED: soft close and reconcile |
| admin | yes | yes | yes | PROPOSED: close, lock, reopen |

Role names VERIFIED: `examples/gl/src/http.rs:41` (`POSTING_ROLES`), `:44` (`READ_ROLES`).

## 3. Server contract
| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| GET | /gl/accounts | accountant, viewer, admin | 200 `{"accounts":[{id,code,name,type}]}` | 401, 403 | VERIFIED `http.rs:187` (route), `:266` (role check) |
| GET | /gl/accounts/{id}/balance | accountant, viewer, admin | 200 `{id,code,debits,credits,balance,version}` | 401, 403, 404 | VERIFIED `http.rs:188` (route), `:288` (role check) |
| POST | /gl/journal | accountant, admin | 201 `{"transaction_id"}` | 400, 401, 403, 409, 422 | VERIFIED `http.rs:189` (route), `:336` (role check) |
| GET | /gl/periods | read roles | 200 `{"periods":[{name,status}]}` (the name is the route id; no `id` is sent) | 401, 403 | VERIFIED `http.rs:190` route, `:489` list (A6, A33) |
| POST | /gl/periods/{id}/transition | accountant, admin | 200 `{name,status}` | 401, 403, 404, 409, 422 | VERIFIED A33 (tpt-erp-rust 1fc83f5, `http.rs:191` route, `:531` role check) |
| GET | /gl/trial-balance | read roles | 200 `{balanced, total_debits, total_credits, rows}` | 401, 403 | VERIFIED A3, A33 (3ac79bd), `http.rs:195`; the app calls this path (the table row used to say `/gl/reports/trial-balance`) |
| GET | /gl/reports/income-statement | read roles | 200 | 401, 403 | VERIFIED A33 (3ac79bd), `http.rs:196` |
| GET | /gl/reports/balance-sheet | read roles | 200 | 401, 403 | VERIFIED A33 (3ac79bd), `http.rs:197` |
| GET | /gl/journal | read roles | 200 page of transactions | 401, 403 | PROPOSED A2 |

Journal body (VERIFIED `http.rs:321`, `PostRequest`): `{"period":"2026-12","memo":"","entries":[{"account":"<uuid>","side":"debit|credit","amount":"100.00"}]}`.
Validation on the server: period non-empty; at least two legs; each leg positive and at minor-unit
scale; debits equal credits. A closed or locked period returns 409 `period <p> is closed or locked`
(`http.rs:83`). Error bodies are JSON `{"error"}`. `version` in the balance is opaque.

## 4. Entities, money and state machines
- Account: `id` (uuid), `code`, `name`, `type`. `type` is one of Asset, Liability, Equity, Revenue,
  Expense (`coa.rs:16`). Normal side: Asset and Expense are debit; the rest are credit.
- Balance: `debits`, `credits`, `balance` as bare decimal strings in the reporting currency (F6).
- Journal leg: account id, side, amount (bare decimal string).
- Period status (`close.rs:36`): Open, SoftClose, Reconciling, Closed, Locked.

```
Open => SoftClose      SoftClose => Reconciling   Reconciling => Closed   Closed => Locked
SoftClose => Open      Reconciling => SoftClose   Closed => Reconciling   Locked => Closed
```
The transition list is taken from `close.rs` and the crate docs; confirm the exact `Open => SoftClose`
line when A33 is specified.

## 5. Screens
| Path | Screen | Access | Wave of work |
|------|--------|--------|--------------|
| /gl | Chart of accounts (K1) | SignedIn | M1 |
| /gl/accounts/:id | Account balance panel | SignedIn | M1 |
| /gl/journal/new | Post journal entry (K9, K4) | accountant, admin | M1 |
| /gl/periods | Periods and close status (K1, K6) | SignedIn; actions gated | after A33 |
| /gl/reports/trial-balance | Trial balance | SignedIn | after A3 |
| /gl/reports/income-statement | Income statement | SignedIn | after A33 |
| /gl/reports/balance-sheet | Balance sheet | SignedIn | after A33 |
| /gl/journal | Posted entries | SignedIn | after A2 |

States: loading is a skeleton table; empty is "No accounts for this tenant"; error is a banner with
manual retry for Network and Internal only; forbidden shows the "Not allowed" screen with the
required roles.

## 6. Flows and validation
Post an entry: open the form, enter period and memo, add legs, watch the live "balanced" or "out by X"
line, submit. On 201 show the transaction id and refresh balances from the server.

| Rule | Client (advisory) | Server (authoritative) |
|------|-------------------|------------------------|
| At least two legs | form starts with two, blocks fewer | 422 |
| Legs positive, at most two decimals | amount field | 422 |
| Debits equal credits | `Decimal` sum, disabled submit | 422 |
| Period non-empty | non-empty text | 400 |
| Period open | none | 409 |

Double submit: the button is disabled while the request is in flight. There is no idempotency key
(A4), so a retry after a network error can double-post. After a Network error on POST, the screen
tells the user to check the journal list before retrying.

## 7. Cross-domain links
- Inbound: every other domain posts here server-side. The app shows the resulting balances.
- Outbound: none. This domain is a sink.
- A payroll provider can post a run as a normal journal entry. See the README, section 5.
- Debits and credits for subledger postings are defined in each domain doc, section 7.

## 8. Module layout
`tpt-app-erp-gl/src/lib.rs` today. Target files: `lib.rs` (the `Module`), `api.rs` (wire types and
calls, moved from core `api/gl.rs` when the module is fed by `Resource`s), `accounts.rs`,
`balance.rs`, `journal.rs`, `periods.rs`, `reports.rs`. Nav: Chart of accounts (SignedIn), Post journal
entry (`Roles(POSTING_ROLES)`). Messages: `GlMsg` boxed into `Msg::Module`.

## 9. Template notes
Must stay: the role gate, error mapping, bare-decimal wire format for legs, the advisory balance
check, disabled submit in flight. May change: account type labels, the period field helper (a
picker once A6 exists), extra memo fields, report layouts, a different chart of accounts.

## 10. Tests and acceptance
Unit: money parse, format, balance check (exist, `money.rs`). Screens (Harness): loading, empty, error
and forbidden for each screen; accessibility check. Contract test: each route above against a real
`erp-server`, asserting status and field names. Acceptance is the M1 criteria in spec 9.

## 11. Risks, legal notes and open questions
- The app shows and posts figures. It does not prepare tax filings or statutory accounts.
- Tax computation (`tax.rs:167`) stays on the server, as a plugin where rates are local.
- No idempotency key (A4) is a double-posting risk on retry. Keep the warning.
- Open: does `GET /gl/periods` also list future periods? Is the reporting currency per tenant?
