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
  and tenders (Cash, Card, GiftCard, StoreCredit) are sent to `POST /pos/sale` as whole units. The
  receipt shows the server's total, subtotal, tax, discount and applied tenders. The screen shows an
  estimate before ringing, but the estimate is a hint: promotions can lower the total below it.

## Gaps

- Cents are refused on the register, as the server's whole-unit contract requires (F9) until A32's
  decimal change.
- A failed sale shows core's fixed server-error text (a 500 carries no detail to the client).
- A timeout after ringing can leave a sale posted. The design doc asks for a check on today's sales
  first (`GET /pos/sales`, A32), which is not built.
- The receipt view, the sales list, the loyalty lookup and the map and timeline screens are not built.
- Field lists for the return, exchange and drawer forms follow the design doc. Only the register was
  checked against the server's request body; the other forms are unverified beyond route presence.
