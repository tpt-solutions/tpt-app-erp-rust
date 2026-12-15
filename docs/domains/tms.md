# Fleet and dispatch (tms)

Crate: tpt-app-erp-tms      Wave: 1      Server: ready (dispatch score only)
Asks: A10, A30              Status: design draft

Rate cards (ask A34, `docs/domains/rates.md`): haulage by distance, weight and zone. Planned; the server holds the cards, the app shows the computed amounts.


## 1. Purpose and personas
Plan and watch deliveries: vehicles, drivers, trips, stops, geofences and driver hours. The server
engine has GPS ingestion, geofencing, route optimisation, hours-of-service rules and a Wasm dispatch
plugin. Only the dispatch score is exposed over HTTP.

- Dispatcher: assigns stops to drivers and trips, watches progress.
- Driver: sees assigned stops and records duty status.
- Fleet manager: reviews utilisation and compliance.

## 2. Roles and permissions
The server checks dispatcher or admin on `/tms/dispatch/score` (`score_handler` in `examples/tms/src/lib.rs`), so the older note that no role is checked is stale. The table below is the proposed role split:

| Role | View fleet | Plan trips | Score stops | Edit driver duty |
|------|-----------|-----------|-------------|-----------------|
| viewer | yes | no | no | no |
| dispatcher | yes | yes | yes | no |
| driver | own | no | no | own |
| admin | yes | yes | yes | yes |

## 3. Server contract
| Method | Path | Roles | Success | Errors | Status |
|--------|------|-------|---------|--------|--------|
| POST | /tms/dispatch/score | dispatcher, admin | 200 `{stop, score, plugin_loaded}` | 503 `{"error": "no dispatch plugin loaded"}` (the app shows the server's message) | VERIFIED `lib.rs:143` (route), `:161` (handler `score_handler`) |
| CRUD | /tms/vehicles, /tms/drivers, /tms/stops, /tms/geofences | see section 2 | CRUD (F1 to F5) | | VERIFIED A30 (tpt-erp-rust fc1f3e1, geofences; erp-server integration test) |
| CRUD | /tms/trips | dispatcher, admin | CRUD | | PROPOSED A30 |
| POST | /tms/trips/{id}/optimise | dispatcher | 200 ordered stops | 409, 422 | PROPOSED A30; engine `route.rs` |
| POST | /tms/drivers/{id}/duty | driver own, admin | 200 duty state | 409, 422 | VERIFIED A30 (fc1f3e1, `duty.rs:40`) |
| GET | /tms/drivers/{id}/hours | driver own, dispatcher | 200 hours remaining | 404 | VERIFIED A30 (fc1f3e1, `duty.rs:41`; admin also reads) |
| GET | /tms/positions | viewer and up | 200 latest positions | 401, 403 | VERIFIED A30 (fc1f3e1, `positions.rs:59`); store not yet fed from the bus |

Score request (VERIFIED `lib.rs:52`): `{"stop":"S1","weight":100}`. `weight` is an integer routing weight
(for example distance in metres) blended with demand by the plugin. A 503 means no plugin loaded; the app
shows "dispatch unavailable on this server", not an error (spec 9 M3).

## 4. Entities, money and state machines
- Vehicle: id, plate, capacity, status. Driver: id, name, licence class, duty state. Stop: id, address,
  position, demand. Trip: id, vehicle, driver, ordered stops, status. All PROPOSED (A30).
- Position: lat, lon, speed, time. Decimal degrees as strings, six places (decided 2026-12-16). GPS is not
  money, but keep coordinates out of any totals.
- Hours of service (`hos.rs`): a derived state machine with an 11 and 14 hour rule layer. Exact states,
  confirmed from `hos.rs` on 2026-12-16: off duty, on duty, driving, sleeper berth. Allowed moves: off duty
  to on duty; on duty to off duty, driving or sleeper berth; driving to on duty or sleeper berth; sleeper
  berth to on duty or off duty.
- Cost fields on trips (fuel, tolls) use `Money` objects.

## 5. Screens
| Path | Screen | Access |
|------|--------|--------|
| /tms | Fleet overview: vehicles and positions (K1, K14) | SignedIn |
| /tms/trips | Trip table (K1, K2, K6) | SignedIn |
| /tms/trips/:id | Trip detail: stops in order and optimise (K10). The edit form is /tms/trips/:id/edit | SignedIn; optimise for dispatcher, admin |
| /tms/drivers/:id | Driver hours and duty (the edit form is /tms/drivers/:id/edit) | signed in; the server limits it to the driver, dispatcher and admin |
| /tms/score | Stop scorer (works today) | dispatcher, admin |

Map display: positions in a table and a simple SVG plot first. A map tile library needs a licence
check and a CSP change (`connect-src`), so it is a later option.

## 6. Flows and validation
Score a stop: enter stop and weight, submit, show the score; 503 shows the unavailable notice. Plan
a trip: pick stops, ask the server to optimise, reorder, assign. The app never computes the route.

| Rule | Client (advisory) | Server (authoritative) |
|------|-------------------|------------------------|
| Weight is an integer | numeric field | 400 |
| Driver within hours | display remaining time | rule layer, 409 |
| Capacity not exceeded | display only | 422 |

Positions refresh on a manual or timed refresh. The spec bans polling in v1 (13), so use a refresh
button until a server push exists.

## 7. Cross-domain links
- Inbound from `oms` (shipments), `scrap` (outbound loads), `fsm` (technician routes).
- Outbound: link a trip to `/oms/orders/{id}`. Trip costs post to the ledger on the server.

## 8. Module layout
`tpt-app-erp-tms`: `lib.rs`, `api.rs`, `fleet.rs`, `trips.rs`, `drivers.rs`, `score.rs`. Message type
`TmsMsg`. Nav: Fleet, Trips, Score. Needs K14 (time series) from the widgets crate for hours charts.

## 9. Template notes
Must stay: 503 handling, role gates, the server as the only route planner. May change: stop fields,
geofence types, trip status names, map rendering, hours rules display for other jurisdictions.

## 10. Tests and acceptance
Screens: score with and without a plugin; forbidden for a viewer on optimise. Contract: score route and
the 503 case. Acceptance: dispatcher scores a stop; trip table lists trips once A30 exists.

## 11. Risks, legal notes and open questions
- Hours-of-service rules are regulatory (jurisdiction specific). The app displays the server's result
  and never decides compliance.
- Driver location is personal data. Show it only to roles that need it, and state retention on the
  server. Decided 2026-12-16: dispatch roles only, with a retention limit on the server. No live driver tracking until a data-protection review is done.
- Decided 2026-12-16: a driver signs in with a token that has the `driver` role and a driver id claim, so the hours screen shows only that driver's hours.
