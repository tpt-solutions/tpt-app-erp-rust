# Nurseries and horticulture (nurs)

Crate: tpt-app-erp-nurs      Wave: 6 (niche)      Server: new vertical
Asks: A29                    Status: server built (tpt-erp-rust nurs crate, 30f4068); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): price by size grade, volume discounts. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Grow and sell plants: batches by growth stage, bench and bay locations, potting-up and moves,
losses, availability for sale, orders, and plant-health records.

- Grower: records sowing, potting-up, moves and losses.
- Sales: checks what is available now and soon, takes orders.
- Owner: stock value, losses and what to grow next season.

## 2. Roles and permissions (PROPOSED)
| Role | View | Record growing work | Take orders | Edit catalogue | Pricing |
|------|------|---------------------|-------------|----------------|---------|
| viewer | yes | no | no | no | no |
| grower | yes | yes | no | no | no |
| sales | yes | no | yes | no | no |
| manager | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A29)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /nurs/varieties, /nurs/locations, /nurs/containers | manager write | CRUD (F1 to F5) | |
| CRUD | /nurs/batches | grower | CRUD with ETag | 412 |
| POST | /nurs/batches/{id}/transition | grower | 200 stage change (for example sown to potted) | 409, 422 |
| POST | /nurs/batches/{id}/move | grower | 200 location change, optional split | 409 |
| POST | /nurs/batches/{id}/loss | grower | 201 (count, reason) | 409 (above live count) |
| GET | /nurs/availability?from=&variety= | viewer and up | quantities by ready date | |
| POST | /nurs/orders | sales | 201 order with allocations | 409 (short), 422 |
| POST | /nurs/orders/{id}/pick, /dispatch | sales | 200 | 409 |
| POST | /nurs/batches/{id}/health-records | grower | 201 (inspection, treatment) | 422 |

## 4. Entities, money and state machines
- Variety: name, botanical name, container sizes, days per stage. Batch: variety, quantity, stage, location, source, ready date, unit cost (`Money`).
- Batch: `Sown => Germinating`, `Germinating => Pricked`, `Pricked => Potted`, `Potted => Growing`, `Growing => Ready`, `Ready => Sold`, `Growing => Written`, `Ready => Written`.
- Losses reduce count; they never delete history. Stock value is quantity times cost per unit, computed on the server.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /nurs/batches | Batch table (K1, K2, K6) | SignedIn |
| /nurs/batches/:id | Detail: stage history, moves, losses (K12) | SignedIn |
| /nurs/map | Bench and bay map with batches | SignedIn |
| /nurs/availability | Availability by ready date (date input; batch, variety, ready on, available) | viewer, grower, sales, manager, admin |
| /nurs/orders | Orders and picking | sales, manager, admin |
| /nurs/round | Grower round: one batch at a time, with a loss and a move (`round.rs`) | grower, manager, admin |

## 6. Flows and validation
Sow, move through stages, pot up, record losses, mark ready, allocate to orders, pick and dispatch.

| Rule | Client | Server |
|------|--------|--------|
| Loss not above live count | warn | 409 |
| Move conserves quantity | check | 409 |
| Order not above available | show shortage | 409 |
| Stage order | offer next stages | 409 |

## 7. Cross-domain links
- Posting (server): growing cost Dr Work in process (plants), Cr Inventory and labour; sale via `oms` or `ar`; write-offs Dr Loss, Cr Work in process.
- Links: `inv` for pots, compost and chemicals, `qms` for treatment records, `tms` for deliveries, `crm` trade customers.

## 8. Module layout
`tpt-app-erp-nurs`: `lib.rs`, `api.rs`, `batches.rs`, `locations.rs`, `availability.rs`, `orders.rs`, `round.rs`. Message type `NursMsg`. Uses K12.

## 9. Template notes
Must stay: count conservation, server availability, no history deletion. May change: stage list, container sizes, variety attributes, label and tag text, location structure.

## 10. Tests and acceptance
Screens: short order, loss above count. Contract: sow to ready to order to dispatch. Acceptance: an order is allocated from batches that will be ready by its date.

## 11. Risks, legal notes and open questions
- Plant health, pest and disease records, movement documents and passports are regulated and differ by country. The app stores records and references; it does not issue passports.
- Chemical treatments have legal use and withdrawal rules; records only.
- Assumptions to validate: growers will do a phone-based round; ready-date forecasting matters more than precise costing; wholesale ordering by availability is the main sales flow.
