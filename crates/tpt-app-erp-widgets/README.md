# tpt-app-erp-widgets

Optional widgets for TPT App ERP domain modules. They are the shared-kit pieces that only some
domains need: a scale and weight entry, a lot trace tree, a booking grid, a time series, and the
rate card editor. Each widget depends on [`tpt-app-erp-core`](../tpt-app-erp-core/) and on
AppFront, the same rule as the domain modules. A module that does not need a widget does not
compile it in.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## Status

| Kit piece | Module | State |
|-----------|--------|-------|
| K11 scale and weight entry | [`scale`](src/scale.rs) | Logic and entry view built and tested on the host. Not on a domain screen yet. |
| K12 lot and batch trace tree | [`lineage`](src/lineage.rs) | Row layout and tree view built and tested. Not on a screen yet. |
| K13 calendar and booking grid | [`booking`](src/booking.rs) | Grid logic, keyboard focus and an accessible table view built and tested. Not on a screen yet. |
| K14 time series | [`series`](src/series.rs) | Table, scaled coordinates and an SVG line chart (drawn as a `data:` image, which the release CSP allows) built and tested. Not on a screen yet. |
| K15 rate card editor | [`rate_card`](src/rate_card.rs), [`rates_module`](src/rates_module.rs) | Wire model, draft editor, local checks, diff, preview and breakdown built and tested. The editor screens ship as module `rates`. |

The K15 editor is the only widget with a screen. It is left out of the default build because the
server routes it calls (ask A34, [rates.md](../../docs/domains/rates.md) section 5) are still
proposed. The contract test passes against the sibling `erp-server`, so enabling it is a
configuration change. See [TODO.md](../../TODO.md) for the open items.

## What each module provides

### `scale`: weight entry (K11)

- `WeightEntry` holds a gross and a tare weight. Net is always `gross - tare`, computed here and
  read only.
- `from_scale` takes the gross from the server's latest `Reading`. The widget never reads a scale
  itself; the scale reaches the server over MQTT.
- `set_gross` and `set_tare` parse typed values and return a `WeightProblem` when the text is not a
  valid weight. `is_manual` reports whether a value was typed by hand, so a record can show it.
- `view` draws the gross and tare fields, the read-only net, the scale reading with a "use it"
  action, the manual-entry marking and the field errors.

### `lineage`: trace tree (K12)

- `TraceNode` is the lineage as the server returns it. The server decides which lot went where;
  this module only lays the tree out.
- `rows` flattens the tree into `TraceRow` values with their depth, for reading.
- `view` draws the tree.

### `booking`: booking grid (K13)

- `Booking` places a resource booking on a day. Rows are resources and columns are days.
- `BookingGrid::new` takes the resources, the days and the bookings, and checks that each booking
  points at a real row and column.
- `cell` and `cell_text` return what sits in a cell. Overlaps are not refused here; the grid shows
  what the server returned, because conflicts are the server's decision.
- `focus` and `move_focus` (with `Move`) handle keyboard movement across the grid.
- `view` draws the grid with a table alternative.

### `series`: time series (K14)

- `Point` holds an `x` (`i64`) and an exact `y` (`Decimal`). `Series::new` takes a label and the
  points, and returns an error for an invalid series.
- `scaled` maps the points into a drawing box of a given width and height.
- `chart` and `svg_data_uri` draw the line chart. `table` and `summary` give the same data as
  text, so the figures are readable without the picture.

### `rate_card`: rate card model and editor (K15)

- The model mirrors the server's rate-card JSON. Decimals stay as the text the server sends and
  receives, so nothing is rounded or saved on the client.
- `Editor` edits a draft: add, remove, move and change rules, set bands and labels, and compare
  against the previous version with `diff_against`.
- `problems` and `draft_body` run the checks that mirror the server's rules, so a person sees a
  problem before a request is sent. The server repeats every check and decides.
- `SampleFacts` and `evaluate_body` build the preview request, and `read_breakdown` reads the
  server's breakdown for display.
- `rules_view` and `breakdown_view` draw the editor and the breakdown. The `*_path` functions give
  the rate-card routes.

### `rates_module`: the rate card screens

- `RatesModule` (id `rates`) provides two screens: the card list at `/rates/cards` and one card at
  `/rates/cards/:id`.
- Viewing needs `viewer`, `rate_admin` or `tax_admin`. Editing needs `rate_admin`. The server
  decides who may publish, and a second admin is required for a publish, so the module shows that
  rule when the server refuses.
- The screens cover the draft, local checks, preview, save, impact check and publish.

## Enabling a widget module

A build ships the rate card screens by listing the module and enabling its feature in the root
package:

```toml
# tpt-app-erp.toml
enabled_modules = ["gl", "rates"]
```

```bash
trunk build --release --features rates
```

`build.rs` refuses a listed module whose feature is off, and the root package's `module_for`
panics for a module with no constructor in the build.

## Testing

```bash
cargo test -p tpt-app-erp-widgets
cargo clippy -p tpt-app-erp-widgets --all-targets -- -D warnings
```

The widget tests cover the logic and the views on the host, using `tpt-appfront` with its `test`
feature. The host screen tests for the rate card screens are in
[`tests/rates_screens.rs`](../../tests/rates_screens.rs), and the wasm render check runs in the
parity smoke test described in [TODO.md](../../TODO.md).

## Design rules

- **The server decides.** A widget that checks a rule mirrors the server so the person sees the
  problem early. It is never the final word.
- **Exact amounts.** Weights, rates and series values use `rust_decimal::Decimal`. Nothing is
  rounded on the client.
- **Show what the server sent.** The grid, the trace and the breakdown draw the server's data. They
  do not recompute it.
- **Text alongside pictures.** The time series is always shown with its table.

## Versioning

The version is shared across the workspace. Changes are recorded in [CHANGELOG.md](CHANGELOG.md).

## Licence

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE), at your option.
