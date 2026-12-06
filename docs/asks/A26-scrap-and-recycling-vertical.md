# A26: Scrap and recycling vertical (scrap)

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Status: IMPLEMENTED on master (49a5c2c), not filed
Source: the server section of [scrap.md](../domains/scrap.md). The routes below are copied from there.

## Problem
New server vertical for intake, grading and bale records.
The app will not depend on these routes until they exist (spec 10). Until then the module stays at its design doc.

## Proposed routes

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
| GET | /scrap/stock | viewer and up | stock by material and bay | |
| GET | /scrap/scale/readings | scale_operator | latest reading from the scale feed | 503 (no feed) |

The scale feed reaches the server over MQTT (the framework's `tpt-erp-mqtt`). The app reads the
latest reading; it never talks to the scale.

## Review
The server owner marks each route accepted, changed or dropped (TODO: Design follow-ups). Role names here are the domain doc's proposals; the server defines the real ones.
