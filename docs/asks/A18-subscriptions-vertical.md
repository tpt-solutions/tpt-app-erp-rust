# A18: Subscriptions vertical (subs)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (8c557c8; trial cancel and past-due route added; invoice requests not ar invoices); not filed
Source: the server section of [subs.md](../domains/subs.md). The routes below are copied from there.

## Problem
New server vertical for plans, subscriptions and renewals.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /subs/plans | billing_admin write | CRUD (F1 to F5); price `Money`, interval | |
| CRUD | /subs/subscriptions | support | CRUD | 412 |
| POST | /subs/subscriptions/{id}/pause, /resume, /cancel, /change-plan | support | 200 | 409, 422 |
| POST | /subs/usage | support, system | 201 usage record | 422 |
| POST | /subs/billing-runs | billing_admin | 202 run id | 409 (run in progress) |
| GET | /subs/billing-runs/{id} | billing_admin | 200 `{invoices_created, failures}` | |
| GET | /subs/metrics | viewer and up | `{mrr, churn, active}` | |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
