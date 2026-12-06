# Changelog

All notable changes to `tpt-app-erp-core` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- Shell for the module model: the `app::Module` trait, `NavLink`, `Screen`, `Access`, `Update` and
  the route table. The core applies session, expiry and role guards to every module screen and
  nav link.
- `NavLink::new` constructor. `Msg::Module` carries module messages; the core does not inspect them.
- Session reading from a token: claims only, with expiry and role checks. The token is redacted
  from `Debug` output. Role lists `POSTING_ROLES` and `READING_ROLES`.
- `auth::store::SessionStore`, an in-memory session store.
- `api` module: `ApiClient` over a `Transport` trait, `ApiError` with status mapping, user
  messages and retry rules, and GL request and response types with draft checks that mirror the
  server.
- `api::browser::FetchTransport`, a browser `fetch` transport on `web-sys` (wasm only), and
  `api::load_into`, which loads a `Resource` through AppFront's `load_async`. Not yet run in a
  browser.
- `money` module: exact decimal parsing with minor-unit checks, formatting, and a balance check.
- `ui` module with shared pieces such as `alert` and `not_connected`.
- `config` module: `API_BASE`, read from `TPT_API_URL` at build time.
- Browser entry point `app::mount`, for the trunk build.

### Changed
- Public enums and structs are `#[non_exhaustive]` (24 types), so new fields and variants are not
  breaking changes.
- Screens and nav are contributed by a `Module` trait rather than defined in the core.
- Calls in `api` are `async`; the GL calls and the transport trait changed signature for
  `load_async`.

### Known gaps
- The browser `fetch` transport has not been run against an `erp-server`.
- The bearer token is passed by the caller; `ApiClient` does not read it from `auth::Session` yet.
- The session store does not check expiry before each call yet.
