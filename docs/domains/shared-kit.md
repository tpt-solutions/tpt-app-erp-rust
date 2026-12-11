# Shared kit

The UI pieces that recur across the 25 domain docs. Written after the domains, from what they
actually reference (counts below are from the docs, 2026-12-05). Build each once. A domain module
uses them and writes only what is specific to its domain.

Placement rule: a piece used by many domains and needing nothing but the core's types goes in
`tpt-app-erp-core`. A heavier or niche piece goes in an optional crate, `tpt-app-erp-widgets`,
which depends only on the core. A module that does not need a widget does not pay for it in its bundle.

| Id | Piece | Used by (domains) | Home | Wave needed |
|----|-------|-------------------|------|-------------|
| K1 | Paged, sortable table | 21 | core | 0 |
| K2 | Filter bar | 18 | core | 1 |
| K3 | Form with field validation | 7 (and every create or edit screen) | core | 0 |
| K4 | Money field and display | 6 (and every money screen) | core | 0 (exists as `money.rs`) |
| K5 | Entity picker | 2 named; every id field needs one | core | 1 |
| K6 | Status badge with allowed actions | 19 | core | 1 |
| K7 | Version conflict handling (412) | 2 named; every editable row | core | 1 |
| K8 | CSV import and export | 3 | core | 1 |
| K9 | Document lines editor | 7 | core | 0 (journal) |
| K10 | Route link helper | 6 | core | 1 |
| K11 | Scale and weight entry | 2 | widgets | 6 |
| K12 | Lot and batch trace tree | 4 | widgets | 3 |
| K13 | Calendar and booking grid | 6 | widgets | 4 |
| K14 | Time series chart | 8 | widgets | 3 |
| K15 | Rate card editor | 14 (see [rates.md](rates.md)) | widgets | 2 |

## K1 Paged, sortable table
Maps to the CRUD list contract (README F2): `page`, `per_page` (default 20, cap 1000), and `total`.
Sorts and pages on the server where the route allows, otherwise on the loaded page. Switches to
virtual scrolling above 200 rows (spec 13). Horizontal scroll, never hidden columns (spec 8.5).
States: skeleton, empty, error, forbidden. Keyboard: arrow keys and Enter on a row.

## K2 Filter bar
Builds inputs from the entity's filter fields, read from the route's `openapi.json` (F1) so a customer
who adds a field gets a filter without code. Changing a filter resets to page 1.

## K3 Form with field validation
Local state only (spec 5.4). Errors are `role="alert"` and tied to their field (spec 8.3). A 400 or 422
message from the server is shown next to the form, with the form's values kept. Submit is disabled
in flight. This is the home of the double-submit guard every domain asks for.

## K4 Money field and display
Already `money.rs`: exact `Decimal`, rejects letters, exponents and extra decimal places. K4 adds the
two wire shapes seen on the server: the `Money` object (`{"amount","currency"}`, F5) and the bare
decimal string (GL, F6). Display is two places with grouping; the stored value is never rounded.
Scale handling for non-USD currencies is out of v1.

## K5 Entity picker
A search box over a list route (`?name=` or the route's filter field), debounced by a manual search
button in v1 (no polling). Shows `code` and `name`. Stores the id only.

## K6 Status badge with allowed actions
Shows a state machine's current state, and lists the actions the user may take next. The allowed
next states come from the server (a `GET` on the row, or a field in the response); until the server
sends them, the module holds a copy of the transition list from its doc. The copy is advisory; the
server returns 409 on an illegal jump. Colour is never the only signal (spec 8.3).

## K7 Version conflict handling
`GET /{id}` returns an `ETag`; `PUT /{id}` sends `If-Match`. On 412 the form shows "This record changed
since you opened it", offers Reload, and keeps the user's edits for comparison. Applies to every
CRUD-backed edit screen.

## K8 CSV import and export
Export is `GET /export.csv` with the current filter (it reads every page). The server needs the bearer
token, so the app fetches the text and offers a `data:` download; a plain link cannot send the token. Import
is `POST /import.csv` with the pasted rows as the body (no file input yet). The server answers
`{"created": n}` or one 400 message: it reports no per-row errors. Role-gated by the route's `List` and
`Create` policies.

## K9 Document lines editor
Header fields plus a list of lines with add and remove by keyboard, per-line `Money`, and a live
total for display. Used by journal entries, invoices, bills, purchase orders, orders, and claims.
The total shown is a preview; the server's total is the one saved. Lines stack vertically below 360 px.

## K10 Route link helper
`link_to(path_template, params)` returns a link only if some mounted module owns that path. It lets
a module point at another domain without depending on its crate (README rule 6). The core keeps the
list of mounted patterns from `Module::screens`.

## K11 Scale and weight entry (widgets)
A weight input that shows the latest scale reading from the server and flags manual entry. Fields:
gross, tare, net (net is read-only and checked against gross minus tare). The scale reaches the server
over MQTT; the widget only reads the server's latest value. Needed by `scrap`, and by `aqua`
samples. Grain and aggregate domains would reuse it.

## K12 Lot and batch trace tree (widgets)
Renders a lineage: ingredient lots to batch to packaged lots to shipments, and the reverse. Reads a
trace response from the server; builds no lineage itself. Used by `wms`, `brew`, `qms`, `nurs`.

## K13 Calendar and booking grid (widgets)
Rows are resources (berths, technicians, equipment, units, people), columns are time. Cells show bookings,
and a click opens the record. Pure rendering over the server's availability and booking lists; conflict
decisions stay on the server. Needs keyboard navigation and a text alternative for each cell.

## K14 Time series chart (widgets)
A small SVG line chart (readings, OEE, MRR, budget burn). Written on AppFront primitives so no chart
crate is needed; a third-party chart crate must pass `cargo deny check` first (spec 15.3). Always
paired with a table, so the data is available without the picture.

## K15 Rate card editor (widgets)
One module-agnostic screen for editing fees, rates, discounts and tax cards, so no domain writes its own.
It lists rules in priority order, picks a rule kind, builds conditions from the card's fact schema,
shows a diff against the previous version, previews the server's evaluation for sample facts, and
publishes with the impact count and a second-person step. It does no arithmetic that is saved; the
server evaluates. Design, rule kinds and the proposed server contract are in [rates.md](rates.md) and ask A34.
Used by every domain that charges, discounts or taxes, through a route link (K10) carrying the card id.

## Build order
1. Wave 0 and 1: K1, K3, K4, K9 first (the ledger and the three mounted verticals), then K2, K5, K6, K7, K8, K10.
2. Wave 2: K15 (first needed by the `ar` late fee and `pos` discounts; needs ask A34).
3. Wave 3: K12 and K14 (`wms`, `mes`, `qms`, `cmms`).
4. Wave 4 and 5: K13 (`psa`, `fsm`, `re`, `rent`).
5. Wave 6: K11 (`scrap`, `aqua`).

## Gaps this exposes in the core
- A `Module` needs a way to publish its route patterns for K10. Add `Module::screens` introspection in the core.
- Tables and forms need the transport to be async (spec 5.6, risk 2). K1, K5 and K7 depend on `Resource`.
  - Decided (M1): requests are async. `api::Transport` is the native async trait, and `api::DynTransport` is its object-safe form, held by `AppState`. Calls run through `api::spawn` (the browser spawns them, host tests run them to completion). Each loaded value is a generation-checked slot in the module's state, not a `tpt_appfront` `Resource`, because a slot can also say "not asked for yet". See `docs/write-a-module.md`.
- A shared "document" type for K9 should live in the core so `ar`, `ap` and `proc` do not each define one.
