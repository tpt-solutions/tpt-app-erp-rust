# Craft beverage production (brew)

Crate: tpt-app-erp-brew      Wave: 6 (niche)      Server: new vertical
Asks: A25                    Status: server built (tpt-erp-rust brew crate, 9a3d039); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): excise by product and strength, per-unit fees. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Run a brewery, winery or distillery: recipes, tanks and barrels, production batches, packaging
runs, lot trace, and duty records. Small producers often use spreadsheets; this keeps the batch
history and the duty working in one place.

- Brewer or winemaker: plans and records batches, tank transfers and gravity or lab readings.
- Cellar hand: moves liquid between tanks and barrels, packages.
- Owner: stock on hand, cost per unit, and the duty figures for the filing the accountant prepares.

## 2. Roles and permissions (PROPOSED)
| Role | View | Record production | Package | Edit recipes | Duty figures |
|------|------|-------------------|---------|--------------|--------------|
| viewer | yes | no | no | no | no |
| cellar | yes | yes | yes | no | no |
| brewmaster | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A25)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /brew/recipes, /brew/vessels | brewmaster write | CRUD (F1 to F5) | |
| CRUD | /brew/batches | cellar | CRUD with ETag | 412 |
| POST | /brew/batches/{id}/transition | cellar | 200 | 409, 422 |
| POST | /brew/transfers | cellar | 201 (from vessel, to vessel, volume) | 409 (volume above content), 422 |
| POST | /brew/batches/{id}/readings | cellar | 201 (gravity, pH, temperature) | 422 |
| POST | /brew/packaging-runs | cellar | 201 lots created | 409, 422 |
| GET | /brew/lots/{lot}/trace | viewer and up | ingredients, vessels, packaging, shipments | 404 |
| GET | /brew/duty?period= | brewmaster | 200 computed by the duty plugin | 422 |

## 4. Entities, money and state machines
- Recipe: ingredients with quantities, target readings. Vessel: tank or barrel, capacity (decimal litres), current content, status.
- Batch: recipe, vessels, volumes, readings, cost (`Money`). Packaging run: format, count, lot numbers, volume used.
- Batch: `Planned => Brewing`, `Brewing => Fermenting`, `Fermenting => Conditioning`, `Conditioning => Packaged`, `Packaged => Closed`, `Fermenting => Dumped`, `Conditioning => Dumped`.
- Volumes are decimal strings in litres. Strength is a decimal percentage. Duty is a server computation returning `Money` per period, from an excise rate card (`docs/domains/rates.md`), not app code.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /brew/batches | Batch table (K1, K2, K6) | SignedIn |
| /brew/batches/:id | Batch detail: readings chart (K14), transfers, cost | SignedIn |
| /brew/board | Vessel board: fill level and batch per vessel (`board.rs`, read only) | viewer, cellar, brewmaster, admin |
| /brew/batches/:id/chart | Batch readings chart: gravity, pH and temperature in reading order (`batch_chart.rs`) | viewer, cellar, brewmaster, admin |
| /brew/transfers/new | Transfer | cellar, brewmaster, admin |
| /brew/packaging | Packaging runs | cellar, brewmaster, admin |
| /brew/lots/:lot | Lot trace: batch, recipe, vessels and readings (K12) | viewer, cellar, brewmaster, admin |
| /brew/duty | Duty figures | brewmaster, admin |

## 6. Flows and validation
Plan a batch from a recipe, brew, ferment with readings, transfer, package into lots. A recall
question ("which lots contain this ingredient lot?") is answered from the trace.

| Rule | Client | Server |
|------|--------|--------|
| Transfer not above vessel content or capacity | warn | 409 |
| Packaging volume matches batch volume less loss | show loss | server |
| No edit after Packaged | hide | 409 |

## 7. Cross-domain links
- Posting (server): ingredient use Dr Work in process, Cr Inventory; packaging Dr Finished goods, Cr Work in process; duty accrual per accountant policy.
- Links: `inv` ingredients and finished goods, `qms` lab results and failed batches, `oms` and `pos` sales, `tms` deliveries.

## 8. Module layout
`tpt-app-erp-brew`: `lib.rs`, `api.rs`, `batches.rs`, `vessels.rs`, `transfers.rs`, `packaging.rs`, `duty.rs`. Message type `BrewMsg`. Uses K12 and K14.

## 9. Template notes
Must stay: server volume rules, trace, duty from a plugin and not hard-coded. May change: product type (beer, wine, spirits, cider), stages, readings, vessel kinds, units, label fields.

## 10. Tests and acceptance
Screens: over-transfer 409, edited packaged batch refused. Contract: batch to packaged lot, then trace. Acceptance: tracing a finished lot returns its ingredient lots and vessels.

## 11. Risks, legal notes and open questions
- Excise, licensing, labelling and tax-paid status are regulated and differ by country and state. The app records and calculates through a plugin and **files nothing**.
- Assumptions to validate with two or three producers: they want duty figures in the tool; one system covers beer, wine and spirits; barrel-aged and solera tracking is needed.
- Open: bonded warehouse movements need a separate record. Not in v1.
