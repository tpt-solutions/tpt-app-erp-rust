# Aquaculture and hatcheries (aqua)

Crate: tpt-app-erp-aqua      Wave: 6 (niche)      Server: new vertical
Asks: A27                    Status: server built (tpt-erp-rust aqua crate, a391d88); app crate not started

Rate cards (ask A34, `docs/domains/rates.md`): price by size grade, volume discounts. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Run a fish, shellfish or hatchery operation: tanks and ponds, stocking batches, feeding, mortality,
water quality, grading and harvest, and sales lots. Sensors report water readings.

- Farm technician: feeds, samples, records mortality, handles transfers.
- Farm manager: watches growth, feed conversion and alarms.
- Sales coordinator: plans harvests and delivers.

## 2. Roles and permissions (PROPOSED)
| Role | View | Record daily work | Move or harvest | Edit units and limits | Sales lots |
|------|------|-------------------|-----------------|-----------------------|------------|
| viewer | yes | no | no | no | no |
| technician | yes | yes | no | no | no |
| farm_manager | yes | yes | yes | yes | yes |
| admin | yes | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A27)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /aqua/units | farm_manager write | CRUD (F1 to F5); tanks, ponds, raceways | |
| CRUD | /aqua/batches | technician | stocking batches | 412 |
| POST | /aqua/batches/{id}/feed | technician | 201 feed record | 422 |
| POST | /aqua/batches/{id}/mortality | technician | 201 | 422 |
| POST | /aqua/batches/{id}/sample | technician | 201 (count, weight) | 422 |
| POST | /aqua/batches/{id}/move | farm_manager | 200 split or merge | 409 |
| POST | /aqua/batches/{id}/harvest | farm_manager | 201 sales lot | 409 |
| GET | /aqua/units/{id}/readings?from=&to= | viewer and up | time series (temperature, oxygen, pH) | |
| CRUD | /aqua/alarms | farm_manager | alarm rules and events | |
| GET | /aqua/batches/{id}/performance | viewer and up | `{fcr, sgr, survival, biomass}` | |

Water readings come from sensors over MQTT to the server (`tpt-erp-mqtt`). The app shows series and alarms.

## 4. Entities, money and state machines
- Unit: id, kind, volume, status. Batch: species, source, stocked date, count, mean weight (decimal grams), unit.
- Records: feed (kg, type), mortality (count, cause), sample (count, mean weight), reading (metric, value, time).
- Batch: `Stocked => Growing`, `Growing => Grading`, `Grading => Growing`, `Growing => Harvesting`, `Harvesting => Closed`, `Growing => Lost`.
- Performance ratios (feed conversion, specific growth, survival) are server-computed and shown as decimals. Feed and fish costs are `Money`.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /aqua/units | Unit board with live status and alarms (K6, K14) | SignedIn |
| /aqua/batches/:id | Batch detail: record, growth and feed charts (K14) from `/series`, and performance ratios | SignedIn |
| /aqua/daily | Daily round: feed, deaths and samples per batch, each sent on its own (the handheld layout is at /aqua/round) | technician, farm_manager, admin |
| /aqua/round | Handheld round: one batch at a time, sharing the daily round's entries (`handheld.rs`) | technician, farm_manager, admin |
| /aqua/harvest | Harvest planner | farm_manager, admin |
| /aqua/alarms | Alarms | SignedIn |

## 6. Flows and validation
Daily round: for each unit record feed, mortality and a reading if no sensor. Harvest produces a sales lot with a
count, weight and trace back to the batch.

| Rule | Client | Server |
|------|--------|--------|
| Mortality not above live count | warn | 409 |
| Feed amount positive | field | 422 |
| Move conserves count | check | 409 |
| Alarm thresholds | display | server rules |

## 7. Cross-domain links
- Posting (server): feed Dr Biological assets or work in process, Cr Inventory; harvest to finished goods; sale via `oms` or `ar`.
- Links: `inv` feed stock, `qms` health and withdrawal records, `tms` live-fish transport, `scrap` none.

## 8. Module layout
`tpt-app-erp-aqua`: `lib.rs`, `api.rs`, `units.rs`, `batches.rs`, `daily.rs`, `harvest.rs`, `alarms.rs`. Message type `AquaMsg`. Uses K11 (weights) and K14.

## 9. Template notes
Must stay: server-computed ratios, count conservation checks, alarm display from the server. May change: species fields, unit kinds, record types, metrics shown, units of measure.

## 10. Tests and acceptance
Screens: sensor feed missing, mortality above count. Contract: stock, feed, mortality, harvest. Acceptance: a harvest lot traces back to its batch with the right feed totals.

## 11. Risks, legal notes and open questions
- Medicine use, withdrawal periods, welfare rules, effluent and food-safety records are regulated and differ by place. The app records them; it does not decide compliance.
- Biological asset valuation needs the accountant's policy.
- Assumptions to validate: farms have sensors or will add them; daily entry on a phone is acceptable; one batch concept fits both hatchery and grow-out.
- Open: alarms must fire when nobody has the app open; that is a server notification channel (A27), not an app polling loop.
