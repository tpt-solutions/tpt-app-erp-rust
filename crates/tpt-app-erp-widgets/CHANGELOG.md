# Changelog

All notable changes to `tpt-app-erp-widgets` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- K11 scale and weight entry (`scale`): `WeightEntry` with read-only net, `from_scale` for the
  server's latest reading, manual-entry marking, `WeightProblem` errors, and the entry view.
- K12 lot and batch trace tree (`lineage`): `TraceNode`, the flattened `TraceRow` layout and the
  tree view.
- K13 calendar and booking grid (`booking`): `BookingGrid` with cell lookup, keyboard focus
  movement (`Move`), a table view and grid view.
- K14 time series (`series`): `Series` and `Point` with exact `Decimal` values, scaled coordinates,
  an SVG line chart drawn as a `data:` image, and a table with a text summary.
- K15 rate card editor (`rate_card`): the wire model read from the server's rate-card JSON, a draft
  `Editor` with local checks that mirror the server's rules, the diff against the previous version,
  the preview request and breakdown reader, and the rules and breakdown views.
- Rate card screens as module `rates` (`rates_module`): the card list at `/rates/cards` and the
  card at `/rates/cards/:id`, covering the draft, checks, preview, save, impact check and publish.
  Shipped only when a build lists `"rates"` in `enabled_modules` and enables the `rates` feature.
- Host tests for the widgets and the rate card screens (`tests/rates_screens.rs`), and a wasm parity
  smoke test that renders the rate card screens.

### Changed
- Rate card editor refusals now show the second-admin publish rule rather than only the role.

### Not yet
- K13 and K14 are not on any screen. Each needs a domain module with its own data.
- K14 has its SVG chart as a `data:` image. AppFront has no SVG element yet.
- The default build leaves out the `rates` module until the server accepts ask A34
  (`docs/domains/rates.md` section 5).
