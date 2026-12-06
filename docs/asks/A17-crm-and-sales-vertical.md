# A17: CRM and sales vertical (crm)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master in tpt-erp-rust (6b4faa2; win records a handoff, the order or invoice is not created yet); not filed
Source: the server section of [crm.md](../domains/crm.md). The routes below are copied from there.

## Problem
New server vertical for contacts, opportunities and quotes.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /crm/accounts, /crm/contacts, /crm/leads | see roles | CRUD (F1 to F5) | 412 |
| CRUD | /crm/deals | rep own | CRUD with stage and amount | 412 |
| POST | /crm/deals/{id}/stage | rep, manager | 200 | 409, 422 |
| POST | /crm/leads/{id}/convert | rep | 201 account, contact, deal | 409 |
| POST | /crm/deals/{id}/win | rep, manager | 200 and an order or invoice id | 409 |
| CRUD | /crm/activities | rep own | calls, notes, tasks | |
| GET | /crm/pipeline | manager | `{stages:[{name, count, amount}]}` | |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
