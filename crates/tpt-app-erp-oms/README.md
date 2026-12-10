# tpt-app-erp-oms

E-commerce orders and catalog module for TPT App ERP: products, orders, order actions and checkout.

Wave 1, design in [`docs/domains/oms.md`](../../docs/domains/oms.md). Built on the declarative
resource module in [`tpt-app-erp-resource`](../tpt-app-erp-resource/): the list, create, detail
and action screens come from the resource descriptions in `src/lib.rs`. The server owns every
value and every rule; the screens repeat only the field checks that need no server data.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## What is built

- The collections and actions the design doc lists for the server contract, as generic screens.
- The checkout screen at `/oms/checkout` (`src/checkout.rs`). A basket of lines (SKU, quantity,
  unit price, and a currency code) is sent as a bare JSON array to `POST /oms/checkout`. The result
  shows the status, total, transaction id and any backordered lines. The screen never computes a total.

The module is a `Composite` of the generic resource module and the checkout part, so both share the
`oms` module id in the build.

## Gaps

- A failed checkout shows core's fixed server-error text. Core keeps 500 bodies out of the error on
  purpose, so the server's short-stock message does not reach the screen until A10 is done
  (docs/domains/oms.md section 3, F7).
- Checkout has no idempotency key. The button is disabled while a checkout is in flight, but a retry
  after a lost response can still create a second order (docs/domains/oms.md section 6).
- The basket is a one-off form, not a saved cart. Lines are typed by SKU, not picked from the catalog.
- Returns, backorder fulfilment and the returns queue are not built.
- Other bespoke screens from the design doc (for example a register, a map, a board or a timeline)
  are not built.
- Field lists follow the design doc's entity sections. Fields the server adds later need a line in
  `src/lib.rs`. Money fields are sent as the server's `{amount, currency}` object (USD). Field names and required flags were checked against the server's request bodies on 2026-12-11.
