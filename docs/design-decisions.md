# Design decisions pending (for the owner)

Written for: the server owner and the operator. Status as of 2026-12-16.

Each open question in the domain designs is listed here with the options and a recommendation. A question is
closed only when its owner writes the decision in the domain doc. Nothing below is decided by the app team alone.

## Questions that need a decision

| # | Where | Question | Options | Recommendation | Decides |
|---|-------|----------|---------|----------------|---------|
| 1 | `ar.md` line 70 (double submit) | Is a repeated Issue safe to retry? | a) server returns 409 "already issued" and the client treats it as done; b) server returns the issued invoice again with 200 | (a), which is what the server does now. The client should reload the invoice on 409 and show it as issued | AR owner |
| 2 | `oms.md` (open question: customer identity) | How does a signed-in token map to a customer id on an order? | a) the identity provider sets a customer claim, and the server checks it against the order's customer; b) a mapping table on the server | (a). It needs no extra storage and matches the OIDC login already in the app | Server team, with the operator |
| 3 | `pos.md` section 7 | Which ledger accounts does a sale post to? | a) names fixed in the engine; b) a per-tenant mapping in configuration | (b). Account names differ between tenants and should not be hard-coded | Finance owner |
| 4 | `pos.md` section 11 | How is a card tender recorded? | a) terminal approval code, last four digits, gateway reference and amount; b) anything more | (a). Never store the card number or security code. PCI scope stays with the terminal and gateway | Finance owner and compliance |
| 5 | `subs.md` section 11 | How are cards tokenised? | a) the gateway keeps the card and the server stores only a token; b) the server stores card data | (a). Card storage is never in the app or the server | Finance owner and compliance |
| 6 | `tms.md` line 46 (position) | How are GPS coordinates sent? | a) decimal strings, six places; b) JSON numbers | (a). Strings avoid rounding on the wire. Coordinates are not money and must stay out of totals | Server team |
| 7 | `tms.md` section 11 | How is driver location handled? | Retention period, who may see it, and the legal basis | Show it only to dispatch roles, and set a retention limit on the server. Needs a data-protection review before any live driver tracking | Owner and legal |
| 8 | `tms.md` section 11 | How does a driver sign in? | a) a token with the `driver` role and a driver id claim; b) a separate driver login | (a), so the hours screen can check that a driver sees only their own hours | Server team, with the operator |

Questions 1 to 6 can be closed with a written decision. Questions 7 and 8 need the operator or legal input listed
in the TODO.

## Designs awaiting acceptance

The TODO lists 19 vertical designs marked PROPOSED: inv, ar, ap, proc, qms, cmms, crm, subs, fa, psa, fsm, con, re,
rent, brew, scrap, aqua, marina, nurs. The owner marks each route accepted, changed or dropped in its domain doc.
The app has built screens for most of them, so a route that is built and tested is usually accepted as written.
Changing a route later means changing its screen and tests.

## Resolved in the code (not a decision)

- POS transaction transitions (`pos.md`): confirmed from `txn.rs` on 2026-12-16.
- TMS hours-of-service states (`tms.md`): confirmed from `hos.rs` on 2026-12-16.
