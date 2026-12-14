# CRM and sales (crm)

Crate: tpt-app-erp-crm      Wave: 4      Server: new vertical
Asks: A17                   Status: server built (tpt-erp-rust crm crate, 6b4faa2); app crate not started

## 1. Purpose and personas
Track accounts, contacts, leads and deals through a pipeline, and turn won deals into orders or
invoices. It is a sales tool, not a marketing automation suite.

- Sales rep: works leads and deals, logs activity.
- Sales manager: reads the pipeline and forecast.
- Account manager: owns an existing customer.

## 2. Roles and permissions (PROPOSED)
| Role | View | Edit own records | Edit any | Reassign | Convert to order or invoice |
|------|------|------------------|----------|----------|-----------------------------|
| viewer | yes | no | no | no | no |
| rep | own and team | yes | no | no | yes (own) |
| sales_manager | all | yes | yes | yes | yes |
| admin | all | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A17)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /crm/accounts, /crm/contacts, /crm/leads | see roles | CRUD (F1 to F5) | 412 |
| CRUD | /crm/deals | rep own | CRUD with stage and amount | 412 |
| POST | /crm/deals/{id}/stage | rep, manager | 200 | 409, 422 |
| POST | /crm/leads/{id}/convert | rep | 201 account, contact, deal | 409 |
| POST | /crm/deals/{id}/win | rep, manager | 200 and an order or invoice id | 409 |
| CRUD | /crm/activities | rep own | calls, notes, tasks | |
| GET | /crm/pipeline | sales_manager, admin | `{stages:[{name, count, amount}]}` | |

## 4. Entities, money and state machines
- Account, contact (personal data), lead (source, status), deal (account, stage, amount as `Money`, close date, probability), activity.
- Lead: `New => Working`, `Working => Qualified`, `Working => Disqualified`, `Qualified => Converted`.
- Deal stages are configurable names with a fixed order on the server; moves forward and back are allowed except from `Won` and `Lost`.
- Forecast is the sum of `amount x probability`, computed on the server.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /crm/pipeline | Pipeline by stage, as a table | sales_manager, admin |
| /crm/board | Deal board: one column per stage, with a move per deal (K6) | viewer, rep, sales_manager, admin; moves need rep, sales_manager, admin |
| /crm/deals/:id | Deal detail and activity log (the edit form is /crm/deals/:id/edit) | viewer, rep, sales_manager, admin |
| /crm/accounts, /crm/accounts/:id | Accounts; the account detail shows its contacts and links to its orders and invoices (K10). The edit form is /crm/accounts/:id/edit | SignedIn |
| /crm/leads | Lead board: moves between the states the server allows, and convert to account, contact and deal | rep, sales_manager, admin |
| /crm/forecast | Forecast | sales_manager, admin |

## 6. Flows and validation
Lead to account, contact and deal; stage moves; win converts to an order (`oms`) or invoice (`ar`) through
the server, which returns the new id, and the module links to it.

| Rule | Client | Server |
|------|--------|--------|
| Required fields per stage | form hints | 422 |
| Edit only own records | hide controls | 403 |
| Duplicate account name | warn | 409 |

## 7. Cross-domain links
- Outbound: win creates `oms` order or `ar` invoice; account page links to `/ar/customers/{id}` and `/oms/orders`.
- No ledger posting. Inbound: `subs` and `fsm` read accounts.

## 8. Module layout
`tpt-app-erp-crm`: `lib.rs`, `api.rs`, `pipeline.rs`, `accounts.rs`, `leads.rs`, `activities.rs`. Message type `CrmMsg`.

## 9. Template notes
Must stay: ownership gates, server-computed forecast. May change: stages, lead sources, custom fields, board layout, activity types.

## 10. Tests and acceptance
Screens: forbidden edit of another rep's deal, empty pipeline. Contract: lead to won deal with an order id returned.
Acceptance: a lead becomes a won deal that links to a created order.

## 11. Risks, legal notes and open questions
- Contacts are personal data (GDPR, CCPA). The server needs export and delete. The app offers no mass email.
- Do not add email or phone integrations without a privacy review.
- Open: one customer record shared between `crm` and `ar`, or two linked? A17 and A12 must decide.
