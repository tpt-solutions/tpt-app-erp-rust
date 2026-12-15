# Marinas and boatyards (marina)

Crate: tpt-app-erp-marina      Wave: 6 (niche)      Server: new vertical
Asks: A28                      Status: server built (tpt-erp-rust marina crate, 62e9137); app screens built and tested 2026-12-16 (accepted with three changes, see section 5)

Rate cards (ask A34, `docs/domains/rates.md`): seasonal, monthly and transient rates, utilities. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Run a marina or boatyard: berths and slips, vessels and owners, seasonal and transient bookings,
haul-out and storage, work orders, and metered utilities.

- Dockmaster: assigns berths, handles arrivals and departures.
- Yard manager: schedules haul-outs, storage and repair work.
- Office: bills seasonal contracts and utilities.
- Boat owner: a portal is a later option.

## 2. Roles and permissions (PROPOSED)
| Role | View | Book berths | Haul-out and storage | Work orders | Billing |
|------|------|-------------|----------------------|-------------|---------|
| viewer | yes | no | no | no | no |
| dockmaster | yes | yes | no | no | no |
| yard_manager | yes | yes | yes | yes | no |
| office | yes | yes | no | no | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A28)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /marina/berths, /marina/vessels, /marina/owners | dockmaster write | CRUD (F1 to F5) | |
| GET | /marina/berths/availability?from=&to=&loa=&beam=&draft= | viewer and up | berths that fit and are free | 422 |
| CRUD | /marina/bookings | dockmaster | CRUD | 409 (conflict), 412 |
| POST | /marina/bookings/{id}/arrive, /depart | dockmaster | 200 | 409 |
| CRUD | /marina/haulouts | yard_manager | lifts, storage slots, dates | 409 |
| CRUD | /marina/work-orders | yard_manager | CRUD; labour, parts | |
| POST | /marina/meters/readings | dockmaster | 201 (power, water) | 422 |
| POST | /marina/billing-runs | office | 202 run (seasonal and utilities) | 409 |
| GET | /marina/bookings/{id}/quote | dockmaster | `{rate, utilities, tax, total}` as `Money` | 422 |

## 4. Entities, money and state machines
- Berth: id, name, dock, length, max beam, max draft, amenities, status. Vessel: name, registration, length, beam, draft, owner.
- Booking: berth, vessel, start, end, kind (seasonal, monthly, transient), rate, status.
- Booking: `Requested => Confirmed`, `Confirmed => Arrived`, `Arrived => Departed`, `Departed => Closed`, `Requested => Cancelled`, `Confirmed => Cancelled`, `Confirmed => NoShow`.
- Haul-out: `Scheduled => LiftedOut`, `LiftedOut => InStorage`, `InStorage => Launched`, `Scheduled => Cancelled`.
- Dimensions are decimal strings in metres or feet (a tenant setting). Rates and utilities are `Money`; meter usage is decimal.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /marina/map | Berth grid by dock with occupancy (K13) | SignedIn |
| /marina/bookings | Booking table (K1, K2, K6). Actions by state, 2026-12-16: confirm and cancel (requested), no-show (confirmed), arrive (confirmed), depart (arrived), close (departed); confirm, cancel, no-show and close send the target state to `transition` | SignedIn; the actions dockmaster and admin |
| /marina/new-booking | New booking: fit check, then request, then quote (K3, K4), in `booking.rs`. Changed 2026-12-16 from `/marina/bookings/new`, which the bookings record route takes as its id. The quote is shown after the request, because the server quotes stored bookings only | yard_manager, dockmaster, office, admin (the server's list) |
| /marina/yard | Haul-out calendar and storage plan (K13) | yard_manager, admin |
| /marina/work-orders | Work orders | yard_manager, admin |
| /marina/meters | Meter readings | dockmaster, admin |
| /marina/billing | Billing runs | office, admin |

## 6. Flows and validation
Search free berths that fit a vessel, quote, book, arrive, record meters, depart, bill. Haul-outs reserve a lift
and a storage slot.

| Rule | Client | Server |
|------|--------|--------|
| Vessel fits berth (length, beam, draft) | filter list | 409 |
| No overlapping booking | calendar hint | 409 |
| Meter readings never decrease | warn | 422 |
| Billing run once per period | disable | 409 |

## 7. Cross-domain links
- Posting (server): bookings and utilities bill through `ar`; deposits and prepaid seasons Dr Bank, Cr Deferred income, released over the season.
- Links: `ar` customer account, `cmms` for marina equipment, `inv` parts, `crm` owner contacts.

## 8. Module layout
`tpt-app-erp-marina`: `lib.rs`, `api.rs`, `berths.rs`, `bookings.rs`, `yard.rs`, `meters.rs`, `billing.rs`. Message type `MarinaMsg`. Uses K13.

## 9. Template notes
Must stay: server fit and conflict checks, billing runs. May change: berth attributes, dimension units, season rules, amenities, yard flow, utility types.

## 10. Tests and acceptance
Screens: vessel too large, double booking 409. Contract: availability, booking, meter, billing run. Acceptance: a seasonal booking bills monthly and utilities match readings.

## 11. Risks, legal notes and open questions
- Liens and the sale of abandoned vessels are strictly regulated; the app records notices and dates and gives no legal advice.
- Vessel registration and title are not verified by the app.
- Environmental rules (pump-out, hazardous waste) are records only.
- Assumptions to validate: small marinas use paper or generic tools; they want seasonal billing and berth fit most; owners will want a portal.
