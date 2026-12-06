# A25: Craft beverage vertical (brew)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (9a3d039), not filed
Source: the server section of [brew.md](../domains/brew.md). The routes below are copied from there.

## Problem
New server vertical for batches, recipes and excise records.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /brew/recipes, /brew/vessels | brewmaster write | CRUD (F1 to F5) | |
| CRUD | /brew/batches | cellar | CRUD with ETag | 412 |
| POST | /brew/batches/{id}/transition | cellar | 200 | 409, 422 |
| POST | /brew/batches/{id}/fill | cellar | 201 (added by the server: litres from the brewhouse into a vessel; the first fill starts brewing) | 409, 422 |
| POST | /brew/transfers | cellar | 201 (from vessel, to vessel, volume) | 409 (volume above content), 422 |
| POST | /brew/batches/{id}/readings | cellar | 201 (gravity, pH, temperature) | 422 |
| POST | /brew/packaging-runs | cellar | 201 lots created | 409, 422 |
| GET | /brew/lots/{lot}/trace | viewer and up | ingredients, vessels, packaging, shipments | 404 |
| GET | /brew/duty?period= | brewmaster | 200 computed by the duty plugin | 422 |

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
