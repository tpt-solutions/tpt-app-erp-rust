# Design decisions

Written for: the server owner and the operator. Status as of 2026-12-16.

On 2026-12-16 the owner asked for the recommendations to be followed. Each decision below is the recommendation
from the earlier pack, recorded as decided. Each one is also written in its domain doc. Where a decision needs
server or operator work, that work is listed in the TODO. Any decision can be reversed by the owner in its domain doc.

## Decisions

| # | Where | Question | Decision (2026-12-16) | Work left |
|---|-------|----------|-----------------------|-----------|
| 1 | `ar.md` line 70 | Is a repeated Issue safe to retry? | The server's 409 "already issued" stands. The client treats it as done and reloads the invoice. | Done: `issuing_an_invoice_that_is_already_issued_reads_as_issued_not_as_an_error` (2026-12-18) |
| 2 | `oms.md` line 116 | How does a signed-in token map to a customer id on an order? | The identity provider sets a customer claim. The server checks it against the order's customer. No mapping table. | Done: `only_the_customer_or_staff_may_request_a_return` (2026-12-18) |
| 3 | `pos.md` line 83 | Which ledger accounts does a sale post to? | Per-tenant mapping in configuration. No account names fixed in the engine. | Server configuration (TODO, server repo) |
| 4 | `pos.md` line 104 | How is a card tender recorded? | The terminal approval code, last four digits, gateway reference and amount. Never the card number or security code. PCI scope stays with the terminal and gateway. | Server record fields (TODO, server repo) |
| 5 | `subs.md` line 81 | How are cards tokenised? | The gateway keeps the card. The server stores only its token. | Confirm with the gateway integration (TODO) |
| 6 | `tms.md` line 46 | How are GPS coordinates sent? | Decimal strings, six places. Coordinates stay out of all totals. | Server and client parsing (TODO) |
| 7 | `tms.md` line 98 | How is driver location handled? | Shown only to dispatch roles, with a retention limit on the server. No live driver tracking until a data-protection review is done. | Data-protection review (TODO, owner and legal) |
| 8 | `tms.md` (driver sign-in) | How does a driver sign in? | A token with the `driver` role and a driver id claim, so the hours screen shows only that driver's hours. | Identity provider claim (TODO, operator) |
| 9 | `inv.md` line 93 | Do `inv` and `wms` share one stock table on the server? | Two in v1, as the server is now (its changelog says WMS and inventory do not share stock yet). The screens label each vertical's own figures. Sharing is a later server change, not a client one. | Server, when sharing is wanted (TODO) |
| 10 | `crm.md` line 76 | One customer record shared by `crm` and `ar`, or two linked records? | Two linked records, as recommended (2026-12-18). CRM keeps prospects and accounts. The AR customer is its own record, linked to the CRM account by id, and converting a qualified lead creates the AR customer. | Link field on the CRM account, and the conversion, in the server (TODO, server repo) |
| 11 | `oms.md` returns | Can an authorised or received return be rejected? | No (2026-12-18). Only a requested return can be rejected. An authorised or received return moves on through the refund and receive steps, because rejecting it would have to undo stock or a refund. The server refuses it (tests `a_requested_return_can_be_rejected_once_and_only_while_requested` and `an_authorised_return_cannot_be_rejected`). | Done in the server |

Decisions 2 to 10 need work in the server repo or with the operator. Decision 11 is already in the server. The decision is recorded now; the work is in the TODO.

## Designs

The TODO listed 19 vertical designs marked PROPOSED. Following the recommendation (a built and tested route is
accepted as written), these 16 are accepted as written on 2026-12-16: ar, ap, proc, qms, cmms, crm, subs, fa, psa,
fsm, re, rent, brew, scrap, aqua and nurs.

con is accepted with one change, recorded 2026-12-16. Its screens are built and tested (`tests/domain_modules.rs`).
The job costing is at `/con/jobs/:id/costing`, not `/con/jobs/:id`, because that path is the job record. The
construction doc's section 5 is updated to match. The server's status names are as its enums spell them (`Draft`,
`Submitted`, `Issued` ...), which the screens use.

inv is accepted as written on 2026-12-16. Its screens are built and tested (`tests/inv_screens.rs`, including the
empty item list and empty stock states added that day). Its open stock question is decision 9.

marina is accepted with three changes, recorded 2026-12-16. Its screens are built and tested
(`tests/domain_modules.rs`):
- The new booking form is at `/marina/new-booking`, not `/marina/bookings/new`: the bookings record route takes `new`
  as its id, and the Arrive and Depart actions need that route.
- The quote is shown after the booking is requested, not before. The server quotes stored bookings only.
- Who may request a booking is the server's list (dockmaster, yard manager, office, admin), wider than the
  "dockmaster and up" in the design.

Still open: none of the 19 designs.

Changing an accepted route later means changing its screen and tests too.

## Resolved in the code (not a decision)

- POS transaction transitions (`pos.md`): confirmed from `txn.rs` on 2026-12-16.
- TMS hours-of-service states (`tms.md`): confirmed from `hos.rs` on 2026-12-16.
