# Changelog

All notable changes to `tpt-app-erp-core` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- Shell for the module model: the `app::Module` trait, `NavLink` (with `NavLink::new`), `Screen`,
  `Access`, `Update` and the route table. The core applies session, expiry and role guards to every
  module screen and nav link.
- `Msg::Module` carries module messages; the core does not inspect them.
- Session reading from a token: claims only, with expiry and role checks. The token is redacted
  from `Debug` output. Role lists `POSTING_ROLES` and `READING_ROLES`.
- `auth::store::SessionStore`, an in-memory session store, which checks expiry before each call.
- OpenID Connect sign-in with PKCE (`auth::oidc`, `auth::pkce`): the `GET /auth/config` read, the
  authorization redirect, the `state` check on return to `/auth/callback`, and the token exchange.
  Sign-in is off until a build sets `oidc_client_id`.
- `api` module: `ApiClient` over a `Transport` trait, `ApiError` with status mapping, user messages
  and retry rules, and GL request and response types with draft checks that mirror the server.
- `ApiClient::call_session`, which takes the bearer from the session store, refuses a call once the
  token has expired, and signs out and keeps the route on a 401.
- `ApiClient::call_with`, `Method::Put`, and `If-Match` and `ETag` carried through the transport,
  for versioned edits (kit K7).
- `api::browser::FetchTransport`, a browser `fetch` transport on `web-sys` (wasm only), and
  `api::load_into`, which loads a `Resource` through AppFront's `load_async`.
- `api::diagnostics`: a bounded ring of recent API failures (variant and time only), shown at
  `/diagnostics` for signed-in users.
- `kit` module, the shared UI kit (K1 to K10), built as logic and tested on the host: paged and
  sortable listing with virtual-row arithmetic, filter fields read from the server's OpenAPI
  document, the form submit guard, the wire money shapes, the entity picker, the status badge and
  transition table, the 412 conflict view, CSV export and import, and the route link (`links`).
- `lines` module: the shared lines editor model (K9), used by `ar`, `ap` and `proc`.
- `events` module: the admin event view. Reads `GET /admin/events/stream` with `fetch` and shows a
  live feed, labelled as not tenant-isolated.
- `money` module: exact decimal parsing with minor-unit checks, formatting, and a balance check.
- `ui` module with shared pieces such as `alert` and `not_connected`.
- `config` module: `API_BASE`, read from `TPT_API_URL` at build time (default `/api`).
- Browser entry point `app::mount`, for the trunk build.

### Changed
- Public enums and structs are `#[non_exhaustive]` (24 types), so new fields and variants are not
  breaking changes.
- Screens and nav are contributed by a `Module` trait rather than defined in the core.
- Calls in `api` are `async`. The GL calls and the transport trait changed signature for
  `load_async`.
- `api::browser` and the `getrandom` browser feature are compiled only for `wasm32`.

### Fixed
- A 404 without the server envelope is mapped to a network failure, not a not-found error.
- Amount errors are tied to their form fields.
- The dev sign-in is hidden in release builds.

### Known gaps
- The browser `fetch` transport is checked in the parity smoke test, but the nightly end-to-end
  run against a real `erp-server` is not yet in CI.
- `kit::csv` import has no mounted route yet, so its report shape is an assumption until the first
  route uses it.
- No screen sends a versioned edit yet, so the `If-Match` path has no caller in the app.
