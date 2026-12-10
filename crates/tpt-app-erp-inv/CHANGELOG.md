# Changelog

All notable changes to `tpt-app-erp-inv` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- `InvModule`, the inventory module (`id` `"inv"`), with six nav links and eight screens.
- `InvMsg`, the screen messages, applied in `Module::update`.
- Data wiring to the server's `/inv` routes: items, stock, moves, valuation, and count sheets.
- Move form checks that mirror the server's shape rules, and a body that sends exact decimal
  quantities.
- Stock filtering, move history filtering, and item paging, all in the app over server data.
- Host tests for the pure rules in `state.rs` and for the screens against a fake server in
  `tests/inv_screens.rs` (root crate, `--features inv`).
