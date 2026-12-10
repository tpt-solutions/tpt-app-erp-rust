# tpt-app-erp-nurs

Nursery module for TPT App ERP: varieties, batches, moves, losses and orders.

Wave 6, design in [`docs/domains/nurs.md`](../../docs/domains/nurs.md). Built on the declarative
resource module in [`tpt-app-erp-resource`](../tpt-app-erp-resource/): the list, create, detail
and action screens come from the resource descriptions in `src/lib.rs`. The server owns every
value and every rule; the screens repeat only the field checks that need no server data.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## What is built

The collections and actions the design doc lists for the server contract, as generic screens.
Bespoke screens the doc describes (for example a register, a map, a board or a timeline) are not
built here; see the gaps below.

## Gaps

- Containers are not built: the server has no `/nurs/containers` route.

- Bespoke screens from the design doc are not built.
- Field lists follow the design doc's entity sections. Fields the server adds later need a line in
  `src/lib.rs`. Money fields are sent as the server's `{amount, currency}` object (USD). Field names and required flags were checked against the server's request bodies on 2026-12-11.
