# Rentals and bookings (rent)

Crate: tpt-app-erp-rent      Wave: 5      Server: new vertical
Asks: A24                    Status: server built (tpt-erp-rust rent crate, b35dfee); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): hourly, daily and weekly rates, deposit, damage and cleaning fees. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Rent out things and spaces by the hour, day or week: equipment, vehicles, rooms, venues. It manages
availability, bookings, deposits and returns. This domain replaces HR and payroll in the list of 20
(see the README, section 5).

- Counter agent: books, hands out and receives returns.
- Rental manager: sets rates, handles damage and disputes.
- Customer: a self-service booking portal is a later option.

## 2. Roles and permissions (PROPOSED)
| Role | View | Book | Check out and in | Set rates | Waive fees |
|------|------|------|------------------|-----------|-----------|
| viewer | yes | no | no | no | no |
| agent | yes | yes | yes | no | no |
| rental_manager | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A24)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /rent/resources | rental_manager write | CRUD (F1 to F5); kind, rate card | |
| CRUD | /rent/customers | agent | CRUD | |
| GET | /rent/availability?resource=&from=&to= | viewer and up | `{free:bool, conflicts:[...]}` | 422 |
| CRUD | /rent/bookings | agent | CRUD | 409 (conflict), 412 |
| POST | /rent/bookings/{id}/confirm, /cancel | agent | 200 (deposit and fees computed) | 409 |
| POST | /rent/bookings/{id}/checkout, /checkin | agent | 200 condition notes | 409 |
| POST | /rent/bookings/{id}/charges | agent, rental_manager | 201 extra charge | 422 |
| GET | /rent/bookings/{id}/quote | agent | `{rent, deposit, fees, total}` as `Money` | 422 |

## 4. Entities, money and state machines
- Resource: id, name, kind, capacity, rate card (hourly, daily, weekly, deposit as `Money`), status. Customer: contact, ID check reference.
- Booking: resource, customer, start, end, status, quote, deposit, charges.
- Booking: `Requested => Confirmed`, `Confirmed => CheckedOut`, `CheckedOut => Returned`, `Returned => Closed`, `Requested => Cancelled`, `Confirmed => Cancelled`, `Confirmed => NoShow`.
- Times are ISO 8601 with offset; the server owns time zones. Rates and fees are server-computed from the resource's rate card (`docs/domains/rates.md`).

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /rent/calendar | Booking grid by resource (K13) | SignedIn |
| /rent/availability | Availability check: a resource and a window, with the overlapping bookings | viewer, agent, rental_manager, admin |
| /rent/bookings/new | New booking with live availability and quote (K3, K4) | agent, rental_manager, admin |
| /rent/bookings/:id | Detail, check-out and check-in | SignedIn |
| /rent/resources | Resources and rates | SignedIn; edit manager |
| /rent/calendar | Booking calendar: resources by day over 14 days; cancelled and no-show bookings not drawn | viewer, agent, rental_manager, admin |
| /rent/returns | Due back today: checked-out bookings whose hire ends today | viewer, agent, rental_manager, admin |

## 6. Flows and validation
Quote, confirm, check out with a condition note, check in, close with deposit refund or damage charge.

| Rule | Client | Server |
|------|--------|--------|
| No overlapping booking | calendar hint | 409 |
| End after start | field | 422 |
| Deposit refunded only after return | hide | 409 |
| Damage charge needs a note | form | 422 |

Double-booking race: the server is the arbiter; two agents booking the same slot get one 409. The app
keeps the form and shows the next free slot.

## 7. Cross-domain links
- Posting (server): deposit Dr Bank, Cr Customer deposits; rental Cr Rental income; invoice via `ar` when billed on account.
- Links: `cmms` for resource servicing (an item due for service is unavailable), `inv` none, `crm` customers.

## 8. Module layout
`tpt-app-erp-rent`: `lib.rs`, `api.rs`, `calendar.rs`, `bookings.rs`, `resources.rs`, `returns.rs`. Message type `RentMsg`. Uses K13.

## 9. Template notes
Must stay: server availability and pricing, conflict handling. May change: resource kinds, rate card shape, check-in checklist, customer verification fields, calendar layout.

## 10. Tests and acceptance
Screens: conflict 409 keeps the form, forbidden fee waiver. Contract: quote, book, check out, check in. Acceptance: a booking runs end to end and the deposit nets to zero.

## 11. Risks, legal notes and open questions
- Consumer rental terms, damage waivers and deposit rules are regulated in some places and for some goods (vehicles, equipment).
- Identity-document handling is sensitive. Store a reference and a verified flag, not images.
- Open: do customers book online? That needs unauthenticated or customer-token access, which the v1 app does not have.
