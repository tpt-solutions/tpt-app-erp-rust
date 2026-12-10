# tpt-app-erp-mes

Manufacturing execution module for TPT App ERP: work in progress, defects, rework and OEE.

Wave 3, design in [`docs/domains/mes.md`](../../docs/domains/mes.md). Built on the declarative
resource module in [`tpt-app-erp-resource`](../tpt-app-erp-resource/): the list, create, detail
and action screens come from the resource descriptions in `src/lib.rs`. The server owns every
value and every rule; the screens repeat only the field checks that need no server data.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## What is built

The collections and actions the design doc lists for the server contract, as generic screens.
Bespoke screens the doc describes (for example a register, a map, a board or a timeline) are not
built here; see the gaps below.

## Gaps

- Work in progress is create-only: the server has no list route for it (only POST and GET by id).

- Bespoke screens from the design doc are not built.
- Field lists follow the design doc's entity sections. Fields the server adds later need a line in
  `src/lib.rs`. Money fields are sent as bare decimal strings; confirm each against the server
  contract test before relying on them.
