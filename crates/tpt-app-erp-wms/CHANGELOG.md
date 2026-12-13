# Changelog

All notable changes to `tpt-app-erp-wms` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- `WmsModule` (id `wms`), the warehouse module, with six nav links and seven screens:
  - Stock at a bin (`/wms/stock`): look up stock by bin or item; the server's answer is shown.
  - Receive a lot (`/wms/receive`): book a delivery into a lot at a bin, with checks before the
    request is sent.
  - Pallet detail and move (`/wms/pallets/:lpn`): show one pallet and move it to another bin.
  - Pick from a bin (`/wms/pick`): pick stock against an order from a bin and lot.
  - Cycle counts (`/wms/counts`): start a count for a bin, enter counted quantities, and reconcile
    with a reason.
  - Plan a wave (`/wms/waves`): order a set of bins by walking distance for one wave.
  - Pick list (`/wms/pick-list`): show a planned wave's pick list in route order.
- Role lists `VIEW_ROLES`, `RECEIVE_ROLES`, `PICK_ROLES`, `COUNT_ROLES` and `PLAN_ROLES`, matching
  `docs/domains/wms.md` section 2.
- `WmsMsg` for the screen messages, applied in `Module::update`.
- Public screen functions (`stock_screen`, `receive_screen`, `pick_screen`, `counts_screen`,
  `wave_screen`, `pick_list_screen`) for callers that place a screen without the route table.
- Host tests for the screens and their routes in `tests/wms_screens.rs`.
- Contract test coverage in `scripts/contract-test.py` (49 wms checks passed against the sibling
  `erp-server` on 2026-12-10).

### Not yet
- The module is not in the default build. `tpt-app-erp.toml` lists only `"gl"`.
- The pick list needs `GET /waves/{id}` on the server, which is on branch `wms-wave-route` in
  `tpt-erp-rust` and is not merged.
- The server contract is still marked PROPOSED (ask A7).
- The screens are not yet covered by the accessibility check.
