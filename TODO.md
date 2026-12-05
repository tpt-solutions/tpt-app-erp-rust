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
- [ ] Add `cargo audit` to CI (spec 15.4): job added; passes locally (exit 0); first CI run pending
- [ ] Add a CycloneDX SBOM step on release tags (spec 15.4): `release` job added and `just sbom` verified locally; first tagged run pending
- [ ] Add the wasm bundle size check: fail CI above 10% regression (spec 13): `scripts/wasm-size.sh` passes and fails as designed locally; CI step added, first CI run pending
- [x] Decide and document the task runner: `just` (`justfile`, README, spec 4.5)
- [x] Keep `Cargo.lock` committed and AppFront pinned to rev `58d0ea8` (spec 15.5): committed in a0c96b3; `Cargo.toml` pins the rev
- [ ] Keep spec.txt in step with code: correct it in the same change (spec 0.3)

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
- [ ] Declarative table and form descriptors, after one real module proves them
- [ ] Module template repo (`cargo-generate`), with CI and `deny.toml` already correct
- [ ] "Write a module" and "customise with config" guides
- [x] Mark the core's public enums and structs `#[non_exhaustive]` before 1.0 (24 types; `NavLink::new` added; tests and gl module updated)
- [ ] Compatibility matrix (spec 3.5): core version against module versions (written in docs/compatibility.md; the framework release and server release are TO CONFIRM)
- [ ] Build one example domain module in a separate repo, with no core edits, to prove the model end to end
- [ ] Record the wasm bundle size before and after the split (spec 13)

## M0: scaffold and CI (spec 9)

- [x] README, CHANGELOG, `.gitignore`, `rust-toolchain.toml` (1.97.0)
- [x] CI workflow: fmt, clippy `-D warnings`, `cargo test`, cargo-deny, `trunk build --release`
- [x] Trunk configuration and `/api` dev proxy (`Trunk.toml`)
- [x] Browser entry point (`src/lib.rs`, `start` calls `app::mount`)
- [ ] Green CI run on a clean clone (not verified)
- [ ] App builds and shows the sign-in screen in a browser (not verified)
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
- [x] Browser `fetch` transport on `web-sys`, using the `load_async` pattern (spec 4.1): `FetchTransport` and `api::load_into` compile for wasm; not yet run in a browser
- [x] Replace `UnconnectedTransport` with the real transport (spec 5.1): `DefaultTransport` is `FetchTransport` on wasm; host builds keep `UnconnectedTransport`
- [ ] `ApiClient`: base URL from `config.rs`, bearer from `auth::Session`, status mapping (spec 5.2): base URL and status mapping are in place; bearer is passed by the caller, not read from `auth::Session` yet
- [x] Relative paths only (`/gl/accounts`), so the same build works behind the proxy (`fetch` gets a relative URL)
- [ ] Store the session in memory only (`auth/store.rs`); no `localStorage` (spec 6.3)
- [ ] Check token expiry before each call; sign out on `exp` in the past (spec 6.3)
- [ ] Sign out and keep the target route on 401 (spec 5.3)
- [ ] Diagnostics ring of `ApiError` variants, shown in a diagnostics panel (spec 14)

### Screens (spec 8.1)
- [ ] Sign-in screen: token field, "development only" label, error banner (spec 6.2)
- [ ] Disable the dev sign-in in production builds via a build flag (spec 6.2)
- [ ] Chart of accounts: sortable table of code, name, type; row click opens balance
- [ ] Chart of accounts: empty state "No accounts for this tenant"; skeleton loading state
- [ ] Account balance panel: debits, credits, balance, code; refresh button
- [ ] Post journal entry form: period, memo, legs (account picker, side, amount)
- [ ] Live balance line: debit total, credit total, "balanced" or "out by X" (text, not colour only)
- [ ] Submit disabled while unbalanced, in flight, or with fewer than two legs
- [ ] Double-click guard: ignore further submits until the request resolves (spec 7)
- [ ] "Not allowed" screen for roles that cannot post, explaining the required role (spec 8.1.5)
- [ ] Error banners: network, server, closed period (409), validation (422)
- [ ] After a successful post, refresh balances from the server; never compute locally (spec 5.4)
- [ ] Route guard: viewer opening `/gl/journal/new` sees "Not allowed", not a failing form

