# A27: Aquaculture vertical (aqua)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (a391d88), not filed
Source: the server section of [aqua.md](../domains/aqua.md). The routes below are copied from there.

## Problem
New server vertical for tanks, batches and alarms.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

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

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
