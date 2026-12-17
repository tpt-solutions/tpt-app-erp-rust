# Subscriptions and recurring billing (subs)

Crate: tpt-app-erp-subs      Wave: 4      Server: new vertical
Asks: A18                    Status: server built (tpt-erp-rust subs crate); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): plan price tiers, usage tiers, proration rule. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Sell recurring plans: plans, subscriptions, renewal, usage, and the invoices they generate. Invoices
are produced in `ar`; `subs` owns the schedule.

- Billing admin: defines plans, handles changes and cancellations.
- Support agent: pauses, resumes or adjusts a customer's subscription.
- Finance: reads monthly recurring revenue and churn.

## 2. Roles and permissions (PROPOSED)
| Role | View | Manage subscriptions | Define plans | Run billing | Read metrics |
|------|------|----------------------|--------------|-------------|--------------|
| viewer | yes | no | no | no | yes |
| support | yes | yes | no | no | no |
| invoicing_admin | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A18)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /subs/plans | invoicing_admin write | CRUD (F1 to F5); price `Money`, interval | |
| CRUD | /subs/subscriptions | support | CRUD | 412 |
| POST | /subs/subscriptions/{id}/pause, /resume, /cancel, /change-plan | support | 200 | 409, 422 |
| POST | /subs/usage | support, system | 201 usage record | 422 |
| POST | /subs/invoicing-runs | invoicing_admin | 202 run id | 409 (run in progress) |
| GET | /subs/invoicing-runs/{id} | invoicing_admin | 200 `{invoices_created, failures}` | |
| GET | /subs/metrics | viewer and up | `{mrr, churn, active}` | |

## 4. Entities, money and state machines
- Plan: id, name, price (`Money`), interval (month, year), trial days, usage tiers. Subscription: customer, plan, status, next bill date.
- Subscription: `Trial => Active`, `Active => Paused`, `Paused => Active`, `Active => PastDue`, `PastDue => Active`,
  `PastDue => Cancelled`, `Active => Cancelled`.
- Proration is computed on the server. MRR and churn are server-computed `Money` and ratios.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /subs/subscriptions | Table with status filter (K1, K2, K6) | SignedIn |
| /subs/subscriptions/:id | Detail, change plan, history | SignedIn; actions support, admin |
| /subs/plans | Plans | invoicing_admin, admin |
| /subs/status | Subscriptions counted by status, with a choice that shows one status (`status.rs`); the list is filtered on the client | invoicing_admin, admin |
| /subs/billing | Billing runs: start one, load a run by id, and see the invoices it raised and the subscriptions it could not bill | invoicing_admin, admin |
| /subs/metrics | MRR and churn (K14) | SignedIn |

## 6. Flows and validation
A billing run creates invoices in `ar`. The run is long, so the app shows progress and results from the
run record, not a spinner for one request.

| Rule | Client | Server |
|------|--------|--------|
| One run at a time | disable button while running | 409 |
| Plan change proration preview | show server preview | server |
| Cancel at period end or now | choice | server |

Double submit: billing runs are never retried automatically. Returning 409 for a run in progress makes a second click safe.

## 7. Cross-domain links
- Outbound: invoices in `ar` (path `/ar/invoices/{id}`); customers from `crm` or `ar`. Posting is done by `ar`.
- Payment failures from a gateway arrive on the server; the app shows `PastDue`.

## 8. Module layout
`tpt-app-erp-subs`: `lib.rs`, `api.rs`, `plans.rs`, `subscriptions.rs`, `billing.rs`, `metrics.rs`. Message type `SubsMsg`.

## 9. Template notes
Must stay: server proration and run control, no local billing logic. May change: plan fields, interval options,
dunning wording, metrics shown, trial rules.

## 10. Tests and acceptance
Screens: run in progress, cancelled subscription is read-only. Contract: plan change and a billing run. Acceptance:
a run creates invoices visible in `ar` and MRR updates.

## 11. Risks, legal notes and open questions
- Consumer subscription law (auto-renewal notices, cancellation ease, local rules) varies. Keep wording configurable.
- Card storage is never in the app; the gateway holds it. Decided 2026-12-16: the gateway keeps the card and the server stores only its token (see the TODO).
- Open: usage-based billing needs a metering source.
