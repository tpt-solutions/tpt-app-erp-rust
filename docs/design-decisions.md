# Design decisions

Written for: the server owner and the operator. Status as of 2026-12-16.

On 2026-12-16 the owner asked for the recommendations to be followed. Each decision below is the recommendation
from the earlier pack, recorded as decided. Each one is also written in its domain doc. Where a decision needs
server or operator work, that work is listed in the TODO. Any decision can be reversed by the owner in its domain doc.

## Decisions

| # | Where | Question | Decision (2026-12-16) | Work left |
|---|-------|----------|-----------------------|-----------|
| 1 | `ar.md` line 70 | Is a repeated Issue safe to retry? | The server's 409 "already issued" stands. The client treats it as done and reloads the invoice. | Client handling of 409 on Issue (TODO) |
| 2 | `oms.md` line 116 | How does a signed-in token map to a customer id on an order? | The identity provider sets a customer claim. The server checks it against the order's customer. No mapping table. | Server check (TODO, server repo) |
| 3 | `pos.md` line 83 | Which ledger accounts does a sale post to? | Per-tenant mapping in configuration. No account names fixed in the engine. | Server configuration (TODO, server repo) |
| 4 | `pos.md` line 104 | How is a card tender recorded? | The terminal approval code, last four digits, gateway reference and amount. Never the card number or security code. PCI scope stays with the terminal and gateway. | Server record fields (TODO, server repo) |
| 5 | `subs.md` line 81 | How are cards tokenised? | The gateway keeps the card. The server stores only its token. | Confirm with the gateway integration (TODO) |
| 6 | `tms.md` line 46 | How are GPS coordinates sent? | Decimal strings, six places. Coordinates stay out of all totals. | Server and client parsing (TODO) |
| 7 | `tms.md` line 98 | How is driver location handled? | Shown only to dispatch roles, with a retention limit on the server. No live driver tracking until a data-protection review is done. | Data-protection review (TODO, owner and legal) |
| 8 | `tms.md` (driver sign-in) | How does a driver sign in? | A token with the `driver` role and a driver id claim, so the hours screen shows only that driver's hours. | Identity provider claim (TODO, operator) |

Decisions 2 to 8 need work in the server repo or with the operator. The decision is recorded now; the work is in the TODO.

## Designs

The TODO listed 19 vertical designs marked PROPOSED. Following the recommendation (a built and tested route is
accepted as written), these 16 are accepted as written on 2026-12-16: ar, ap, proc, qms, cmms, crm, subs, fa, psa,
fsm, re, rent, brew, scrap, aqua and nurs.

Still open: inv, con and marina. Their screens are not built yet, so there is nothing to test against. They stay
PROPOSED until their screens are built and tested.

Changing an accepted route later means changing its screen and tests too.

## Resolved in the code (not a decision)

- POS transaction transitions (`pos.md`): confirmed from `txn.rs` on 2026-12-16.
- TMS hours-of-service states (`tms.md`): confirmed from `hos.rs` on 2026-12-16.
