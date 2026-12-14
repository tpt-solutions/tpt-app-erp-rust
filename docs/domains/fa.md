# Fixed assets (fa)

Crate: tpt-app-erp-fa      Wave: 4      Server: new vertical
Asks: A19                  Status: server built (tpt-erp-rust fa crate, 39596b9); app crate not started

## 1. Purpose and personas
Register long-lived assets, depreciate them on a schedule, and record disposal. The server computes
depreciation and posts it to the ledger. The app shows registers, schedules and the monthly run.

- Accountant: maintains the register, runs depreciation.
- Auditor: reads the register and schedule.
- Facilities lead: sees where assets are.

## 2. Roles and permissions (PROPOSED)
| Role | View | Add and edit asset | Run depreciation | Dispose |
|------|------|--------------------|------------------|---------|
| viewer | yes | no | no | no |
| accountant | yes | yes | yes | yes |
| admin | yes | yes | yes | yes |

## 3. Server contract (all PROPOSED, A19)
| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /fa/categories | accountant | CRUD; method, life, residual rule | |
| CRUD | /fa/assets | accountant | CRUD with ETag | 412 |
| POST | /fa/assets/{id}/place-in-service | accountant | 200 schedule created | 409 |
| GET | /fa/assets/{id}/schedule | viewer and up | 200 `{periods:[{period, depreciation, accumulated, net}]}` | 404 |
| POST | /fa/depreciation-runs | accountant | 201 run (journal posted) | 409 (period closed or already run), 422 |
| POST | /fa/assets/{id}/dispose | accountant | 200 gain or loss | 409 |
| GET | /fa/register | viewer and up | 200 totals by category | |

## 4. Entities, money and state machines
- Category: depreciation method (straight line, declining balance), useful life, residual percentage.
- Asset: tag, description, category, cost (`Money`), acquisition date, location, status, linked `ap` bill, `cmms` asset.
- Asset: `Draft => InService`, `InService => FullyDepreciated`, `InService => Disposed`, `FullyDepreciated => Disposed`, `Draft => Cancelled`.
- All depreciation amounts are server-computed `Money` objects. The app never recomputes them.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /fa/assets | Register table (K1, K2, K8) | SignedIn |
| /fa/assets/:id | Detail with schedule | SignedIn |
| /fa/runs | Depreciation runs | accountant, admin |
| /fa/assets/:id/schedule | Depreciation schedule of one asset: each period's charge, accumulated and net book value | viewer, accountant, admin |
| /fa/register | Register summary (totals and categories) | viewer, accountant, admin |
| /fa/depreciation | Depreciation run for one month (`YYYY-MM`), posted once per period | accountant, admin |

## 6. Flows and validation
Create asset, place in service, run monthly depreciation, dispose. A run for a closed period returns 409 and
names the period (same pattern as `gl`).

| Rule | Client | Server |
|------|--------|--------|
| Cost positive | field | 422 |
| Run once per period | disable if already run | 409 |
| Dispose after service date | warn | 422 |

## 7. Cross-domain links
- Posting (server): depreciation Dr Depreciation expense, Cr Accumulated depreciation; disposal removes cost and accumulated amount, posts gain or loss.
- Links: `ap` bill that bought it, `cmms` maintenance record, `gl` accounts.

## 8. Module layout
`tpt-app-erp-fa`: `lib.rs`, `api.rs`, `assets.rs`, `schedule.rs`, `runs.rs`. Message type `FaMsg`.

## 9. Template notes
Must stay: server-owned maths, run guards, period-closed handling. May change: categories, asset fields, tag format, register layout.

## 10. Tests and acceptance
Screens: second run refused, disposed asset read-only. Contract: place in service, run, read schedule. Acceptance:
a run posts to the ledger and the register net value falls.

## 11. Risks, legal notes and open questions
- Tax depreciation (allowances, special rules) differs from book depreciation and varies by country. The doc states the app shows book depreciation only unless a server plugin supplies tax rules.
- Open: component assets and revaluations are out of v1.
