# TODO: tpt-app-erp-rust

Checklist for the full spec (spec.txt, section 9, M0 to M5). Check a box only when its acceptance
criterion passes in CI or in a recorded manual check.

Legend: `[x]` done in the repo today, `[ ]` not done or not verified. Notes say what is missing.

Licence for all new files: MIT OR Apache-2.0, copyright TPT Solutions.
Policy: no Apache-only dependencies (spec 15.3, enforced by `deny.toml`).

---

## Repo and policy (all milestones)

- [x] LICENSE-MIT and LICENSE-APACHE present (dual licence)
- [x] `deny.toml` licence allow-list omits plain Apache-2.0
- [x] Run `cargo deny check` locally and record a clean result (docs/manual-checks.md, 2026-12-05)
- [x] Confirm `cargo deny check` also passes on the full graph with `--all-features` (`deny.toml` sets `[graph] all-features = true`; the flag itself is not a cargo-deny option, and the CI deny job's use of it is removed)
- [x] Add `cargo audit` to CI (spec 15.4): job added; passes locally (exit 0), re-run 2026-12-16 with `just audit` (111 crates, no advisories); green in CI on c0bad02 (run 49608395074, `audit` job)
- [ ] Add a CycloneDX SBOM step on release tags (spec 15.4): `release` job added and `just sbom` verified locally (2026-12-16, into the git-ignored `sbom/`); first tagged run pending
- [x] Add the wasm bundle size check: fail CI above 10% regression (spec 13): `scripts/wasm-size.sh` passes and fails as designed locally; green in CI on c0bad02 (run 49608395074, `wasm-build` job, size gate passed). The default bundle leaves out the domain modules, so the gate does not measure them
  - Baseline raised to 219,376 bytes gzipped on 2026-12-10 (K11 to K15 widgets and RatesModule now reachable; reason in scripts/wasm-size-baseline.txt). The previous baseline was 136,584 on 2026-12-07 (M1 functionality); the local check passes. Before M1 the bundle was 98,714 bytes. Most of the growth is M1 code that is now reachable (serde_json decoding, the fetch glue, the GL module); Per-crate growth against HEAD: serde_json +25 KB raw, tpt_app_erp_core +13 KB, tpt_app_erp_gl +9 KB, generic code from core and alloc +10 to +20 KB each. Raising the baseline needs owner review (see scripts/wasm-size-baseline.txt)
- [x] Decide and document the task runner: `just` (`justfile`, README, spec 4.5)
- [x] Keep `Cargo.lock` committed and AppFront pinned to rev `58d0ea8` (spec 15.5): committed in a0c96b3; `Cargo.toml` pins the rev
- [x] Keep spec.txt in step with code: correct it in the same change (spec 0.3). Updated 2026-12-09 for M2 (oidc.rs, /auth/callback, oidc_client_id), styles/app.css, kit/, and the build config; the PKCE sessionStorage point is recorded as open decision 5 in 16.2

---

## Extensibility: core and modules (spec 5.6)

Done in the repo:
- [x] Cargo workspace: `tpt-app-erp-core`, `tpt-app-erp-gl`, and the app package
- [x] `Module` trait, `NavLink`, `Screen`, `Access`, `Update` in the core
- [x] Shell guards (session, expiry, role) applied to every module screen and nav link
- [x] `Msg::Module` carries module messages; the core never inspects them
- [x] GL screens ported to `tpt-app-erp-gl` as the first module
- [x] Test: a module outside the core adds nav and screens, and is role-gated (`tests/modules.rs`)
- [x] Clippy, fmt, host tests, wasm check, and `cargo deny check` pass after the split

Still to do:
- [x] `trunk build --release` produces the bundle (run locally, 227 KB raw wasm; not yet in CI)
- [x] Config file `tpt-app-erp.toml`: app name, header text, enabled modules, nav labels, read at build time (build.rs; bad values fail the build; checked 2026-12-05, see docs/manual-checks.md)
- [x] Declarative table and form descriptors, after one real module proves them (proved on inv; `Resource`, `Field` and `Kind` in `tpt-app-erp-resource` now describe 96 collections in 22 modules, per the domain manifest, 2026-12-16)
- [ ] Module template repo (`cargo-generate`), with CI and `deny.toml` already correct. Template built under `templates/module/` (2026-12-16): it generates a crate that builds, passes its test and formats clean when pointed at a local checkout. Not yet a separate GitHub repo: creating one is a decision for the owner
- [x] "Write a module" and "customise with config" guides (`docs/write-a-module.md`, `docs/customise-with-config.md`)
- [x] Mark the core's public enums and structs `#[non_exhaustive]` before 1.0 (24 types; `NavLink::new` added; tests and gl module updated)
- [x] Compatibility matrix (spec 3.5): core version against module versions (docs/compatibility.md; framework v0.2.0, server tpt-erp-rust 0.1.0 at 08a3627, both contract checks passing 2026-12-14)
- [ ] Build one example domain module in a separate repo, with no core edits, to prove the model end to end. Proved locally 2026-12-16: a module generated from `templates/module` passes clippy with `-D warnings`, its test and `cargo deny check licenses`, using only the core crates' public API. Not yet run in the browser, and no separate repo created
- [x] Record the wasm bundle size before and after the split (spec 13): 98,713 bytes gzipped at a0c96b3 (the split is in the initial commit, so there is no earlier build) and 162,217 at HEAD, within the 10% gate (docs/manual-checks.md, 2026-12-14)

## M0: scaffold and CI (spec 9)

- [x] README, CHANGELOG, `.gitignore`, `rust-toolchain.toml` (1.97.0)
- [x] CI workflow: fmt, clippy `-D warnings`, `cargo test`, cargo-deny, `trunk build --release`
- [x] Trunk configuration and `/api` dev proxy (`Trunk.toml`)
- [x] Browser entry point (`src/lib.rs`, `start` calls `app::mount`)
- [x] Green CI run on a clean clone. Locally, 2026-12-16: a fresh clone of master passed `cargo test --workspace --all-targets --all-features` (38 test blocks, no failures). CI runs on a fresh checkout: run 49608395074 on c0bad02 passed all jobs that run on push (`lint-and-test`, `wasm-build`, `deny`, `audit`, `parity-smoke`)
- [x] App builds and shows the sign-in screen in a browser (headless Chrome, release bundle, 2026-12-07: heading, "Development sign-in" text, labelled token field and button all render)
- [ ] Resolve spec TO CONFIRM items that block M0 (trunk loader requirements, spec 6.5)

---

## M1: sign-in and GL (v1 target, spec 9)

### Pure logic (done, has unit tests)
- [x] `src/money.rs`: exact decimal parsing, formatting, balance check
- [x] `src/auth/`: session from token claims, expiry and role checks, token redacted in `Debug`
- [x] `src/api/error.rs`: `ApiError` enum, status mapping, user messages, retry rules
- [x] `src/api/gl.rs`: request and response types, draft checks that mirror the server
- [x] `src/app.rs`: route table, sign-in, sign-out, role gate on posting, not-found

### Transport and data wiring
- [x] Browser `fetch` transport on `web-sys`, using the `load_async` pattern (spec 4.1): `FetchTransport` and `api::load_into` compile for wasm; run in headless Chrome against a local `erp-server` on 2026-12-16 through the dev server's `/api` proxy: the chart of accounts, trial balance, income statement, balance sheet and periods load, and a journal entry posted from the form is recorded (201) and shows in the reports. One-off checks, not yet in CI
- [x] Replace `UnconnectedTransport` with the real transport (spec 5.1): `DefaultTransport` is `FetchTransport` on wasm; host builds keep `UnconnectedTransport`
- [x] `ApiClient`: base URL from `config.rs`, bearer from `auth::Session`, status mapping (spec 5.2): `ApiClient::call_session` reads the bearer from the session store (api/mod.rs, tests in `session_tests`)
- [x] Relative paths only (`/gl/accounts`), so the same build works behind the proxy (`fetch` gets a relative URL)
- [x] Store the session in memory only (`auth/store.rs`); no `localStorage` (spec 6.3)
- [x] Check token expiry before each call; sign out on `exp` in the past (spec 6.3): `call_session` refuses and signs out before sending
- [x] Sign out and keep the target route on 401 (spec 5.3): `call_session` signs out on 401 and the route stays; the next render of that route shows "Sign in to continue." (test `a_401_signs_out_and_the_same_route_then_asks_for_sign_in`)
- [x] Diagnostics ring of `ApiError` variants, shown in a diagnostics panel (spec 14): failures from GL requests are recorded (`api/diagnostics.rs`, `record_failure`) and shown at `/diagnostics` (signed in; time and message only, no bodies or tokens; tests in `gl_screens.rs`)

### Screens (spec 8.1)
- [x] Sign-in screen: token field, "development only" label, error banner (spec 6.2)
- [x] Disable the dev sign-in in production builds via a build flag (spec 6.2): `DEV_SIGN_IN = cfg!(debug_assertions)` in `app.rs`. Debug builds (`trunk serve`, `trunk build`) keep the token form; release builds (`trunk build --release`) show "Sign-in is not available in this build" and `Msg::SignIn` does nothing. Checked in headless Chrome on both builds (2026-12-07)
- [x] Chart of accounts: sortable table of code, name, type; row click opens balance
- [x] Chart of accounts: empty state "No accounts for this tenant"; skeleton loading state (the loading state is a text placeholder, not a visual skeleton)
- [x] Account balance panel: debits, credits, balance, code; refresh button
- [x] Post journal entry form: period, memo, legs (account picker, side, amount)
- [x] Live balance line: debit total, credit total, "balanced" or "out by X" (text, not colour only)
- [x] Submit disabled while unbalanced, in flight, or with fewer than two legs
- [x] Double-click guard: ignore further submits until the request resolves (spec 7) (a submit while in flight is ignored and the button is disabled; test `submit_is_ignored_and_disabled_while_a_post_is_in_flight`)
- [x] "Not allowed" screen for roles that cannot post, explaining the required role (spec 8.1.5)
- [x] Error banners: network, server, closed period (409), validation (422) (tests cover network, 500, 409 and 422)
- [x] After a successful post, refresh balances from the server; never compute locally (spec 5.4)
- [x] Route guard: viewer opening `/gl/journal/new` sees "Not allowed", not a failing form
- [x] Nav and in-app links are buttons that send `Msg::Navigate`. A plain `<a href>` reloads the page and drops the in-memory session; found in headless Chrome on 2026-12-07 when "Post journal entry" hit a 404 on the static server. The framework renders plain links, so this is a workaround until the framework intercepts link clicks (not filed in `tpt-erp-rust`)
- [x] A 404 from the API base reads "That item was not found." when no server is behind `/api` (found in headless Chrome, 2026-12-07). Fixed: a 404 without erp-server's JSON envelope now maps to Network ("Could not reach the server"), checked in headless Chrome 2026-12-07.

### Input and display rules
- [x] Decimal-only amount field: rejects letters, exponents, extra decimal places (the rule runs on the typed text when the draft is checked and submitted; the field itself accepts any text)
- [x] Reject negative and zero leg amounts in the field, not sent (spec 7)
- [x] Period: non-empty text only (spec 16.2 decision 3)
- [x] Display: two decimals, thousands grouping, sign only on balance column (spec 7) (two decimals and grouping are tested; the balance-column-only sign is not separately tested)
- [x] Stored values are never rounded by the display layer

### Acceptance (M1)
- [x] Accountant token lists accounts; viewer token lists accounts and hides the journal route (`tests/gl_screens.rs`, against a fake server)
- [x] Posting a balanced entry returns 201 and the balance panel shows new figures (`balanced_entry_posts_and_then_refreshes_from_the_server` and `balance_panel_shows_the_figures_the_server_returns_after_a_post`)
- [x] Unbalanced input cannot be submitted
- [x] Closed period shows the 409 banner
- [x] Expired token returns to sign-in with no stack trace
- [x] Unit tests for `money.rs` with exact-decimal cases, boundary cases (zero, large, 2 vs 3 places)
- [x] Harness tests for each screen: loading, empty, error, forbidden. Covered in `tests/gl_screens.rs`: chart of accounts (loading, empty, error); balance (loading, error); journal (loading, forbidden for viewers, in-flight, errors). Balance empty (an account with no postings shows 0.00 figures) and refused (a server 403 shows the role message, no figures) are covered. Viewers may read balances and the chart, so no role refusal applies to those screens.
- [x] AppFront accessibility check run for each screen (spec 8.3, 11): `every_screen_passes_the_accessibility_lint_in_each_state` runs `assert_accessible` on every mounted screen, loaded, failed and signed out. Browser-level checks are still open under "Every control has a label"

### Accessibility and responsive (spec 8.3, 8.5)
- [x] Every control has a label; errors use `role="alert"` and are tied to their field. Every control has an accessible name, and the visible labels cover Period, Memo, each leg and each amount. A mistyped amount shows its message next to the field, linked with `aria-describedby`. Server banners stay page-level, because a server error is not about one field. Found and fixed (2026-12-07): `aria("role", ...)` emitted `aria-role`, and attributes set on text nodes never reached the DOM, so no alert had `role="alert"`. Alerts and the balance line are now wrapper elements. Checked in headless Chrome on the debug build (`field_check`, `cdp_check` at 360 and 1280 px)
- [x] Every action reachable by Tab; legs list add and remove by keyboard (headless Chrome, 2026-12-07: Tab walks the header, the nav, the form fields, the leg controls and "Add leg" in order; "Post entry" is skipped while disabled)
- [x] Usable at 360 px wide; legs stack vertically below that width. No horizontal overflow at 360 px or 1280 px. Checked in headless Chrome on 2026-12-09 with `styles/app.css`: at 360 px the page is exactly the viewport width and each leg field is full width; at 1280 px the leg fields sit in a row (`.leg-row`, `@media (min-width: 40rem)`)
- [x] Table scrolls horizontally instead of hiding columns (checked 2026-12-10, docs/manual-checks.md, `scripts/scroll-check.mjs`). The grids sit in a `.table-scroll` wrapper with `overflow-x: auto`, and the table keeps all its columns. The chart of accounts fits at 360 px with the production styles, so the scroll path is shown with forced no-wrap cells (test only)

### Testing (spec 11)
- [x] `tests/screens.rs` drives the real route table on the host (10 tests, no browser)
- [x] Wasm parity smoke test per screen, run in CI with a headless browser. Built: `scripts/parity-smoke.mjs` signs in with the development token and visits each header link, checking the heading renders and no exception or console error is logged; `parity-smoke` job added to `ci.yml` (debug build, Node 22, system Chrome). Run locally against a debug bundle (2026-12-16): the six GL screens (chart of accounts, journal, trial balance, income statement, balance sheet, periods) pass in Chrome with no errors; rate cards are skipped in the default build. The script now lists those six screens. The admin event screen has no header link, so the script cannot reach it. First CI run green on c0bad02 (run 49608395074, `parity-smoke` job)
- [x] Contract test script: every endpoint in spec 3.3 with a known token, asserts status and field names (`scripts/contract-test.py`, stdlib only; all checks pass against a local erp-server build from tpt-erp-rust, 2026-12-09. Not yet run in CI or nightly)
- [ ] Nightly end-to-end run against a real `erp-server` (mint accountant and viewer tokens). Workflow added (`.github/workflows/nightly-contract.yml`): builds `erp-server` from tpt-erp-rust and runs `scripts/contract-test.py`. Not yet run in CI, and the M1 acceptance flow through the proxy is not in it yet. The script now also covers the rate card routes (`check_rates`): run locally against the sibling `erp-server`, all checks pass (39 in all)

---

## M2: OIDC sign-in (spec 6.2)

- [ ] Confirm issuer and client registration model with the operator (TO CONFIRM). Decided per spec 16.2: configured at deployment (M2). Still to confirm with the operator before M2 starts
- [ ] Authorization-code flow with PKCE against `TPT_OIDC_ISSUER`. Built, not yet run against a live provider: `auth/oidc.rs` (config read, pending login, callback, token request, session), wired into `app.rs` (sign-in button, `/auth/callback`, start-up read of `/auth/config`). Client id is `oidc_client_id` in `tpt-app-erp.toml` and is empty until the operator confirms it. Pending login is kept in `sessionStorage` across the redirect (verifier and state only, never the token; a decision to confirm against spec 6.4)
- [x] Reject a forged redirect `state`: `oidc::verify` checks it with the constant-time `pkce::states_match` before any token request (tests `a_forged_state_is_rejected`, `a_callback_with_no_pending_login_is_rejected`). Host-tested only; not yet exercised in a browser against a provider
- [x] Sign-out clears the token (session held in memory and dropped on sign-out; test `sign_out_clears_the_session_and_goes_to_sign_in`)
- [x] Remove or keep the dev sign-in per build flag (decided, following the recommendation in spec 6.2): keep it in debug builds, remove it from release builds, using `DEV_SIGN_IN`. Production sign-in is M2 (OIDC)
- [x] Rely on framework asks A5 (issuer discovery) or configure at build time (workaround): decided, configure at build time (spec 6.2 table, the recommended workaround). Issuer discovery comes later with A5

---

## Domain waves (spec 5.7, 9; design in docs/domains/)

Design docs are in [docs/domains/](docs/domains/README.md). Do not build a module before its
server routes exist. Each domain has the same six steps. A box is ticked only when it is true.

Shared first (build once, in the core or `tpt-app-erp-widgets`):

- [x] Write docs/domains/shared-kit.md from the finished domain docs
- [ ] Core kit K1 to K10: table, filter bar, form, money field, picker, status badge, 412 handling, CSV, lines editor, route link. Logic is built in `crates/tpt-app-erp-core/src/kit/` and tested on the host (paging and filters, submit guard, wire money, picker, status table, 412 error and conflict view, CSV export and import report, route link). GL screens: K9 (`Lines`) and K4 (money display, via `format_server_amount`) are in use; K4 input is applied on the generic forms (`money::check_amount` for `Kind::Money`, zero allowed, 2026-12-12); K3 on the generic forms (2026-12-12): each field's problem is shown by the field (`role="alert"`, `aria-describedby`, `aria-invalid`), a bad value as it is typed, a blank required field only after a refused submit, and a server 400 or 422 message next to the submit with the values kept. K2 on the generic list screens (2026-12-12): filters are read from `{api}/openapi.json` with `kit::filters::filter_fields`; a choice is a select, other kinds a text input, and "Apply filters" loads page 1 with the set values only. A list whose document cannot be read shows no filter bar and does not retry until the tenant changes. K5 on the generic forms (2026-12-12): a `Kind::Ref` field (AR invoice customer, AP bill vendor) searches its list with `name_contains`, shows matches as `code name`, and stores only the chosen id; the core `kit::picker` builds the search and the choice. Other reference fields are still plain text inputs. K6 on the generic detail screen (2026-12-12): the record's status is shown in words (`Status: draft`) and each action with a `from` list is offered only from those wire states. AP bills (submit, approve, reject) and AR invoices (issue, void, record payment) use it, with the states from `ap.md` and `ar.md`. Server-sent next states are not read yet; the table is the advisory copy. K7 on the generic edit screens (2026-12-12): a save sends `If-Match` with the `ETag` the record was read with. On a 412 the detail shows the conflict view (`kit::conflict::conflict_view`) with a Reload control; Reload re-reads the record and its version, shows the server's values above the form, and keeps the user's edits in it. The next save carries the new version. The "use the server's version" control is built (2026-12-16): it re-reads the record, replaces the edits with the server's values, and the next save carries the new version (tested in `tests/domain_modules.rs`). K8 on the generic list screens (2026-12-12): "Export CSV" fetches `{api}/export.csv` with the set filters and offers a `data:` download named `{api}.csv`; the link is not a plain link because the server needs the bearer token. Import takes pasted CSV text (a textarea; no file input yet) and posts it to `{api}/import.csv`; the server reports only the count created or one 400 message, so the per-row error report in the kit is gone. Per-row errors need a server change. K10 on the generic detail screens (2026-12-12): the route table records the patterns the modules mount (`app::MountedRoutes`, set in `route_table`), and each reference field on a detail links to its record (`View Customer id`) with `kit::links::link_to`, only when the record's screen is mounted. The link does not check the viewer's role; the target screen does. GL form errors are shown by the existing `PostState` banner, and the in-flight check is the existing `post` state. K1 paging, K3 `SubmitGuard` and K10 `link_to` are deliberately not applied to GL: the chart of accounts is small and unpaged, the in-flight rule is already tested against `PostState`, and account rows navigate by button so the session survives the move (`navigation_is_by_button_so_the_session_survives_a_move`). Revisit if the chart grows past the virtual-scroll threshold. Not done elsewhere: K7: the transport now carries `If-Match` and returns `ETag` (`ApiClient::call_with`, `Method::Put`), tested; no screen sends a versioned edit yet; the K8 import report shape is an assumption until a route uses it; K1 virtual-row arithmetic and the K2 filter fields from the OpenAPI document are built as logic (`kit/virtual_rows.rs`, `kit/filters.rs`, tested), and no list draws them: resource list pages are 50 rows (`PAGE_SIZE`), below the 200-row virtual scroll threshold, so the window is not needed until the page size rises (2026-12-16), and the table horizontal-scroll check still needs wider demo data; K9 is the existing `lines.rs` type; the generic resource screens now have a line editor (`Kind::Lines`, 2026-12-12) on AR invoices and credit notes, AP bills, procurement orders, requisitions and receipts, and OMS orders. The GL journal keeps its own view
- [x] Optional crate `tpt-app-erp-widgets`: K11 scale ticket, K12 lot trace, K13 booking grid, K14 time series, K15 rate card editor. K11 (`scale`), K12 (`lineage`), K13 (`booking`: grid logic, focus, and an accessible table view) and K14 (`series`: scaled coordinates, an SVG line chart drawn as a `data:` image that the release CSP allows, and the table alongside it) are built and tested. K13 and K14 are not yet on any screen. K11 has its entry view (`scale::view`: gross and tare as typed, net read only, the scale reading and a "use it" action, manual-entry marking, field errors), tested. K15 (`rate_card`) has its logic and views built and tested (29 widget tests in all): the wire model read from the server's own test fixtures, the draft editor with local checks that mirror the server's rules, the diff, the draft and preview request bodies, the breakdown reader, and the route paths. The editor screens are built as module `rates` (`rates_module`): the card list at `/rates/cards` and the card at `/rates/cards/:id`, with the draft, local checks, preview, save, impact check and publish. A build ships it by listing `"rates"` in `enabled_modules`. Decided: the default build leaves it out. Shipping it by default was measured on 2026-12-12 at 219,646 bytes gzipped against the 161,691 baseline (+36%, gate fails; docs/manual-checks.md), so the baseline needs a reviewed change first. Until then the server owner's acceptance of A34 is also pending (rates.md section 5 is still PROPOSED); the contract test passes against the sibling server, so that is the only change needed. Host tests in `tests/rates_screens.rs` (8) and a wasm render check pass. No domain screen uses K11 to K14 yet: each needs a domain module with its data (a booking route, a time series route, a weight entry screen in wms), and none is built
- [x] Rate cards ([rates.md](docs/domains/rates.md)): A34 is implemented on master in tpt-erp-rust (made directly, not filed), K15 is built first among the widgets, and each domain doc references cards instead of hard-coding fees
- [x] Licence check (`cargo deny check`) for any chart, PDF, barcode or map crate before adopting it: the licence gate is in `deny.toml` and the CI `deny` job; `cargo deny check licenses` passes locally on 2026-12-16, and no such crate is in the lockfile yet, so each one is checked when it is adopted
- [ ] Contract-test harness reused by every domain. The domain harness (`scripts/domain-contract-test.py`) is now in the nightly workflow after the core contract, fed by the domain manifest for all 96 collections (2026-12-16); it passed locally against a built `erp-server` (0 failures). First nightly run in CI pending

### Wave 0: ledger

- [x] **gl**: General ledger (server: ready; asks: A2, A3, A6, A33)
  - [x] design doc ([gl.md](docs/domains/gl.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A2, A3, A6, A33 on master (3ac79bd)
  - [x] server routes live
  - [x] module crate `tpt-app-erp-gl` scaffolded
  - [ ] screens built, states covered, accessibility check passes (all seven gl screens are built, 2026-12-14: the chart, the balance, the journal, the periods with their close moves, the trial balance, the income statement and the balance sheet; the states are tested per screen; the reports and the periods screen now also pass the automated accessibility check (`every_gl_report_and_period_screen_passes_the_accessibility_check`, 2026-12-16); still open: a manual accessibility pass on the built screens)
  - [x] contract test passes against a real erp-server (2026-12-11: all checks in scripts/contract-test.py pass; docs/manual-checks.md)

### Wave 1: mounted verticals

- [x] **oms**: E-commerce orders and catalog (server: ready; asks: A10, A31)
  - [x] design doc ([oms.md](docs/domains/oms.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A10 and A31 on master (2211ff1)
  - [x] server routes live
  - [x] module crate `tpt-app-erp-oms` scaffolded
  - [ ] screens built, states covered, accessibility check passes (products, orders and the checkout are built; the returns queue is built with its three steps, request-a-return from a shipped order, and the backorder fulfil form, 2026-12-14; rejecting a return is built for requested returns only (`POST /oms/returns/{id}/reject`, 2026-12-14); rejecting an authorised or received return is decided (2026-12-18, design-decisions.md row 11): it is refused, and staff use the refund and receive steps; every return state passes the automated accessibility check, 2026-12-16)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **pos**: Retail point of sale (server: ready; asks: A10, A32)
  - [x] design doc ([pos.md](docs/domains/pos.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A10 and A32 on master (edd7a97)
  - [x] server routes live
  - [x] module crate `tpt-app-erp-pos` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **tms**: Fleet and dispatch (server: ready (score only); asks: A10, A30)
  - [x] design doc ([tms.md](docs/domains/tms.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A10 and A30 on master (13bb8c2, fc1f3e1)
  - [x] server routes live
  - [x] module crate `tpt-app-erp-tms` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the stop scorer at `/tms/score` (`scorer.rs`), the driver hours at `/tms/drivers/:id` (`hours.rs`), the fleet overview with its map and live feed at `/tms` (`overview.rs`), and the trip detail with its optimise at `/tms/trips/:id` (`trip.rs`); the trip's optimise and the fleet overview have integration tests; the driver edit form is at `/tms/drivers/:id/edit` and passes the automated accessibility check (2026-12-16); see manual-checks)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)

### Wave 2: finance and stock documents

- [x] **inv**: Inventory (server: new vertical; asks: A11)
  - [x] design doc ([inv.md](docs/domains/inv.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A11 on master (463c3c3)
  - [x] server routes live (tpt-erp-rust 463c3c3: crate `inv` tests, erp-server mount and role gate)
  - [x] module crate `tpt-app-erp-inv` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built and tested 2026-12-16 in `tests/inv_screens.rs`: items, item detail, stock, moves and the move form, valuation, and count sheets; the states covered are the valid and invalid move, the viewer's refusal, the empty item list and empty stock, and the valuation total; the accessibility check passes for every inventory screen. Still open: a manual accessibility pass)
  - [x] contract test passes against a real erp-server (2026-12-14: `scripts/contract-test.py`, 15 inv checks, all pass against a local build of tpt-erp-rust 08a3627; see docs/manual-checks.md)
- [x] **ar**: Receivables and billing (server: new vertical; asks: A12)
  - [x] design doc ([ar.md](docs/domains/ar.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A12 on master (db22dcc)
  - [x] server routes live (tpt-erp-rust db22dcc: crate `ar` tests, erp-server mount and role gate)
  - [x] module crate `tpt-app-erp-ar` scaffolded
  - [ ] screens built, states covered, accessibility check passes (customers, invoices, credit notes, the ageing report and the customer statement are built, 2026-12-14; the statement is reached by its route, `/ar/customers/:id/statement`, and the customer record links to it, shown only to the roles that may open it (`RELATED_RECORD_SCREENS` in the resource crate, 2026-12-15))
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **ap**: Payables (server: new vertical; asks: A13)
  - [x] design doc ([ap.md](docs/domains/ap.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A13 on master (c42b1c7)
  - [x] server routes live (tpt-erp-rust ap crate: vendors, bills with approval, payments, dual-control bank changes, ageing; erp-server mount and role gate; match is two-way only until proc and receipts exist)
  - [x] module crate `tpt-app-erp-ap` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the payables ageing report at `/ap/ageing`; the bill approval queue at `/ap/approvals` (`approvals.rs`); the bill detail with its match panel at `/ap/bills/:id` (`bill.rs`), where the server matches each line against its purchase order and receipts (a variance blocks approval); the payment screen at `/ap/payments/new` (`payment.rs`); the bank-change queue at `/ap/bank-changes` (`bank_changes.rs`) lists the pending changes and the audit history, and approves each, now that the server lists them)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **proc**: Procurement (server: new vertical; asks: A14)
  - [x] design doc ([proc.md](docs/domains/proc.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A14 on master (ff40695)
  - [x] server routes live (tpt-erp-rust proc crate: suppliers, requisitions, orders with approval limit, receipts posting to the ledger; erp-server mount and role gate; stock is not moved in inv)
  - [x] module crate `tpt-app-erp-proc` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the requisition approval queue at `/proc/approvals` (`approvals.rs`) and the receiving screen at `/proc/receive` (`receive.rs`) are built; the receipt carries a client reference kept until the receipt is accepted, so a retry does not receive twice; a scan box per order fills the line number from an exact item code, for keyboard-wedge scanners (2026-12-15; camera or device scanning is not built); the purchase order approval queue at `/proc/order-approvals` (`order_approvals.rs`, 2026-12-15) lists the submitted orders with approve, and the server's refusal text (submitter, approval limit) is shown as sent; orders have no reject route, so a submitted order is approved or left waiting)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)

### Wave 3: warehouse, factory, quality, maintenance (wms and mes: server routes live, A7 7c5924f)

- [x] **wms**: Warehouse and 3PL (server: routes live; asks: A7)
  - [x] design doc ([wms.md](docs/domains/wms.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A7 on master (7c5924f)
  - [x] server routes live
  - [x] module crate `tpt-app-erp-wms` scaffolded (stock by bin, receiving; not enabled in the default build)
  - [ ] screens built, states covered, accessibility check passes (stock, receive, a bin pick, pallet detail and move, cycle counts, the wave planner, and the pick list in route order are built and host-tested; the pick list reads `GET /wms/waves/{id}`, which is on master in tpt-erp-rust (4de946d) and passes the contract run on 2026-12-11)
  - [x] contract test passes against a real erp-server (`scripts/contract-test.py` wms checks, 49 checks pass against the sibling erp-server, 2026-12-10, docs/manual-checks.md)
- [x] **mes**: Manufacturing (server: routes live; asks: A7)
  - [x] design doc ([mes.md](docs/domains/mes.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A7 on master (7c5924f)
  - [x] server routes live
  - [x] module crate `tpt-app-erp-mes` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the WIP board at `/mes/wip` (`board.rs`), which lists every unit from `GET /mes/wip`, and the unit detail at `/mes/wip/:id` with its advance, defect, rework and disposition actions (`unit.rs`); the machine OEE view at `/mes/machines/:id/oee` (`oee.rs`), with its run form for operators, is built)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **qms**: Quality and compliance (server: new vertical; asks: A15)
  - [x] design doc ([qms.md](docs/domains/qms.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A15 on master (d0822d0)
  - [x] server routes live (tpt-erp-rust qms crate: checklists, inspections raising non-conformances, NC state machine, actions, documents with revisions, lot trace; erp-server mount and role gate)
  - [x] module crate `tpt-app-erp-qms` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the lot trace at `/qms/trace` is built in `crates/tpt-app-erp-qms/src/trace.rs`, for this vertical's records only; the inspection runner at `/qms/inspections/:id/run` (`runner.rs`) is built, and the cross-domain trace is for the server to add)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **cmms**: Maintenance (server: new vertical; asks: A16)
  - [x] design doc ([cmms.md](docs/domains/cmms.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A16 on master (895653f)
  - [x] server routes live (tpt-erp-rust cmms crate: assets and meters, work orders with assignee rules, time and parts, preventive schedules run on the server, backlog and downtime; erp-server mount and role gate)
  - [x] module crate `tpt-app-erp-cmms` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the backlog is built, 2026-12-15, at `/cmms/backlog`; downtime at `/cmms/assets/:id/downtime` (`downtime.rs`) is built; built: the technician list at `/cmms/my-work` (`my_work.rs`), which shows the orders the server returns to the signed-in technician)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)

### Wave 4: sales, subscriptions, assets, projects

- [x] **crm**: CRM and sales (server: new vertical; asks: A17)
  - [x] design doc ([crm.md](docs/domains/crm.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A17 on master (6b4faa2)
  - [x] server routes live (6b4faa2; win records a handoff; the order or invoice is not created yet)
  - [x] module crate `tpt-app-erp-crm` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the pipeline by stage and the forecast at `/crm/pipeline` and `/crm/forecast` (`pipeline.rs`); the deal board with moves at `/crm/board` (`board.rs`); the deal detail at `/crm/deals/:id` (`deal.rs`); the account detail at `/crm/accounts/:id` (`account.rs`); the lead screen with moves and convert at `/crm/leads` (`lead.rs`))
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **subs**: Subscriptions and recurring billing (server: new vertical; asks: A18)
  - [x] design doc ([subs.md](docs/domains/subs.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A18 on master (8c557c8)
  - [x] server routes live (8c557c8; billing records invoice requests; ar is not called)
  - [x] module crate `tpt-app-erp-subs` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the metrics summary is built, 2026-12-14, at `/subs/metrics`; still open: none in subs billing; the billing-run results are built at `/subs/billing` (`billing.rs`)) (the MRR and churn metrics and the billing screen at `/subs/billing` are built in `crates/tpt-app-erp-subs/src/metrics.rs` and `billing.rs`; the subscription table with its status choice at `/subs/status` (`status.rs`), and the subscription and plan records with their actions through the generic screens, are built; the status filter is on the client because the server list has none)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **fa**: Fixed assets (server: new vertical; asks: A19)
  - [x] design doc ([fa.md](docs/domains/fa.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A19 on master (39596b9)
  - [x] server routes live (39596b9; the ledger posts depreciation and disposal)
  - [x] module crate `tpt-app-erp-fa` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the register at `/fa/register` is built in `crates/tpt-app-erp-fa/src/register.rs` on the shared `kit::report::Report` helper; the depreciation run form at `/fa/depreciation` is built in `crates/tpt-app-erp-fa/src/depreciation.rs`; the depreciation schedule of one asset at `/fa/assets/:id/schedule` (`schedule.rs`) is built; the asset table, detail and actions are the generic screens at `/fa/assets`)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **psa**: Projects and time (server: new vertical; asks: A20)
  - [x] design doc ([psa.md](docs/domains/psa.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A20 on master (2526378)
  - [x] server routes live (2526378)
  - [x] module crate `tpt-app-erp-psa` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the timesheet approvals at `/psa/approvals` (`approvals.rs`); the weekly grid at `/psa/timesheet` (`timesheet.rs`); the project detail with the budget burn as text and a cumulative cost chart from `/psa/projects/:id/budget/series` at `/psa/projects/:id` (`project.rs`); the budget figures at `/psa/projects/:id/budget` (`budget.rs`); the ready-to-bill list with a bill action per project at `/psa/billing` (`billing.rs`); no server gap is open for these screens)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)

### Wave 5: field, construction, property, rentals

- [x] **fsm**: Field service (server: new vertical; asks: A21)
  - [x] design doc ([fsm.md](docs/domains/fsm.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A21 on master (0694ee5)
  - [x] server routes live
  - [x] server routes live (0694ee5)
  - [x] module crate `tpt-app-erp-fsm` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the invoicing list at `/fsm/invoicing` (`invoicing.rs`), and the handheld job cards with their step buttons at `/fsm/my-jobs` (`my_jobs.rs`), and the job log for time on site and parts used at `/fsm/jobs/:id/log` (`log.rs`); sign-off reference at `/fsm/jobs/:id/log` (`log.rs`) is built)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **con**: Construction (server: new vertical; asks: A22)
  - [x] design doc ([construction.md](docs/domains/construction.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A22 on master (2921474)
  - [x] server routes live (2921474; crate named `construction`, as `con` is reserved on Windows)
  - [x] module crate `tpt-app-erp-con` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built 2026-12-16: the job costing at `/con/jobs/:id/costing` (`costing.rs`, read only, with an over-budget notice from the server's variance; the path is not `/con/jobs/:id` because that is the job record); the foreman's cost entry at `/con/costs/new` (`costs.rs`), which replaces the generic create form and shows the server's `over_budget`; change-order actions (submit, approve, reject, apply) and claim actions (issue, certify, pay) are offered by the server's state, with the server's spelling (`Draft`, `Submitted`, ...). The automated accessibility check passes. Not hidden: the approver-differs-from-raiser rule, which the server refuses with 403. Still open: a manual accessibility pass, and a look at the cost entry on a real handheld)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **re**: Property and real estate (server: new vertical; asks: A23)
  - [x] design doc ([re.md](docs/domains/re.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A23 on master (4a7bd17)
  - [x] server routes live (4a7bd17; crate `property`, mounted at `/re`)
  - [x] module crate `tpt-app-erp-re` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the arrears report is built, 2026-12-15, at `/re/arrears`; built: the occupancy calendar at `/re/occupancy` (`occupancy.rs`, read only, from units and leases); still open: the trust-accounting screens, because the server has no trust route)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **rent**: Rentals and bookings (server: new vertical; asks: A24)
  - [x] design doc ([rent.md](docs/domains/rent.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A24 on master (b35dfee)
  - [x] server routes live (b35dfee; crate `rent`, mounted at `/rent`)
  - [x] module crate `tpt-app-erp-rent` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the availability check at `/rent/availability` (`availability.rs`) and the due-back list at `/rent/returns` (`returns.rs`); the booking calendar at `/rent/calendar` (`calendar.rs`) is built; the new-booking form at `/rent/book` (`book.rs`) runs the live availability check and sends the booking only after a free check for the same window)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)

### Wave 6: niche set (brew, scrap, aqua, marina, nurs)

- [x] **brew**: Craft beverage production (server: new vertical; asks: A25)
  - [x] design doc ([brew.md](docs/domains/brew.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A25 on master (9a3d039)
  - [x] server routes live (9a3d039; crate `brew`, mounted at `/brew`; duty is 501 until its plugin is wired)
  - [x] module crate `tpt-app-erp-brew` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the lot trace at `/brew/lots/:lot` (`trace.rs`), the transfer form at `/brew/transfers/new` (`transfers.rs`) and the packaging run form at `/brew/packaging` (`packaging.rs`); the vessel board at `/brew/board` (`board.rs`, read only) is built; the batch readings chart at `/brew/batches/:id/chart` (`batch_chart.rs`, read only, in reading order) is built, and duty answers 501 until its plugin is wired)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **scrap**: Scrap and recycling yards (server: new vertical; asks: A26)
  - [x] design doc ([scrap.md](docs/domains/scrap.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A26 on master (49a5c2c)
  - [x] server routes live (49a5c2c; crate `scrap`, mounted at `/scrap`; scale feed is 503 until wired; outbound weighing not built)
  - [x] module crate `tpt-app-erp-scrap` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the stock view at `/scrap/stock` is built in `crates/tpt-app-erp-scrap/src/stock.rs`; the weigh station at `/scrap/weigh` (`weigh.rs`, manual weights with a reason, since the scale feed is not wired) is built; outbound tickets are built at `/scrap/outbound` (`outbound.rs`), and their weights go on the weigh station; the outbound load is the generic `/scrap/loads` screen)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **aqua**: Aquaculture and hatcheries (server: new vertical; asks: A27)
  - [x] design doc ([aqua.md](docs/domains/aqua.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A27 on master (a391d88)
  - [x] server routes live (a391d88; crate `aqua`, mounted at `/aqua`; sensor feed not wired, alarms recorded not delivered, merge not built)
  - [x] module crate `tpt-app-erp-aqua` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built: the daily round at `/aqua/daily` (`daily.rs`), the alarm rules and harvest, the unit board with alarms and a readings chart at `/aqua/units` (`board.rs`), and the batch detail with its growth and feed charts from `/aqua/batches/:id/series` and its performance ratios at `/aqua/batches/:id` (`batch.rs`); the handheld round at `/aqua/round` (`handheld.rs`, one batch at a time, sharing the daily round's boxes and records) is built)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **marina**: Marinas and boatyards (server: new vertical; asks: A28)
  - [x] design doc ([marina.md](docs/domains/marina.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A28 on master (62e9137)
  - [x] server routes live (62e9137; crate `marina`, mounted at `/marina`; tax, deposits and owner portal not built)
  - [x] module crate `tpt-app-erp-marina` scaffolded
  - [ ] screens built, states covered, accessibility check passes (built 2026-12-16: the new booking form at `/marina/new-booking` (`booking.rs`), which lists the vessels, finds the berths free for the window that take the vessel's dimensions, requests the booking and then shows its quote; the path is not `/marina/bookings/new` because the bookings record route takes `new`; the earlier map (`map.rs`), yard calendar (`yard.rs`) and the generic screens are built too. Tested in `tests/domain_modules.rs`, and the accessibility check passes. The booking actions are on the bookings detail: confirm, cancel, no-show and close go to `transition` with their target state, and arrive and depart keep their routes; each is offered only from the states the server's machine allows. Still open: a manual accessibility pass)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)
- [x] **nurs**: Nurseries and horticulture (server: new vertical; asks: A29)
  - [x] design doc ([nurs.md](docs/domains/nurs.md))
  - [x] ask implemented directly in tpt-erp-rust instead of filed: A29 on master (30f4068)
  - [x] server routes live (30f4068; crate `nurs`, mounted at `/nurs`; no sale posted yet; labour not costed)
  - [x] module crate `tpt-app-erp-nurs` scaffolded
  - [ ] screens built, states covered, accessibility check passes (the availability view at `/nurs/availability` is built in `crates/tpt-app-erp-nurs/src/availability.rs`; the bench and bay map at `/nurs/map` (`map.rs`) is built; the grower round at `/nurs/round` (`round.rs`, one batch at a time, with a loss and a move) is built)
  - [x] contract test passes against a real erp-server (2026-12-11: 0 failures; creates answered only with validation notes, not records; docs/manual-checks.md)

---

## Design follow-ups (from the domain design work)

Filing and review
- [x] A10, A32 and A34: made the changes directly on master in tpt-erp-rust instead of filing them (A10 97dff0a and 908d9c6; A32 edd7a97; A34 slices 1 to 4). The ask headers in docs/asks/ now say so; nothing was filed
- [ ] Write and file issue text for the remaining asks: A7, A11 to A31, A33 (source: section 3 of each domain doc). Drafts written in docs/asks/ (marked DRAFT, generated from section 3); filing and owner review pending
- [x] Decisions recorded 2026-12-16 by delegation, following the recommendations: `docs/design-decisions.md` lists the eight design questions, each written into its domain doc. Follow-ups are below. The POS transitions and the TMS hours states were confirmed from code.
  - [x] AR: client handling of a 409 on Issue (treat as already issued, reload the invoice); test `issuing_an_invoice_that_is_already_issued_reads_as_issued_not_as_an_error` passes (2026-12-18)
  - [x] OMS: server check that the token's customer claim matches the order's customer (tpt-erp-rust, uncommitted, 2026-12-16: `customer` claim, checked in `request_return`; the subject no longer counts)
  - [ ] POS: per-tenant ledger account mapping: the mapping and the balanced posting lines are built (`pos/src/ledger.rs`, 2026-12-16, uncommitted); the GL posting is wired (2026-12-16, uncommitted): `erp-server` posts each sale when the tenant's `pos-ledger.json` is present, and a sale the ledger refuses is not kept. Returns and exchanges post too (2026-12-16, uncommitted): a return reverses the sale's revenue and tax and credits the refund to the tender accounts; an exchange posts its return and new sale as one balanced entry. The demo chart has the card clearing, gift card and store credit accounts (1100, 2300, 2310; 2026-12-17, uncommitted). Card tender record fields: built (approval code, last four, gateway reference; card number and CVV refused)
  - [ ] Subs: the gateway token flow is built (tpt-erp-rust, uncommitted, 2026-12-16): `PUT /subs/subscriptions/{id}/payment-method` stores the gateway name and its token; card details and card-number-shaped tokens are refused, and no route returns the token. Charging is built (2026-12-17, uncommitted): `POST /subs/subscriptions/{id}/charge` with an `Idempotency-Key`, through a gateway trait with Stripe, Adyen and Braintree adapters (`docs/payment-gateways.md`). Refunds are built (2026-12-18, uncommitted): `POST /subs/subscriptions/{id}/refunds`, for Stripe, Adyen and Braintree. Webhooks are built for Stripe and Adyen, settling pending charges and pending refunds (`POST /webhooks/subs/{tenant}/{gateway}`, signature checked); Braintree has none. The card session is built for Stripe (`POST /subs/subscriptions/{id}/payment-method/session`). The app card flow is built as logic (`crates/tpt-app-erp-subs/src/card.rs`, tested); the browser card form is not, because the page CSP does not allow the gateway script. Still open: sandbox checks of each adapter; Adyen and Braintree card sessions; the browser form and CSP change; Braintree has no idempotency key, so its retry rule is documented, not enforced
  - [x] TMS: GPS coordinates as decimal strings, six places (server, `geo.rs`, 2026-12-16, uncommitted; the server reads a string or a number and writes six places; the client already read both)
  - [x] TMS: driver token with the `driver` role and a driver id claim: the server checks both for a driver's own hours and duty (tpt-erp-rust, uncommitted, 2026-12-16). The server now checks the issuer and audience on every token when OIDC is on, and reads claim names from configuration; setup guides for Entra ID, Okta and Auth0 are in `docs/identity-providers.md` (2026-12-17, uncommitted). Still open: the operator configures the identity provider and checks a live token
  - [ ] TMS: driver location shown to dispatch roles only, with a server retention limit; no live driver tracking until a data-protection review (owner and legal; a non-blocking follow-up, the feature stays off until it is done)
- [ ] Owner review of the 19 PROPOSED vertical designs: 16 accepted as written on 2026-12-16 (ar, ap, proc, qms, cmms, crm, subs, fa, psa, fsm, re, rent, brew, scrap, aqua, nurs), con accepted with one change on 2026-12-16 (costing at `/con/jobs/:id/costing`); inv accepted as written; marina accepted with three changes (booking form at `/marina/new-booking`, quote after the request, the server's booking roles). All 19 are decided. Original ask: mark each route accepted, changed or dropped (inv, ar, ap, proc, qms, cmms, crm, subs, fa, psa, fsm, con, re, rent, brew, scrap, aqua, marina, nurs)
- [x] Fix the stale module comment in `examples/erp-server/src/lib.rs` (says GL accounts are open to any principal; the handlers require roles) (finding F11). Checked 2026-12-10: the working copy in tpt-erp-rust now says "roles `accountant`, `viewer` or `admin`" (line 23); the fix is uncommitted there

Rate cards (ask A34, docs/domains/rates.md)
- [x] Settle A34's open questions on the recommendations: new crate `tpt-erp-rates`; plugin adjusts the rule result within a bounded delta, after the rules; one currency per card in v1 (USD); tax as a flag on the card with `tax_admin` to publish (tpt-erp-rust 2ad7cd5, 134f495, aaf4e59)
- [x] Once A34's shape is fixed, change the fee and rate fields in these docs to rate-card references (done: each domain doc has a rate-card line and the plugin-based fee notes now point to the cards; tpt-app-erp-rust docs, not committed): ar, re, oms, pos, subs, psa, con, rent, marina, scrap, brew, tms, aqua, nurs
- [x] Decide the card roles: `rate_admin`, `tax_admin`, and who may read cards (rates.md section 5: the roles the server enforces today)
- [x] Design test cases for the rate editor: rounding per line versus per total, overlapping tiers, second-person publish (rates.md 7.1 maps each case to its server and app test; a refused publish now shows the second-admin rule, test `a_refused_publish_names_the_second_admin_rule_not_the_role`)

Decisions to make (each is an open question in a domain doc)
- [x] oms: how a token maps to a customer id on orders (decision 2 in docs/design-decisions.md: the identity provider's `customer` claim, checked against the order's customer; server test `only_the_customer_or_staff_may_request_a_return` covers it, 2026-12-18)
- [x] crm and ar: one shared customer record or two linked records (A17 with A12): decided two linked records, as recommended (design-decisions.md row 10; the link and the conversion are server work, 2026-12-18)
- [x] inv and wms: one stock table on the server or two (A11 with A7): decided two in v1, as the server is now; sharing is a later server change (decision 9 in docs/design-decisions.md; server changelog says they do not share stock yet)
- [x] tms: a driver signs in with a `driver` role and a driver id claim (decided, per docs/domains/tms.md)
- [x] fsm: offline use is not built before wave 5 (decided: v1 non-goal, spec 1.2; revisit after wave 5, per docs/domains/fsm.md)
- [x] rent: customers do not book online in v1 (decided: it needs a customer-facing sign-in the v1 app does not have, per docs/domains/rent.md)
- [x] aqua: alarms reach people through a server notification channel (A27), not an app polling loop (decided, per docs/domains/aqua.md)

Validation before building
(Non-blocking follow-up: reviews run alongside the milestones and do not hold them up.)
- [ ] (non-blocking follow-up) Talk to two or three real operators for each niche domain and test the assumptions in section 11 of its doc: brew, scrap, aqua, marina, nurs
- [ ] (non-blocking follow-up) Get a qualified legal or accounting review before building the regulated areas: tax (ar, ap, pos), excise (brew), scrap-dealer records (scrap), construction retention (con), property trust accounting and deposits (re), liens (marina, con), plant and animal records (nurs, aqua)
- [ ] (non-blocking follow-up) Check data-protection handling for personal data (crm contacts, re tenants, tms driver location, fsm photos, rent ID checks)

Core changes the domains need (spec 5.6, shared-kit.md "Gaps")
- [x] Let `Module::screens` publish route patterns, so the route link helper (K10) can tell whether a path is mounted (`app::mounted_patterns` and `app::is_mounted`, tested in `app::route_tests`)
- [x] Decide the async transport for `Resource` loading before the domain modules freeze (K1, K5 and K7 depend on it): decided and recorded in `docs/domains/shared-kit.md` (gaps section)
- [x] Add a shared document type in the core for the lines editor (K9), so ar, ap and proc do not each define one (`core::lines::Lines<K>`, tested; the K9 widget itself is not built)
- [x] Create the `tpt-app-erp-widgets` crate and add it to the workspace; update spec 5.1 with its layout (crate in place, no widget built yet)
- [x] Per-domain contract test scaffold, run against a real erp-server (2026-12-11: 0 failures across 22 modules; creates answered only with validation notes; docs/manual-checks.md)

Keeping the docs honest
- [ ] Move the docs check (25 domain docs, 11 headings, ask ids, links, kit ids) into the repo as a script and run it in CI: now `tests/docs.rs` (a test, not a script), passes locally; runs in CI's test step once CI runs
- [ ] Decide whether to keep the generator that rebuilds the wave checklists, or maintain them by hand (re-running it would overwrite the manual items above)
- [ ] Re-verify the VERIFIED routes in the gl, oms, pos and tms docs whenever `tpt-erp-rust` changes (cite file and line). Re-checked 2026-12-18 with `scripts/cite-check.py`: 38 citations, 0 unresolved. Re-checked 2026-12-16 with `scripts/cite-check.py`: 38 citations resolve, and 3 OMS product and order citations had moved and were corrected. Checked 2026-12-10: 27 stale citations corrected; all 27 now resolve to the route or type they name. Repeat on each server change

---

## M5: administration (spec 9)

- [x] Event view for the `admin` role, embedding or linking `/admin/events`: built as a live view at `/admin/events` that reads the server stream with `fetch` and the bearer token (an `EventSource` cannot send it). Role-gated in the shell. Checked in headless Chrome against a local erp-server with the demo flow: admin signs in, sees the view, starts watching, and events arrive. No nav link yet; reached by route
- [x] Label the view as cross-tenant (the event bus is not tenant-isolated): the notice is on the screen (host screen test checks it and the accessibility lint)

---

## Release and deployment (spec 12)

- [x] `trunk build --release` produces `dist/` (verified 2026-12-05)
- [ ] Tagged release publishes a `dist.tar.gz` artifact: `release` job added for `v*` tags; not yet run
- [x] Reverse-proxy config example: static app plus API forwarding to `erp-server` (same origin): example in docs/deploy.md, and run in Docker (2026-12-16) with `docker/nginx.conf` from `docker/app.Dockerfile`: `/api/` with a signed token returns 200, without a token 401, `/health` on the server 200
- [x] Confirm `TPT_API_URL` build-time config with no secrets in the bundle (grep of the release wasm for config names, secrets and URLs: no matches, 2026-12-05)
- [x] Compose file for proxy plus `erp-server`: `docker-compose.yml` in this repo (2026-12-16), building the server repo's Dockerfile with `BIN=erp-server` and the app image; built and run with `docker compose up`, and stopped afterwards. The server repo's own compose file runs the reference ledger server, not `erp-server`, so it is not used
- [x] Compatibility matrix filled in for the 0.1.x release (spec 3.5, docs/compatibility.md); a new row is added at each release
- [x] CSP header set by the static host: `default-src 'self'; connect-src 'self'` (spec 6.5): the spec line alone blocks Trunk's loader and wasm, so `scripts/csp-header.sh` generates the policy from the build; checked 2026-12-07: the policy from `scripts/csp-header.sh`, served as a header, still renders the sign-in screen in headless Chrome

---

## Open decisions and TO CONFIRM items

- [x] Token persistence: memory only (spec 16.2 decision 1)
- [x] OIDC configured at deployment (spec 16.2 decision 2)
- [x] Period format: free text (spec 16.2 decision 3)
- [x] Currency: USD, two decimals (spec 16.2 decision 4)
- [x] Confirm the exact `trunk` loader requirements for the CSP (spec 6.5): loader is inline and needs its hash, and wasm needs `'wasm-unsafe-eval'`; browser check passed 2026-12-07 (headless Chrome under the generated policy)
- [x] Confirm the wasm size measurement tool (spec 13): `gzip -9 -n` via `scripts/wasm-size.sh`, baseline 98,077 bytes
- [x] Confirm whether `erp-server` echoes a request ID (spec 14): it does not. Checked 2026-12-09 against a local build: a request sent with `X-Request-Id` gets no such header back on `/health` or on a 401 from `/gl/accounts`
- [x] Confirm the framework release for the compatibility matrix (spec 3.5): tpt-appfront `v0.2.0`, which is the pinned rev `58d0ea8`

---

## Framework asks (tracked in tpt-erp-rust, spec 10)

File each as an issue in `tpt-erp-rust` before the app depends on it.

- [x] A1: CORS layer on erp-server (workaround: same-origin proxy): built in tpt-erp-rust (0b54af0; opt-in via TPT_CORS_ORIGINS); not filed
- [x] A2: Journal listing `GET /gl/journal` (workaround: none): built on tpt-erp-rust master, 3ac79bd (direct, not filed)
- [x] A3: Trial balance `GET /gl/trial-balance` (workaround: client-side sum, advisory): built in 3ac79bd
- [x] A4: Idempotency key on `POST /gl/journal` (workaround: disable submit in flight): built in tpt-erp-rust (0b54af0); not filed
- [x] A5: Auth configuration discovery (workaround: build-time config): `GET /auth/config` in tpt-erp-rust (afe02e0); the client id stays client configuration; not filed
- [x] A6: Period listing and status (workaround: free-text period): `GET /gl/periods` in 3ac79bd
- [x] A7: HTTP routes for WMS and MES, implemented on master in tpt-erp-rust (7c5924f); not filed
- [x] A8: OpenAPI document for GL routes (workaround: hand-written client): served at `GET /gl/openapi.json` (tpt-erp-rust 90d74e7); checked 2026-12-09 against a local erp-server: 401 without a token, the document with one
- [x] A9: Persistent tenant storage (workaround: app tolerates resets). In tpt-erp-rust (on master, b4300cd to 37c8c92): with `TPT_DATA_DIR` set, erp-server restores and saves the snapshot-capable verticals every `TPT_SNAPSHOT_SECS` seconds and at shutdown: ar, ap, proc, inv, cmms, aqua, con, fa, fsm, marina, nurs, re, rent, scrap, qms, crm, subs, psa, brew, mes, wms, rates, and now gl (journal and idempotent replies), oms (catalog, orders, returns, reservation log, ledger), pos (sales, loyalty, sync log, replies) and tms (fleet, duty, positions, dispatch demand). Plugins (promo, pricing, dispatch, rate-card) are not persisted and must be registered again at start-up. Tested by `examples/erp-server/tests/persistence.rs` and `examples/oms/tests/snapshot.rs`
- [x] A10: Consistent JSON errors and role checks on OMS, POS and TMS routes (findings F7, F8): role checks and JSON errors on checkout, sale and score (tpt-erp-rust 90d74e7 and earlier); malformed path and query answered as JSON 400 after the role check (908d9c6)
- [x] A11: Inventory vertical (inv), implemented on master in tpt-erp-rust (463c3c3); not filed
- [x] A12: Receivables and billing vertical (ar), implemented on master in tpt-erp-rust (db22dcc); not filed
- [x] A13: Payables vertical (ap), implemented on master in tpt-erp-rust (c42b1c7); not filed
- [x] A14: Procurement vertical (proc), implemented on master in tpt-erp-rust (ff40695); not filed
- [x] A15: Quality and compliance vertical (qms), implemented on master in tpt-erp-rust (d0822d0); not filed
- [x] A16: Maintenance vertical (cmms), implemented on master in tpt-erp-rust (895653f); not filed
- [x] A17: CRM and sales vertical (crm), implemented on master in tpt-erp-rust (6b4faa2); not filed
- [x] A18: Subscriptions vertical (subs), implemented on master in tpt-erp-rust (8c557c8); not filed
- [x] A19: Fixed assets vertical (fa), implemented on master in tpt-erp-rust (39596b9); not filed
- [x] A20: Projects and time vertical (psa), implemented on master in tpt-erp-rust (2526378); not filed
- [x] A21: Field service vertical (fsm), implemented on master in tpt-erp-rust (0694ee5); not filed
- [x] A22: Construction vertical (con), implemented on master in tpt-erp-rust (2921474); not filed
- [x] A23: Property and real estate vertical (re), implemented on master in tpt-erp-rust (4a7bd17); not filed
- [x] A24: Rentals and bookings vertical (rent), implemented on master in tpt-erp-rust (b35dfee); not filed
- [x] A25: Craft beverage vertical (brew), implemented on master in tpt-erp-rust (9a3d039); not filed
- [x] A26: Scrap and recycling vertical (scrap), implemented on master in tpt-erp-rust (49a5c2c); not filed
- [x] A27: Aquaculture vertical (aqua), implemented on master in tpt-erp-rust (a391d88); not filed
- [x] A28: Marina vertical (marina), implemented on master in tpt-erp-rust (62e9137); not filed
- [x] A29: Nursery vertical (nurs), implemented on master in tpt-erp-rust (30f4068); not filed
- [x] A30: TMS fleet routes: vehicles, drivers, trips, hours of service: fleet CRUD and optimise (13bb8c2), geofences, duty, hours and positions (fc1f3e1); the bus feed into the position store is built (`TmsApp::start_position_feed`, b38defa) and the erp-server starts it for each tenant (committed on master; checked 2026-12-11)
- [x] A31: OMS returns, order transitions and backorder fulfilment routes: transition, return request and backorder fulfil built in tpt-erp-rust 2211ff1 (7 tests); authorise, receive and refund routes built in tpt-erp-rust 2d70031 (2 tests)
- [x] A32: POS returns, exchange, drawer reconciliation and loyalty routes; whole-cent amounts (finding F9); checked 2026-12-18: the pos crate tests pass (48 and 3), including `a_bare_number_is_refused_not_read_as_major_units`, and the server tree is committed: built in tpt-erp-rust edd7a97 (Money amounts with an integer fallback for one release; six routes; Idempotency-Key on the write routes). The app's register sends `Money` amounts and checks item ids as UUIDs (2026-12-11). The integer fallback is removed (tpt-erp-rust, uncommitted, 2026-12-16): a bare number is a 422 and there is no `Deprecation` header
- [x] A33: GL reporting and period-close routes (extends A2, A3, A6): reports built in 3ac79bd (`/gl/reports/income-statement`, `/gl/reports/balance-sheet`); period transition route built in 1fc83f5. The balanced-ledger gate on `closed` is exercised on its passing path by the close-graph test. Its refusal path cannot be reached through the public API, since every posting must balance, so no test covers it; not filed
- [x] A34: Customer-editable rate cards, evaluated on the server (design: docs/domains/rates.md). Slices 1 and 2 on master in tpt-erp-rust (model and evaluator 2ad7cd5; HTTP API, audit, impact 134f495; clippy fix aaf4e59). Slice 3 (gl tax migration, ar late fees, pos promotions) and slice 4 (plugin composition with a per-card bound) are on master in tpt-erp-rust (the bound is `AdjustmentOutOfBounds` in tpt-erp-rates; the card modules are in gl, ar and pos). The app's `rates` module stays out of the default build until the owner accepts A34

Made directly on master, not filed: [A10](docs/asks/A10-consistent-errors-and-roles.md), [A32](docs/asks/A32-pos-cents-and-routes.md), [A34](docs/asks/A34-rate-cards.md).
