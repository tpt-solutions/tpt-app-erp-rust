# A30: TMS fleet routes: vehicles, drivers, trips, hours of service

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: DRAFT, not filed
Source: the server section of [tms.md](../domains/tms.md). The routes below are copied from there.

## Problem
Only dispatch scoring is exposed today (spec 10, A30).
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| POST | /tms/dispatch/score | any authenticated (F8) | 200 `{stop, score, plugin_loaded}` | 503 plain text `no dispatch plugin loaded` (F7) | VERIFIED `lib.rs:106`, `:131` |
| CRUD | /tms/vehicles, /tms/drivers, /tms/stops, /tms/geofences | see section 2 | CRUD (F1 to F5) | | PROPOSED A30 |
| CRUD | /tms/trips | dispatcher, admin | CRUD | | PROPOSED A30 |
| POST | /tms/trips/{id}/optimise | dispatcher | 200 ordered stops | 409, 422 | PROPOSED A30; engine `route.rs` |
| POST | /tms/drivers/{id}/duty | driver own, admin | 200 duty state | 409, 422 | PROPOSED A30; engine `hos.rs` |
| GET | /tms/drivers/{id}/hours | driver own, dispatcher | 200 hours remaining | 404 | PROPOSED A30 |
| GET | /tms/positions | viewer and up | 200 latest positions | 401, 403 | PROPOSED A30; ingest `ingest.rs` |

Score request (VERIFIED `lib.rs:39`): `{"stop":"S1","weight":100}`. `weight` is an integer routing weight
(for example distance in metres) blended with demand by the plugin. A 503 means no plugin loaded; the app
shows "dispatch unavailable on this server", not an error (spec 9 M3).

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
