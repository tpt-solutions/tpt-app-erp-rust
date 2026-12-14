# Field service (fsm)

Crate: tpt-app-erp-fsm      Wave: 5      Server: new vertical
Asks: A21                   Status: server built (tpt-erp-rust fsm crate, 0694ee5); app crate not started

## 1. Purpose and personas
Send technicians to customer sites: jobs, scheduling, parts used, sign-off, and invoicing. Like `cmms`,
but the equipment belongs to the customer.

- Dispatcher: books and assigns jobs.
- Technician: works jobs on a phone, records time, parts and photos' references.
- Office admin: invoices completed jobs.

## 2. Roles and permissions (PROPOSED)
| Role | View | Book job | Assign | Work job | Invoice |
|------|------|----------|--------|----------|---------|
| viewer | yes | no | no | no | no |
| dispatcher | yes | yes | yes | no | no |
| technician | assigned | no | no | yes | no |
| office | yes | yes | no | no | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A21)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /fsm/customers, /fsm/sites, /fsm/equipment | dispatcher write | CRUD (F1 to F5) | |
| CRUD | /fsm/jobs | dispatcher | CRUD | 412 |
| POST | /fsm/jobs/{id}/assign | dispatcher | 200 | 409 (technician busy) |
| POST | /fsm/jobs/{id}/transition | see states | 200 | 403, 409 |
| POST | /fsm/jobs/{id}/time, /parts | technician | 201 | 409, 422 |
| POST | /fsm/jobs/{id}/signoff | technician | 200 signature reference | 409 |
| POST | /fsm/jobs/{id}/invoice | office | 201 invoice id in `ar` | 409 |
| GET | /fsm/schedule?day= | dispatcher | 200 jobs by technician | |

## 4. Entities, money and state machines
- Job: customer, site, equipment, description, window, assignee, status, labour and parts charges (`Money`).
- Job: `Booked => Assigned`, `Assigned => EnRoute`, `EnRoute => OnSite`, `OnSite => Completed`, `OnSite => Incomplete`,
  `Incomplete => Booked`, `Completed => Invoiced`, `Booked => Cancelled`.
- Sign-off stores a reference to a signature or photo held by the server; the app never keeps media itself.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /fsm/schedule | Day board by technician (K13) | dispatcher, admin |
| /fsm/jobs | Job table (K1, K2, K6) | SignedIn |
| /fsm/jobs/:id/log | Job log: time on site, parts used, and the customer sign-off reference | technician, dispatcher, admin |
| /fsm/my-jobs | Technician handheld list: each job as a card with its next steps (travel, arrived, complete, incomplete) | technician |
| /fsm/jobs/:id | Job detail, time, parts, sign-off | SignedIn |
| /fsm/jobs/:id/log | Job log: time on site and parts used, each posted on its own (`log.rs`); sign-off not built | technician, dispatcher, admin |
| /fsm/invoicing | Completed, not invoiced | office, admin |

## 6. Flows and validation
Book, assign, travel, work, complete, invoice. A technician screen must work on a patchy connection:
it queues nothing locally (spec non-goal), shows "not saved" clearly, and keeps typed input until success.

| Rule | Client | Server |
|------|--------|--------|
| Technician double-booked | warn | 409 |
| Complete needs sign-off (configurable) | require | 409 |
| Parts available | display | 409 |

## 7. Cross-domain links
- Outbound: invoice in `ar`; parts from `inv`; routing hint to `tms`. Customers and sites from `crm` or `ar`.
- Equipment history can link to `cmms` where the same asset is maintained in-house.
- Posting (server): parts issue Dr Cost of sales, Cr Inventory; invoice via `ar`.

## 8. Module layout
`tpt-app-erp-fsm`: `lib.rs`, `api.rs`, `schedule.rs`, `jobs.rs`, `my_jobs.rs`, `invoicing.rs`. Message type `FsmMsg`. Uses K13.

## 9. Template notes
Must stay: server-checked conflicts, no offline queue, sign-off by reference. May change: job types, checklists, time windows, equipment fields, board layout.

## 10. Tests and acceptance
Screens: double-booking error, technician sees assigned jobs only. Contract: assign, complete, invoice. Acceptance: a job goes from booked to an `ar` invoice.

## 11. Risks, legal notes and open questions
- Technician location and photos are personal data. Collect only what a job needs.
- Gas, electrical and similar trades need licences and certificates on site. The app stores references only.
- Open: offline use is a real field need. It is a non-goal in v1 (spec 1.2); revisit after wave 5.
