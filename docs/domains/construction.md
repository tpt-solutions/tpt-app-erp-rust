# Construction (con)

Crate: tpt-app-erp-con      Wave: 5      Server: new vertical
Asks: A22                   Status: server built (tpt-erp-rust construction crate, 2921474); app screens built and tested 2026-12-16 (accepted with one change, see section 5)

Rate cards (ask A34, `docs/domains/rates.md`): retention percentage, markup. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Job costing for builders and trades: jobs, cost codes, budgets, subcontractors, change orders, and
progress billing. The money rules (retention, progress claims) are the hard part.

- Project manager: owns the budget, approves changes and claims.
- Site foreman: records daily costs and quantities.
- Contracts administrator: manages subcontracts and change orders.
- Accounts: bills progress claims.

## 2. Roles and permissions (PROPOSED)
| Role | View | Record cost | Approve change order | Raise claim | Edit budget |
|------|------|-------------|----------------------|-------------|-------------|
| viewer | yes | no | no | no | no |
| foreman | assigned jobs | yes | no | no | no |
| project_manager | own jobs | yes | yes | yes | yes |
| accounts | yes | no | no | yes | no |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A22)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /con/jobs, /con/cost-codes | project_manager write | CRUD (F1 to F5) | 412 |
| CRUD | /con/budgets | project_manager | budget lines per cost code (`Money`) | |
| CRUD | /con/subcontracts | contracts admin | CRUD | |
| CRUD | /con/change-orders | project_manager | CRUD | |
| POST | /con/change-orders/{id}/approve | project_manager | 200 budget updated | 403, 409 |
| POST | /con/costs | foreman | 201 cost entry | 422 |
| POST | /con/claims | project_manager, accounts | 201 progress claim | 409, 422 |
| GET | /con/jobs/{id}/costing | viewer and up | `{budget, committed, actual, forecast, variance}` | |

## 4. Entities, money and state machines
- Job: client, contract value (`Money`), retention percentage (decimal string), status.
- Cost code: code, description, category (labour, material, subcontract, equipment).
- Change order: `Draft => Submitted`, `Submitted => Approved`, `Submitted => Rejected`, `Approved => Applied`.
- Claim: `Draft => Issued`, `Issued => Certified`, `Certified => Paid`; retention held and released as separate server-computed amounts.
- Percentages are decimal strings; money is `Money`. Nothing is a float.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /con/jobs | Job table | SignedIn |
| /con/jobs/:id/costing | Costing: budget against actual, read only (`costing.rs`). Changed 2026-12-16 from `/con/jobs/:id`, which is the job record | viewer, foreman, project_manager, accounts, admin |
| /con/costs/new | Daily cost entry, one column for a handheld (`costs.rs`); replaces the generic create form. Shows the server's `over_budget` | foreman, project_manager, admin |
| /con/change-orders | Change orders (K6): submit, approve, reject, apply, offered by status | project_manager, admin |
| /con/claims | Progress claims (K9): issue, certify, pay, offered by status | project_manager, accounts, admin (pay: accounts, admin) |

The server's state names are as its enums spell them: `Draft`, `Submitted`, `Approved`, `Rejected`, `Applied` for change
orders, and `Draft`, `Issued`, `Certified`, `Paid` for claims (no serde rename on either enum, so not the lower-case
names). The approver-differs-from-raiser rule (section 6) is not hidden on the client yet; the server's 403 is shown.

## 6. Flows and validation
Set budget, record costs, raise change orders, bill by progress. The server holds retention and shows
the released amount. Over-budget costs warn but still record.

| Rule | Client | Server |
|------|--------|--------|
| Claim not above contract plus approved changes | warn | 422 |
| Cost code must exist | picker | 422 |
| Approver differs from raiser | hide | 403 |

## 7. Cross-domain links
- Posting (server): costs Dr Job cost, Cr Payables or Cash; claim Dr Receivable, Cr Revenue, with retention receivable tracked.
- Links: `ap` subcontractor bills, `proc` materials, `ar` claim invoices, `psa` if shared time.

## 8. Module layout
`tpt-app-erp-con`: `lib.rs`, `api.rs`, `jobs.rs`, `costing.rs`, `change_orders.rs`, `claims.rs`. Message type `ConMsg`.

## 9. Template notes
Must stay: server-computed retention and totals, approval separation. May change: cost code structure, job fields, claim format, regional terminology.

## 10. Tests and acceptance
Screens: over-budget warning, forbidden approve. Contract: change order then claim. Acceptance: a claim's retention and certified amounts match the server's figures.

## 11. Risks, legal notes and open questions
- Retention, security-of-payment and lien rules differ by jurisdiction (and carry deadlines). The app records data and shows dates the server supplies; it gives no legal advice and files nothing.
- Prevailing-wage and certified-payroll reporting are out of scope (payroll).
- Open: work-in-progress revenue recognition method (percent complete) needs the accountant's policy.