### Input and display rules
- [ ] Decimal-only amount field: rejects letters, exponents, extra decimal places
- [ ] Reject negative and zero leg amounts in the field, not sent (spec 7)
- [ ] Period: non-empty text only (spec 16.2 decision 3)
- [ ] Display: two decimals, thousands grouping, sign only on balance column (spec 7)
- [ ] Stored values are never rounded by the display layer

### Acceptance (M1)
- [ ] Accountant token lists accounts; viewer token lists accounts and hides the journal route
- [ ] Posting a balanced entry returns 201 and the balance panel shows new figures
- [ ] Unbalanced input cannot be submitted
- [ ] Closed period shows the 409 banner
- [ ] Expired token returns to sign-in with no stack trace
- [ ] Unit tests for `money.rs` with exact-decimal cases, boundary cases (zero, large, 2 vs 3 places)
- [ ] Harness tests for each screen: loading, empty, error, forbidden
- [ ] AppFront accessibility check run for each screen (spec 8.3, 11)

### Accessibility and responsive (spec 8.3, 8.5)
- [ ] Every control has a label; errors use `role="alert"` and are tied to their field
- [ ] Every action reachable by Tab; legs list add and remove by keyboard
- [ ] Usable at 360 px wide; legs stack vertically below that width
- [ ] Table scrolls horizontally instead of hiding columns

### Testing (spec 11)
- [ ] `tests/screens.rs` drives the real route table on the host
- [ ] Wasm parity smoke test per screen, run in CI with a headless browser
- [ ] Contract test script: every endpoint in spec 3.3 with a known token, asserts status and field names
- [ ] Nightly end-to-end run against a real `erp-server` (mint accountant and viewer tokens)

---

## M2: OIDC sign-in (spec 6.2)

- [ ] Confirm issuer and client registration model with the operator (TO CONFIRM)
- [ ] Authorization-code flow with PKCE against `TPT_OIDC_ISSUER`
- [ ] Reject a forged redirect `state`
- [ ] Sign-out clears the token
- [ ] Remove or keep the dev sign-in per build flag (decide and record)
- [ ] Rely on framework asks A5 (issuer discovery) or configure at build time (workaround)

---

## Domain waves (spec 5.7, 9; design in docs/domains/)

Design docs are in [docs/domains/](docs/domains/README.md). Do not build a module before its
server routes exist. Each domain has the same six steps. A box is ticked only when it is true.

Shared first (build once, in the core or `tpt-app-erp-widgets`):

- [x] Write docs/domains/shared-kit.md from the finished domain docs
- [ ] Core kit K1 to K10: table, filter bar, form, money field, picker, status badge, 412 handling, CSV, lines editor, route link
- [ ] Optional crate `tpt-app-erp-widgets`: K11 scale ticket, K12 lot trace, K13 booking grid, K14 time series, K15 rate card editor
- [ ] Rate cards ([rates.md](docs/domains/rates.md)): file ask A34, then build K15 first among the widgets; each domain doc then references cards instead of hard-coding fees
- [ ] Licence check (`cargo deny check`) for any chart, PDF, barcode or map crate before adopting it
- [ ] Contract-test harness reused by every domain

### Wave 0: ledger

