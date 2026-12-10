# tpt-app-erp-fsm

Field service module for TPT App ERP: customers, sites, jobs, time, parts and sign-off.

Wave 5, design in [`docs/domains/fsm.md`](../../docs/domains/fsm.md). Built on the declarative
resource module in [`tpt-app-erp-resource`](../tpt-app-erp-resource/): the list, create, detail
and action screens come from the resource descriptions in `src/lib.rs`. The server owns every
value and every rule; the screens repeat only the field checks that need no server data.

> This crate is part of the TPT App ERP workspace and is not published (`publish = false`).

## What is built

- The customer, site, equipment and job records as generic screens. Their fields and job states
  follow the server's request bodies (`examples/fsm/src/routes.rs`), and the job actions (assign,
  transition, time, parts, sign-off, invoice) use the server's field names.
- The day board at `/fsm/schedule` (`src/schedule.rs`). It loads one day's jobs by technician and
  the unassigned jobs, and a dispatcher assigns an unassigned job to a technician id. The server
  refuses a double booking with 409, and its message is shown as sent.

## Gaps

- Timestamps are typed as `YYYY-MM-DDTHH:MM:SS`. A date-and-time input would be friendlier.
- The day board cannot yet pick a technician from a list; the technician is typed as an id.
- The handheld my-jobs list (`/fsm/my-jobs`) and the invoicing queue are not built.
- Field lists follow the design doc's entity sections. Fields the server adds later need a line in
  `src/lib.rs`. Money fields are sent as the server's `{amount, currency}` object (USD). Field names and required flags were checked against the server's request bodies on 2026-12-11.
