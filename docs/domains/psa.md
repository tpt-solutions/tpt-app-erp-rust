# Projects and time (psa)

Crate: tpt-app-erp-psa      Wave: 4      Server: new vertical
Asks: A20                   Status: server built (tpt-erp-rust psa crate, 2526378); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): bill rates by role, markup on expenses. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Run client projects: tasks, budgets, time and expense records, and billing from them. It records
time as work done, not as pay (see the README, section 5).

- Consultant: logs time against tasks.
- Project manager: plans, tracks budget against actuals, approves time.
- Finance: bills approved time and fixed milestones.

## 2. Roles and permissions (PROPOSED)
| Role | Log own time | View project | Approve time | Edit project and budget | Bill |
|------|--------------|--------------|--------------|-------------------------|------|
| consultant | yes | assigned | no | no | no |
| project_manager | yes | own projects | yes | yes | no |
| finance | no | yes | no | no | yes |
| admin | yes | all | yes | yes | yes |

## 3. Server contract (all PROPOSED, A20)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /psa/projects | project_manager write | CRUD (F1 to F5) | 412 |
| CRUD | /psa/tasks | project_manager | CRUD | |
| CRUD | /psa/time-entries | consultant own | CRUD while Draft | |
| POST | /psa/timesheets/{week}/submit | consultant | 200 | 409, 422 |
| POST | /psa/timesheets/{id}/approve, /reject | project_manager | 200 | 403, 409 |
| CRUD | /psa/expenses | consultant own | CRUD | |
| POST | /psa/projects/{id}/bill | finance | 201 invoice id in `ar` | 409 |
| GET | /psa/projects/{id}/budget | viewer and up | `{budget, actual, remaining}` as `Money` | |

## 4. Entities, money and state machines
- Project: client, budget (`Money`), billing type (time and materials, fixed, milestone), rates by role (`Money`).
- Time entry: task, date, hours (decimal string), note, billable. Hours are never floats.
- Timesheet: `Draft => Submitted`, `Submitted => Approved`, `Submitted => Rejected`, `Rejected => Draft`, `Approved => Billed`.
- Billing amounts are server-computed from approved hours and rates.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /psa/timesheet | Weekly grid for the current user (K3, K13) | SignedIn |
| /psa/projects | Project table (K1, K2) | SignedIn |
| /psa/projects/:id | Tasks, budget burn (text bar and cumulative cost chart from `/budget/series`), team (K14) | SignedIn |
| /psa/projects/:id/budget | Project budget: budget, used so far and remaining | viewer, consultant, finance, project_manager, admin |
| /psa/approvals | Timesheet approvals | project_manager, admin |
| /psa/billing | Ready to bill | finance, admin |

## 6. Flows and validation
Log time daily, submit weekly, manager approves, finance bills. The weekly grid saves per cell with a
visible saved state, to avoid lost time on a closed tab.

| Rule | Client | Server |
|------|--------|--------|
| Hours 0 to 24 per day | field | 422 |
| Edit only Draft or Rejected | disable | 409 |
| Approver is not the submitter | hide | 403 |
| Over budget | warn | server flags |

## 7. Cross-domain links
- Outbound: billing creates an `ar` invoice. Expenses link to `ap` or `gl` as the server decides.
- Posting (server): approved time Dr Work in progress or Cr Revenue per policy; billing uses `ar`.
- Inbound: `crm` accounts, `con` jobs share the project concept but stay separate.

## 8. Module layout
`tpt-app-erp-psa`: `lib.rs`, `api.rs`, `timesheet.rs`, `projects.rs`, `approvals.rs`, `billing.rs`. Message type `PsaMsg`.

## 9. Template notes
Must stay: hours as decimals, approval separation, server billing. May change: project fields, rate cards, timesheet period, billable rules.

## 10. Tests and acceptance
Screens: locked approved timesheet, forbidden bill. Contract: submit, approve, bill. Acceptance: approved hours produce an invoice in `ar` for the right amount.

## 11. Risks, legal notes and open questions
- Time records can be evidence in labour disputes; keep audit history and never expose rates to consultants unless allowed.
- No overtime, wage or leave calculations. Those belong to a payroll provider.
- Open: do rates differ by person or by role? A20 must decide.