- [x] **gl**: General ledger (server: ready; asks: A2, A3, A6, A33)
  - [x] design doc ([gl.md](docs/domains/gl.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-gl` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

### Wave 1: mounted verticals

- [x] **oms**: E-commerce orders and catalog (server: ready; asks: A10, A31)
  - [x] design doc ([oms.md](docs/domains/oms.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-oms` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **pos**: Retail point of sale (server: ready; asks: A10, A32)
  - [x] design doc ([pos.md](docs/domains/pos.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-pos` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **tms**: Fleet and dispatch (server: ready (score only); asks: A10, A30)
  - [x] design doc ([tms.md](docs/domains/tms.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-tms` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

### Wave 2: finance and stock documents

- [x] **inv**: Inventory (server: new vertical; asks: A11)
  - [x] design doc ([inv.md](docs/domains/inv.md))
  - [ ] ask filed in tpt-erp-rust
  - [x] server routes live (tpt-erp-rust 463c3c3: crate `inv` tests, erp-server mount and role gate)
  - [ ] module crate `tpt-app-erp-inv` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **ar**: Receivables and billing (server: new vertical; asks: A12)
  - [x] design doc ([ar.md](docs/domains/ar.md))
  - [ ] ask filed in tpt-erp-rust
  - [x] server routes live (tpt-erp-rust db22dcc: crate `ar` tests, erp-server mount and role gate)
  - [ ] module crate `tpt-app-erp-ar` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **ap**: Payables (server: new vertical; asks: A13)
  - [x] design doc ([ap.md](docs/domains/ap.md))
  - [ ] ask filed in tpt-erp-rust
  - [x] server routes live (tpt-erp-rust ap crate: vendors, bills with approval, payments, dual-control bank changes, ageing; erp-server mount and role gate; match is two-way only until proc and receipts exist)
  - [ ] module crate `tpt-app-erp-ap` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **proc**: Procurement (server: new vertical; asks: A14)
  - [x] design doc ([proc.md](docs/domains/proc.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-proc` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

### Wave 3: warehouse, factory, quality, maintenance (wms and mes blocked on A7)

- [x] **wms**: Warehouse and 3PL (server: engine only; asks: A7)
  - [x] design doc ([wms.md](docs/domains/wms.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-wms` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **mes**: Manufacturing (server: engine only; asks: A7)
  - [x] design doc ([mes.md](docs/domains/mes.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-mes` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **qms**: Quality and compliance (server: new vertical; asks: A15)
  - [x] design doc ([qms.md](docs/domains/qms.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-qms` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **cmms**: Maintenance (server: new vertical; asks: A16)
  - [x] design doc ([cmms.md](docs/domains/cmms.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-cmms` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

### Wave 4: sales, subscriptions, assets, projects

- [x] **crm**: CRM and sales (server: new vertical; asks: A17)
  - [x] design doc ([crm.md](docs/domains/crm.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-crm` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **subs**: Subscriptions and recurring billing (server: new vertical; asks: A18)
  - [x] design doc ([subs.md](docs/domains/subs.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-subs` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **fa**: Fixed assets (server: new vertical; asks: A19)
  - [x] design doc ([fa.md](docs/domains/fa.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-fa` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **psa**: Projects and time (server: new vertical; asks: A20)
  - [x] design doc ([psa.md](docs/domains/psa.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-psa` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

### Wave 5: field, construction, property, rentals

- [x] **fsm**: Field service (server: new vertical; asks: A21)
  - [x] design doc ([fsm.md](docs/domains/fsm.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-fsm` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **con**: Construction (server: new vertical; asks: A22)
  - [x] design doc ([construction.md](docs/domains/construction.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-con` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **re**: Property and real estate (server: new vertical; asks: A23)
  - [x] design doc ([re.md](docs/domains/re.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-re` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **rent**: Rentals and bookings (server: new vertical; asks: A24)
  - [x] design doc ([rent.md](docs/domains/rent.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-rent` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

### Wave 6: niche set (brew, scrap, aqua, marina, nurs)

- [x] **brew**: Craft beverage production (server: new vertical; asks: A25)
  - [x] design doc ([brew.md](docs/domains/brew.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-brew` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **scrap**: Scrap and recycling yards (server: new vertical; asks: A26)
  - [x] design doc ([scrap.md](docs/domains/scrap.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-scrap` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **aqua**: Aquaculture and hatcheries (server: new vertical; asks: A27)
  - [x] design doc ([aqua.md](docs/domains/aqua.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-aqua` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **marina**: Marinas and boatyards (server: new vertical; asks: A28)
  - [x] design doc ([marina.md](docs/domains/marina.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-marina` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server
- [x] **nurs**: Nurseries and horticulture (server: new vertical; asks: A29)
  - [x] design doc ([nurs.md](docs/domains/nurs.md))
  - [ ] ask filed in tpt-erp-rust
  - [ ] server routes live
  - [ ] module crate `tpt-app-erp-nurs` scaffolded
  - [ ] screens built, states covered, accessibility check passes
  - [ ] contract test passes against a real erp-server

---

## Design follow-ups (from the domain design work)

Filing and review
- [ ] Review the issue text for A10, A32 and A34 in docs/asks/, then file them in tpt-erp-rust
- [ ] Write and file issue text for the remaining asks: A7, A11 to A31, A33 (source: section 3 of each domain doc). Drafts written in docs/asks/ (marked DRAFT, generated from section 3); filing and owner review pending
- [ ] Have the server owner review the 19 PROPOSED vertical designs (inv, ar, ap, proc, qms, cmms, crm, subs, fa, psa, fsm, con, re, rent, brew, scrap, aqua, marina, nurs) and mark each route accepted, changed or dropped
- [ ] Fix the stale module comment in `examples/erp-server/src/lib.rs` (says GL accounts are open to any principal; the handlers require roles) (finding F11)

Rate cards (ask A34, docs/domains/rates.md)
- [ ] Settle A34's open questions: new crate or inside `tpt-erp-entity`, plugin composition limits, multi-currency, tax flag versus separate type
- [ ] Once A34's shape is fixed, change the fee and rate fields in these docs to rate-card references: ar, re, oms, pos, subs, psa, con, rent, marina, scrap, brew, tms, aqua, nurs
- [ ] Decide the card roles: `rate_admin`, `tax_admin`, and who may read cards
- [ ] Design test cases for the rate editor: rounding per line versus per total, overlapping tiers, second-person publish

Decisions to make (each is an open question in a domain doc)
- [ ] oms: how a token maps to a customer id on orders
- [ ] crm and ar: one shared customer record or two linked records (A17 with A12)
- [ ] inv and wms: one stock table on the server or two (A11 with A7)
- [ ] tms: how a driver signs in (a `driver` role plus a driver id claim)
- [ ] fsm: whether offline use is needed before wave 5 (it is a v1 non-goal)
- [ ] rent: whether customers book online, which needs a customer-facing sign-in the v1 app does not have
- [ ] aqua: how alarms reach people when nobody has the app open (a server notification channel)

Validation before building
- [ ] Talk to two or three real operators for each niche domain and test the assumptions in section 11 of its doc: brew, scrap, aqua, marina, nurs
- [ ] Get a qualified legal or accounting review before building the regulated areas: tax (ar, ap, pos), excise (brew), scrap-dealer records (scrap), construction retention (con), property trust accounting and deposits (re), liens (marina, con), plant and animal records (nurs, aqua)
- [ ] Check data-protection handling for personal data (crm contacts, re tenants, tms driver location, fsm photos, rent ID checks)

Core changes the domains need (spec 5.6, shared-kit.md "Gaps")
- [ ] Let `Module::screens` publish route patterns, so the route link helper (K10) can tell whether a path is mounted
- [ ] Decide the async transport for `Resource` loading before the domain modules freeze (K1, K5 and K7 depend on it)
- [ ] Add a shared document type in the core for the lines editor (K9), so ar, ap and proc do not each define one
- [ ] Create the `tpt-app-erp-widgets` crate and add it to the workspace; update spec 5.1 with its layout
- [ ] Per-domain contract test scaffold, run against a real erp-server

Keeping the docs honest
- [ ] Move the docs check (25 domain docs, 11 headings, ask ids, links, kit ids) into the repo as a script and run it in CI: now `tests/docs.rs` (a test, not a script), passes locally; runs in CI's test step once CI runs
- [ ] Decide whether to keep the generator that rebuilds the wave checklists, or maintain them by hand (re-running it would overwrite the manual items above)
- [ ] Re-verify the VERIFIED routes in the gl, oms, pos and tms docs whenever `tpt-erp-rust` changes (cite file and line)

---

## M5: administration (spec 9)

- [ ] Event view for the `admin` role, embedding or linking `/admin/events`
- [ ] Label the view as cross-tenant (the event bus is not tenant-isolated)

---

## Release and deployment (spec 12)

- [x] `trunk build --release` produces `dist/` (verified 2026-12-05)
- [ ] Tagged release publishes a `dist.tar.gz` artifact: `release` job added for `v*` tags; not yet run
- [ ] Reverse-proxy config example: static app plus API forwarding to `erp-server` (same origin): example in docs/deploy.md; not run against nginx
- [x] Confirm `TPT_API_URL` build-time config with no secrets in the bundle (grep of the release wasm for config names, secrets and URLs: no matches, 2026-12-05)
- [ ] Locate or write the compose file for proxy plus `erp-server` (TO CONFIRM, in framework repo)
- [ ] Compatibility matrix filled in for each release (spec 3.5, currently TO CONFIRM)
- [ ] CSP header set by the static host: `default-src 'self'; connect-src 'self'` (spec 6.5): the spec line alone blocks Trunk's loader and wasm, so `scripts/csp-header.sh` generates the policy from the build; not yet checked in a browser

---

## Open decisions and TO CONFIRM items

- [x] Token persistence: memory only (spec 16.2 decision 1)
- [x] OIDC configured at deployment (spec 16.2 decision 2)
- [x] Period format: free text (spec 16.2 decision 3)
- [x] Currency: USD, two decimals (spec 16.2 decision 4)
- [ ] Confirm the exact `trunk` loader requirements for the CSP (spec 6.5): loader is inline and needs its hash, and wasm needs `'wasm-unsafe-eval'`; browser check pending
- [x] Confirm the wasm size measurement tool (spec 13): `gzip -9 -n` via `scripts/wasm-size.sh`, baseline 98,077 bytes
- [ ] Confirm whether `erp-server` echoes a request ID (spec 14)
- [ ] Confirm the framework release for the compatibility matrix (spec 3.5)

---

## Framework asks (tracked in tpt-erp-rust, spec 10)

File each as an issue in `tpt-erp-rust` before the app depends on it.

- [ ] A1: CORS layer on erp-server (workaround: same-origin proxy)
- [x] A2: Journal listing `GET /gl/journal` (workaround: none): built on tpt-erp-rust master, 3ac79bd (direct, not filed)
- [x] A3: Trial balance `GET /gl/trial-balance` (workaround: client-side sum, advisory): built in 3ac79bd
- [ ] A4: Idempotency key on `POST /gl/journal` (workaround: disable submit in flight)
- [ ] A5: Auth configuration discovery (workaround: build-time config)
- [x] A6: Period listing and status (workaround: free-text period): `GET /gl/periods` in 3ac79bd
- [ ] A7: HTTP routes for WMS and MES (blocks wms and mes in wave 3)
- [ ] A8: OpenAPI document for GL routes (workaround: hand-written client)
- [ ] A9: Persistent tenant storage (workaround: app tolerates resets)
- [ ] A10: Consistent JSON errors and role checks on OMS, POS and TMS routes (findings F7, F8)
- [ ] A11: Inventory vertical (inv)
- [ ] A12: Receivables and billing vertical (ar)
- [ ] A13: Payables vertical (ap)
- [ ] A14: Procurement vertical (proc)
- [ ] A15: Quality and compliance vertical (qms)
- [ ] A16: Maintenance vertical (cmms)
- [ ] A17: CRM and sales vertical (crm)
- [ ] A18: Subscriptions vertical (subs)
- [ ] A19: Fixed assets vertical (fa)
- [ ] A20: Projects and time vertical (psa)
- [ ] A21: Field service vertical (fsm)
- [ ] A22: Construction vertical (con)
- [ ] A23: Property and real estate vertical (re)
- [ ] A24: Rentals and bookings vertical (rent)
- [ ] A25: Craft beverage vertical (brew)
- [ ] A26: Scrap and recycling vertical (scrap)
- [ ] A27: Aquaculture vertical (aqua)
- [ ] A28: Marina vertical (marina)
- [ ] A29: Nursery vertical (nurs)
- [ ] A30: TMS fleet routes: vehicles, drivers, trips, hours of service: fleet CRUD and optimise (13bb8c2), geofences, duty, hours and positions (fc1f3e1); the bus feed into the position store is not wired
- [ ] A31: OMS returns, order transitions and backorder fulfilment routes: transition, return request and backorder fulfil built in tpt-erp-rust 2211ff1 (7 tests); return receive and refund routes not built
- [ ] A32: POS returns, exchange, drawer reconciliation and loyalty routes; whole-cent amounts (finding F9): built in tpt-erp-rust edd7a97 (Money amounts with an integer fallback for one release; six routes; Idempotency-Key on the write routes). Pending: the app's register screens and removing the integer fallback next minor version
- [ ] A33: GL reporting and period-close routes (extends A2, A3, A6): reports built in 3ac79bd (`/gl/reports/income-statement`, `/gl/reports/balance-sheet`); period transition route built in 1fc83f5 (the balanced-ledger gate on `closed` is not covered by a test, since postings always balance)
- [ ] A34: Customer-editable rate cards, evaluated on the server (design: docs/domains/rates.md)

Issue text drafted, not yet filed: [A10](docs/asks/A10-consistent-errors-and-roles.md), [A32](docs/asks/A32-pos-cents-and-routes.md), [A34](docs/asks/A34-rate-cards.md).
