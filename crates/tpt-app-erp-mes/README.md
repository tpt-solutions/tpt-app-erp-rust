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

- Work in progress has no generic form: `POST /mes/wip` takes no body and makes a unit, which a form cannot send. The WIP board (`board.rs`) lists units from `GET /mes/wip` and makes one. Its advance and defect actions are generic.

- Bespoke screens from the design doc are not built.
- Field lists follow the design doc's entity sections. Fields the server adds later need a line in
  `src/lib.rs`. Money fields are sent as the server's `{amount, currency}` object (USD). Field names and required flags were checked against the server's request bodies on 2026-12-11.
