# tpt-app-erp-pos

Point-of-sale module for TPT App ERP: returns, exchanges and drawer reconciliation.

Wave 1, design in [`docs/domains/pos.md`](../../docs/domains/pos.md). Built on the declarative
resource module in [`tpt-app-erp-resource`](../tpt-app-erp-resource/): the list, create, detail
and action screens come from the resource descriptions in `src/lib.rs`. The server owns every
value and every rule; the screens repeat only the field checks that need no server data.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## What is built

- The return, exchange and drawer forms the design doc lists, as generic screens.
- The register at `/pos/sale` (`src/register.rs`). Lines (item id, name, quantity, unit price, tax)
  and tenders (Cash, Card, GiftCard, StoreCredit) are sent to `POST /pos/sale`: quantities as whole
  numbers, and prices, tax and tenders as `Money` objects in dollars and cents (A32). The
  receipt shows the server's total, subtotal, tax, discount and applied tenders. The screen shows an
  estimate before ringing, but the estimate is a hint: promotions can lower the total below it.

## Gaps

- The register sends `Money` amounts. The server still accepts bare whole-unit integers for one
  release (A32); the register does not send them.
- Item ids must be UUIDs. The register checks this before sending, because the server answers any
  other id as a malformed body.
- A failed sale shows core's fixed server-error text (a 500 carries no detail to the client).
- A timeout after ringing can leave a sale posted. The design doc asks for a check on today's sales
  first (`GET /pos/sales`, A32), which is not built.
- The receipt view, the sales list, the loyalty lookup and the map and timeline screens are not built.
- The return, exchange and drawer forms' field names and required flags were checked against the
  server's request bodies. Their line lists are raw JSON, so the inner shape is not checked here.
