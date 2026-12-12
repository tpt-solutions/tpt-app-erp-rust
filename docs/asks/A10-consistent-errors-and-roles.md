# A10: JSON errors and role checks on the OMS checkout, POS sale and TMS score routes

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Checked against source: 2026-12-05
Labels (suggested): api, security, breaking-change

Status: IMPLEMENTED on master in tpt-erp-rust (97dff0a for the OMS, POS and TMS routes; 908d9c6 for the malformed path and query errors). Made directly on master, not filed.

## Problem
Three hand-written routes behave differently from the GL routes and the generated CRUD routes.
A browser client cannot tell a rule failure from a server fault, and any signed-in user can call them.

1. **Plain-text errors, always 500.** `POST /oms/checkout` and `POST /pos/sale` map every error to
   `(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())`. A short-stock or underfunded-tender
   failure looks the same as a crash, and the body is the Rust error's `Display` text. `POST
   /tms/dispatch/score` returns a plain-text 503 for "no plugin loaded", which is reasonable, but
   not in the JSON shape.
2. **No role check.** None of the three handlers reads the `Principal`, so any authenticated
   principal can check out a basket, ring a sale, or score stops. The GL handlers call
   `require_role` in every handler.
3. **Inconsistent with the rest of the API.** GL and the `TptApi` routes return JSON
   `{"error": "<message>"}` with 400, 401, 403, 404, 409, 412 and 422, and send the fixed text
   `internal error` for server faults. A client can map those once.

## Evidence
| Where | What |
|-------|------|
| `examples/oms/src/checkout.rs:230` | `.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))` |
| `examples/pos/src/lib.rs:509` | same pattern |
| `examples/tms/src/lib.rs:131` | `(StatusCode::SERVICE_UNAVAILABLE, "no dispatch plugin loaded".into())` |
| `examples/oms/src/checkout.rs:222`, `examples/pos/src/lib.rs:501`, `examples/tms/src/lib.rs:117` | handlers take `State` and `Json` only; no `Principal` |
| `examples/gl/src/http.rs:65-106` (`GlError`), `:108` (`require_role`) | the GL pattern to copy: an error enum with `IntoResponse`, and `require_role` |
| `crates/tpt-erp-macros/src/tpt_api.rs:160-177` | the CRUD error shape |

## Proposal
1. Give each vertical an error enum with `IntoResponse`, like `GlError`, returning
   `{"error": "<message>"}`. Suggested mapping:

   | Condition | Status |
   |-----------|--------|
   | malformed body, bad number | 400 |
   | no principal | 401 |
   | wrong role | 403 |
   | unknown id | 404 |
   | rule conflict (period closed, plugin not loaded, stock cannot be reserved) | 409 |
   | invalid input (underfunded tender, empty basket) | 422 |
   | anything else | 500 with the fixed text `internal error` |

   Keep 503 for "no dispatch plugin loaded", but send it as JSON.
2. Check roles in each handler. Suggested: checkout and score require an authenticated principal
   (any role) as a minimum, and `pos` sale requires a register role. Role names are a decision for
   the maintainers; this client will read them from the OpenAPI document once A8 lands.
   - OMS checkout: customers may check out, so any authenticated principal, with the order
     recorded against the principal's customer id.
   - POS sale: `cashier`, `shift_lead`, `admin`.
   - TMS score: `dispatcher`, `admin`.
3. Never put backend error text in a response. Map the engine's errors to stable messages that name
   the broken rule, as GL does.
4. Add one test per route for each status above, and a test that a principal without the role gets 403.

## Compatibility
This changes response bodies and adds 401 and 403 responses, so it is a breaking change for any
client that parses plain text or relies on open access. Note it in the CHANGELOG and bump the minor
version (pre-1.0). The reference UIs do not call these routes yet (`examples/README.md`).

## Acceptance
- All three routes return JSON `{"error"}` on every non-2xx.
- A principal without the required role gets 403; no principal gets 401.
- No response body contains text from a Rust error `Display` of an internal type.
- The `erp-server` module comment lists the real roles for each route.
- tpt-app-erp-rust can delete its plain-text workaround (maps 500 to `Internal`).

## Out of scope
New routes (see A31 and A32) and per-route OpenAPI documents (A8).
