# Scrap and recycling yards (scrap)

Crate: tpt-app-erp-scrap      Wave: 6 (niche)      Server: new vertical
Asks: A26                     Status: server built (tpt-erp-rust scrap crate, 49a5c2c); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): price list by grade, deductions for moisture or contamination. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Buy scrap from sellers, weigh it, grade it, sort it into stock, and sell loads to mills and
processors. The yard's work centres on a weighbridge ticket: gross, tare, net.

- Scale operator: weighs vehicles in and out, issues tickets.
- Yard buyer: grades material, sets prices, pays sellers.
- Dispatcher: builds outbound loads and weighs them out.
- Owner: stock, margin and compliance records.

## 2. Roles and permissions (PROPOSED)
| Role | View | Weigh and ticket | Grade and price | Pay seller | Sell loads | Void ticket |
|------|------|------------------|-----------------|------------|------------|-------------|
| viewer | yes | no | no | no | no | no |
| scale_operator | yes | yes | no | no | no | no |
| buyer | yes | yes | yes | yes | no | no |
| dispatcher | yes | no | no | no | yes | no |
| admin | yes | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A26)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /scrap/sellers, /scrap/materials, /scrap/price-list | buyer write | CRUD (F1 to F5) | |
| POST | /scrap/tickets | scale_operator | 201 ticket (inbound or outbound) | 422 |
| POST | /scrap/tickets/{id}/weigh | scale_operator | 200 gross or tare recorded | 409 |
| POST | /scrap/tickets/{id}/lines | buyer | 201 graded line (material, weight, price) | 422 |
| POST | /scrap/tickets/{id}/close | buyer | 200 amount due | 409 |
| POST | /scrap/tickets/{id}/void | admin | 200 | 409 |
| POST | /scrap/payouts | buyer | 201 payout (cash or transfer) | 409, 422 |
| CRUD | /scrap/loads | dispatcher | outbound loads from stock | |
| GET | /scrap/weigh | Weigh station: open tickets and a manual gross or tare with a reason (scale feed not wired) | scale_operator, buyer, admin |
| /scrap/stock | viewer and up | stock by material and bay | |
| GET | /scrap/scale/readings | scale_operator | latest reading from the scale feed | 503 (no feed) |

The scale feed reaches the server over MQTT (the framework's `tpt-erp-mqtt`). The app reads the
latest reading; it never talks to the scale.

## 4. Entities, money and state machines
- Ticket: id, party, vehicle, direction (in, out), gross, tare, net (decimal strings in kilograms), lines, status.
- Line: material, weight, unit price (`Money`), amount (`Money`), moisture or contamination deduction.
- Ticket: `Open => Weighed`, `Weighed => Graded`, `Graded => Closed`, `Closed => Paid`, `Open => Voided`, `Weighed => Voided`.
- Net must equal gross minus tare; the server checks it. Every weight has a source: scale or manual entry, and manual entries are flagged.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /scrap/scale | Weigh station: live reading (K11), ticket form | scale_operator, buyer, admin |
| /scrap/tickets | Ticket table (K1, K2, K6) | SignedIn |
| /scrap/tickets/:id | Ticket detail: lines, deductions, payout | SignedIn |
| /scrap/prices | Price board | SignedIn; edit buyer, admin |
| /scrap/stock | Stock by material (kilograms and cost; the server row has no bay) | viewer, scale_operator, buyer, dispatcher, admin |
| /scrap/loads | Outbound loads | dispatcher, admin |
| /scrap/outbound | Outbound tickets: open one for a vehicle, list them (`outbound.rs`) | scale_operator, buyer, admin |

## 6. Flows and validation
Inbound: weigh in (gross), grade, weigh out (tare), close, pay. Outbound: pick stock, weigh out, sell.

| Rule | Client | Server |
|------|--------|--------|
| Net equals gross minus tare | display | 422 |
| Manual weight needs a reason | form | 422 |
| Seller identification recorded before payout | require fields | 422 |
| Voids need admin and a reason | hide | 403 |
| Large cash payouts flagged | warn | server rule |

## 7. Cross-domain links
- Posting (server): purchase Dr Inventory (by material), Cr Cash or Payables; sale Dr Receivable, Cr Revenue, Dr Cost of goods, Cr Inventory.
- Links: `inv` stock, `tms` loads and haulage, `ar` mill invoices, `qms` contamination and radiation alerts.

## 8. Module layout
`tpt-app-erp-scrap`: `lib.rs`, `api.rs`, `scale.rs`, `tickets.rs`, `prices.rs`, `stock.rs`, `loads.rs`. Message type `ScrapMsg`. Uses K11.

## 9. Template notes
Must stay: weight source flags, net check, seller identification fields, void control. May change: materials and grades, units (kg, lb, tonne), ticket layout, price list structure, deductions.

## 10. Tests and acceptance
Screens: scale feed down (503) allows flagged manual entry, void forbidden for operators. Contract: ticket to payout. Acceptance: an inbound ticket ends with the right amount due and the stock updates.

## 11. Risks, legal notes and open questions
- Scrap dealers are regulated in many places: seller identification, holding periods, payment-method limits, and reporting to police or regulators (catalytic converters, copper, and similar). The app keeps the records the server needs and **does not report**. Rules differ by jurisdiction.
- Hazardous and radioactive material handling is out of scope.
- Weights used for trade often need a certified scale ("legal for trade"). The app does not certify.
- Assumptions to validate: yards want a modern, cloud-capable ticket system; they will accept a scale integration over MQTT; their price lists change daily.
