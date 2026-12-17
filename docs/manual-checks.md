# Recorded checks

Written for: the maintainers, to see which checks were run by hand and what they showed.

A TODO item is ticked only when its acceptance check passes in CI or in an entry here. Each entry
names the machine, the commands and the result. An entry is not a substitute for the CI run.

## 2026-12-05, Windows 11, Rust 1.97.0 (rust-toolchain.toml)

Commit: none. The repository has no commits yet, so these results are for the working tree.

| Check | Command | Result |
|-------|---------|--------|
| Formatting | `cargo fmt --all -- --check` | pass |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| Tests | `cargo test --workspace --all-targets` | pass: 34 core unit tests, 4 docs checks, and the screen and module tests |
| Docs check | `cargo test --test docs` | pass: 25 domain docs, template headings, links, kit ids, ask ids |
| Licences, bans, sources, advisories | `cargo deny check` | pass |
| Advisories | `cargo audit` | exit 0, 69 crates scanned, 1617 advisories loaded |
| Release bundle | `trunk build --release` | pass: 226,968 bytes raw, 98,077 bytes gzip -9 |
| Size gate, pass case | `bash scripts/wasm-size.sh dist` | PASS at baseline 98,077 (limit 107,884) |
| Size gate, fail case | `bash scripts/wasm-size.sh <dir with a 300 KB random .wasm>` | FAIL, exit 1 |
| SBOM | `just sbom` | pass: three CycloneDX files in `sbom/`; a second run is idempotent |
| CSP generation | `bash scripts/csp-header.sh dist` | prints a policy with the loader's sha256 hash |
| Bundle contents | grep of `dist/*_bg.wasm` for `TPT_`, secret and key markers, and URLs | no matches |

Findings from these checks:

- `cargo deny check --all-features` is not a valid command in cargo-deny. The CI deny job passed
  `--all-features` as an argument, so it would have failed on every run. The flag is removed. The
  all-features graph is set in `deny.toml` under `[graph]`, and `cargo deny check` covers it.
- Trunk's inline module loader is not allowed by the spec's CSP (`default-src 'self'; connect-src
  'self'`). The policy in `scripts/csp-header.sh` adds the loader's hash and `'wasm-unsafe-eval'`.
  See `docs/deploy.md`. Not yet tested in a browser.

## 2026-12-05, build-time config

| Check | Command | Result |
|-------|---------|--------|
| Config tests | `cargo test --test config` | pass: enabled modules in order, nav labels from config, names reach the state |
| Unknown module | `enabled_modules = ["nope"]`, then `cargo build` | build fails: `unknown module nope`; file restored |
| Empty header | `header_text = ""`, then `cargo build` | build fails: `must not be empty`; file restored |
| Wasm type-check | `cargo check --target wasm32-unknown-unknown` and clippy with `-D warnings` | pass |
| Release bundle | `trunk build --release`, `scripts/wasm-size.sh dist` | 98,713 bytes gzip -9, +0.65% over baseline, PASS |
| Bundle contents | grep for config names, secrets and URLs | no matches |

Not checked: the page title and header in a browser.

## 2026-12-05, dev server (trunk serve, port 8099)

| Check | Result |
|-------|--------|
| `index.html` served with the page title and the CSP comment | pass |
| Wasm bundle served as `application/wasm` | pass |
| `/api/...` forwarded through the dev proxy | pass: a 401 `missing bearer token` came back, so the proxy works |

Not checked: the page itself in a browser. No browser tool was available, so the CSP and the sign-in screen have not run.

Not run here: the GitHub Actions workflow (`.github/workflows/ci.yml`). Its YAML parses. Its jobs,
the tagged release and the nginx example have not run anywhere yet.

## 2026-12-10, table scroll at 360 px (TODO item: table scrolls instead of hiding columns)

Machine: Windows 11, Google Chrome headless (debug build). Commit: working tree after the K1/K2 logic commit.

| Step | Command | Result |
|------|---------|--------|
| Debug bundle | `trunk build` | pass |
| Serve app and a fake `/api/gl/accounts` with one 80-character unbroken name | `node scripts/scroll-check-server.mjs dist 8099` | serving |
| Chart of accounts at 360 px | `node scripts/scroll-check.mjs http://127.0.0.1:8099/ <png>` | pass |

What the check showed:

- Production styles: the table is in `.table-scroll` with `overflow-x: auto`, all three columns are displayed, and the page never scrolls sideways (360 px). The long name wraps inside its cell (`overflow-wrap: anywhere` in `styles/app.css`), so the table fits and does not scroll. Nothing is hidden.
- Forced no-wrap cells (test-only style, not shipped): the table is 806 px inside a 328 px box, the wrapper scrolls to reveal the far columns (`scrollLeft` 478), the page still does not scroll, and no column is hidden.
- No page exceptions or console errors.

Limit: the GL chart has three short columns, so with the production styles it never needs to scroll. The scroll path is verified with the forced style, not with real content. A table with unbreakable content would reach it.

## 2026-12-10, contract test against a local erp-server (wms and rates)

Machine: Windows 11. Server: `erp-server.exe` built in the sibling tpt-erp-rust working tree
(debug build, port 3000, the same `TPT_JWT_SECRET`). Command: `python scripts/contract-test.py`.

| Result | Detail |
|--------|--------|
| 49 checks pass, run twice | includes the GL, rates and wms checks; the second run passes too, because each run uses fresh ids |

Finding: a fractional receipt quantity is refused with 400 by `/wms/receipts`, where the GL journal
answers 422 for a wrong field type. The check accepts either. The two routes should use one
convention (tpt-erp-rust).

## 2026-12-10, contract test after the wms pick route

Same setup as the entry above. Run: 55 checks pass against the local erp-server, including the
bin pick (picker 200 with consumed lots, viewer 403, shortage 409, stale version 412).

## 2026-12-10, optional modules behind cargo features

| Check | Command | Result |
|-------|---------|--------|
| Default bundle (gl only) | `trunk build --release` then `bash scripts/wasm-size.sh dist` | 161,691 bytes gzip -9; the gate passes against the 219,376 baseline. The baseline is now 26% above the default build and should be lowered by a reviewed change |
| Refusal: `wms` listed, feature off | `cargo check` with `enabled_modules = ["gl", "wms"]` | fails in build.rs: "module `wms` is listed in `enabled_modules` but the `wms` feature is off; build with --features wms" |
| Same config with the feature | `cargo check --features wms` | passes |
| Tests, default and all-features | `cargo test --workspace --all-targets` and `--all-features` | pass |
| Lints, default and all-features | `cargo clippy --workspace --all-targets [--all-features] -- -D warnings` | pass |

## 2026-12-10, contract test after the wms pallet routes

Same setup as the earlier entries. Run: 64 checks pass against the local erp-server, including
creating a pallet from stock, reading it, moving it (viewer 403, receiver 200) and an unknown
pallet with a well-formed id (404). An LPN that is not a well-formed id gets 400, so the check uses
a fresh UUID for the 404 case.

## 2026-12-11, cycle counts (wms)

Same setup as the earlier contract entries (local debug `erp-server.exe`, port 3000, a throwaway
`TPT_JWT_SECRET`; the server was stopped afterwards). Run: all contract checks pass, including the new
count checks: start as viewer 403 and as supervisor 201; reconcile as viewer 403;
a line not on the count 422; reconcile as supervisor 200 with expected, counted, delta and reason;
a second reconcile 404. The reason codes `Found`, `Damage` and `Manual` match the server's
`Reason` enum, which has no serde rename.

Host tests: 6 new count tests in `tests/wms_screens.rs` (24 in that file, all pass). Clippy with
`-D warnings` passes with and without `--all-features`; all workspace tests pass in both modes.

## 2026-12-11, wave planner (wms)

Contract: the local debug `erp-server.exe` answers 77 checks with all passing, including the new
wave checks: planning as a picker is 403, a wave with no bins is 422, and a supervisor gets 200 with
best, four distances and a route that visits every bin sent once. Server answer checked against
`examples/wms/src/routes.rs` (`plan_wave`).

Note on this run: an earlier server from a previous run was still listening on port 3000 with an
old secret, so the first attempt failed with 401 on every call. The stale process was stopped by
its Windows PID and the run was repeated on a fresh server. Stop servers by Windows PID
(`taskkill /PID`), because the bash PID is not the Windows PID.

Host tests: 3 new wave tests in `tests/wms_screens.rs` (27 in that file, all pass). Clippy with
`-D warnings` passes with and without `--all-features`; the workspace tests pass in both modes
(271 with features, 235 without).

## 2026-12-11, pick list in route order (wms)

Server: branch `wms-wave-route` in tpt-erp-rust (commit 4de946d, not pushed or merged). It keeps
each planned wave's route under the id that `POST /wms/waves` returns, and serves it at
`GET /wms/waves/{id}` to the pick roles (viewers 403, unknown ids 404). Routes are also kept in
snapshots; a snapshot without them still loads. Built from the worktree and run: 82 contract checks
pass, including the picker reading the planned route in the same order.

App: pick list screen `/wms/pick-list` (picker, supervisor, admin). Host tests: 4 new (31 in
`tests/wms_screens.rs`, all pass). Clippy with `-D warnings` is clean with and without
`--all-features`; workspace tests pass in both modes (275 with features, 235 without).

Note: the contract binary `target/debug/erp-server.exe` was rebuilt from the worktree branch, not
from the sibling's working copy.


## 2026-12-11, domain contract run after the served-route fix

Machine: Windows 11, Rust 1.97.0. Server: `erp-server.exe` built from the sibling `tpt-erp-rust`
checkout, started with `TPT_BIND=127.0.0.1:3000` and a throwaway JWT secret. The server was stopped
after each run.

| Check | Command | Result |
|-------|---------|--------|
| Route table | Each resource's `GET {api}`, `GET {api}/{id}`, `PUT {api}/{id}` and `POST {api}` compared with the server's `.route(...)` tables | no missing routes across 94 resources in 22 modules (after the `served` flags were set) |
| Tests | `cargo test --workspace --all-features` | pass |
| Lints | `cargo clippy --workspace --all-targets --all-features -- -D warnings` | pass |
| Domain contract | `TPT_DOMAIN_MANIFEST=<file> cargo test --all-features --test domain_modules write_the_domain_manifest_when_asked`, then `python scripts/domain-contract-test.py <file>` | 0 failures, 85 validation notes (exit 0). Modules: ap, aqua, ar, brew, cmms, con, crm, fa, fsm, marina, mes, nurs, oms, pos, proc, psa, qms, re, rent, scrap, subs, tms |
| GL and WMS contract | `python scripts/contract-test.py` | all contract checks passed (exit 0) |

Notes:

- The 85 validation notes are the placeholder bodies the server rejected with 400, 404, 409 or 422
  after parsing. They are not failures. One is unexplained: `POST /marina/work-orders` returns 400
  "malformed body: invalid character ... at line 1 column 35" for a body of two valid JSON text
  fields. The server's parser, not the declaration, is the likely cause, and it has not been
  investigated.
- The route table comparison was run from a local helper that is not in this repository. It is
  not reproducible from the repo, so treat this row as a record of the result, not as a CI check.
- Inventory (`tpt-app-erp-inv`) is not in the manifest, so it has no domain contract run here.

## 2026-12-11, POS money amounts and item ids (A32), WMS pick list (A7)

Machine: Windows 11, Rust 1.97.0. Server: `erp-server.exe` from the sibling `tpt-erp-rust` checkout,
started on `127.0.0.1:3000` with a throwaway secret.

| Check | Command | Result |
|-------|---------|--------|
| POS unit tests | `cargo test -p tpt-app-erp-pos --all-features` | 10 pass (cents parsing, UUID item ids, Money body) |
| Live sale with Money amounts | `POST /pos/sale` with `unit_price`, `tax` and tender `amount` as `{amount, currency}`, and a UUID item id | 200, status `Captured`, subtotal `11.00` |
| Live sale with a non-UUID item id | `POST /pos/sale` with `"item": "ITEM-1"` | 400 "malformed body: invalid character ... at 0". The register now refuses this id before sending |
| GL and WMS contract | `python scripts/contract-test.py` | all contract checks passed, including `GET /wms/waves/{id}` as picker 200 and as viewer 403 |
| Workspace | `cargo test --workspace --all-features`; `cargo clippy --workspace --all-targets --all-features -- -D warnings` | 67 suites pass; clippy clean |

Notes:

- The server's error for a bad item id is "malformed body", which does not name the field. This is
  a server message to improve, not an app fault.
- The server still accepts bare whole-unit integers for POS amounts. Removing that fallback is the
  server's next minor version (A32).

## 2026-12-12, rates in the default build (not applied)

Tried: `default = ["rates"]` in `Cargo.toml` and `enabled_modules = ["gl", "rates"]` in
`tpt-app-erp.toml`, then `trunk build --release` and `bash scripts/wasm-size.sh dist`.

| Result | Value |
|--------|-------|
| Bundle, gzip -9 | 219,646 bytes |
| Baseline (gl only, `scripts/wasm-size-baseline.txt`) | 161,691 bytes |
| Gate limit (+10%) | 177,860 bytes |
| Outcome | FAIL, +36%. Reverted; `rates` stays optional |

The baseline is changed only in a reviewed change (see the baseline file). Shipping `rates` by
default needs that review first, or a smaller rates bundle.

## 2026-12-12, contract run after the placeholder and declaration fixes

Machine: Windows 11, Rust 1.97.0. Server: `erp-server.exe` from the sibling `tpt-erp-rust` checkout,
started on `127.0.0.1:3000` with a throwaway secret; stopped afterwards.

| Check | Command | Result |
|-------|---------|--------|
| Domain contract | `python scripts/domain-contract-test.py <manifest>` | 0 failures, 85 validation notes (exit 0). Malformed-body notes went from 20 to 1 |
| Route check | `python scripts/route-check.py <manifest> <tpt-erp-rust>/examples` | no missing routes across 94 resources (exit 0). Negative case, FSM customers with detail flipped on, reports 1 missing route (exit 1) |
| Tests | `cargo test --workspace --all-features` | 67 suites pass |
| Lints | `cargo clippy --workspace --all-targets --all-features -- -D warnings` | pass |

What changed and why:

- **Contract placeholders.** Text fields labelled as ids ("Vessel id") now get a nil UUID, and date
  fields with a format in their label get a date. The earlier 400 "malformed body" notes came from
  text placeholders in typed id and date fields, so the checks never reached business validation.
  The marina work-order 400 from 2026-12-11 is explained: it was this placeholder, not the server.
- **Declaration bugs found by the contract run.**
  - Subs usage `quantity` was `Kind::Decimal` (sent as a string); the server takes a `u64`. Now `Kind::Number`.
  - Scrap ticket `direction` offered `inbound` and `outbound`; the server accepts `in` and `out`.
  - CMMS work order `kind` and `priority` were free text; now choice fields with the server's values.
  - Reference and date labels now say what to type (for example "Cost code id", "Date (YYYY-MM-DD)").
- **Amounts.** A trailing dot ("5.") is refused on the POS register.

Still not checked:

- Choice and nested JSON shapes. The placeholder for a choice is its first value, and a nested list
  (MES `mrp/explode`, a BOM tree) gets `[]`, which the server refuses. Those creates are notes only.

## 2026-12-12, contract run after the BOM placeholder and the MES demand fix

Same machine and server as the entry above.

| Check | Command | Result |
|-------|---------|--------|
| Domain contract | `python scripts/domain-contract-test.py <manifest>` | 0 failures, 84 validation notes (exit 0). Malformed-body notes: 0 |
| Route check | `python scripts/route-check.py <manifest> <tpt-erp-rust>/examples` | no missing routes across 94 resources |
| Tests and lints | `cargo test --workspace --all-features`; `cargo clippy ... -D warnings` | pass |

What changed:

- JSON fields named `bom` or `root` take one BOM node (the server's `BomNode`) in the placeholder,
  not a list. That removes the last malformed-body note, from `POST /mes/mrp/explode`.
- MES explode `demand` was `Kind::Decimal`; the server takes a `u64`. Now `Kind::Number`. A sweep of
  every decimal-declared field against the server's integer types found no other match by name.
  The sweep matches field names only, so a same-named integer field elsewhere would not show up.

## 2026-12-12, K9 line editor on the generic screens (live line shapes)

Server: `erp-server.exe` from the sibling `tpt-erp-rust` checkout, `127.0.0.1:3000`, throwaway
secret; stopped afterwards. Bodies were built the way the editor builds them: typed cells, money as
`{amount, currency}`, decimal quantities as strings.

| Route | Body | Result | Reading |
|-------|------|--------|---------|
| `POST /ar/invoices` | one line: description, qty, unit price, tax code | 422 "unknown or inactive customer" | the line parsed; the customer is the check that failed |
| `POST /ap/bills` | one line: description, qty, unit cost, tax code | 422 "unknown or inactive vendor" | the line parsed |
| `POST /proc/orders` | one line: item, qty, unit cost | 422 "unknown or inactive supplier" | the line parsed |
| `POST /proc/requisitions` | one line: item, qty, estimated unit cost | 201 | created |
| `POST /oms/orders` | one line: product, sku, qty, unit price | 422 on `created_at` | the lines and total parsed; the generated create route also needs `created_at` from the client (server issue) |

Tests: `cargo test --workspace --all-features` passes (67 suites), including the resource
line tests and a harness test that adds a line to the AR invoice form and checks it is accessible.
Clippy with `-D warnings` is clean.

Not checked live: the procurement receipt action (`ReceiptLineIn`) and the requisition line's
estimate.

## 2026-12-12, K4 money input on the generic forms

Generic `Kind::Money` fields now validate with `tpt_app_erp_core::money::check_amount`: a plain
decimal, at most two significant decimal places, zero allowed, no sign, exponent or separators.
The journal keeps `parse_amount`, which also refuses zero. A rejected value names the field, for
example `Price: At most two decimal places.`, and the body sends `{"amount","currency":"USD"}`
with the normalised text.

Tests: `money_input_tests` in the resource crate (accepts plain amounts, rejects `1e3`, `-5` and
`5.001` with the field name), and `check_amount_allows_zero_but_not_negative_or_loose_input` in
core. `cargo test --workspace --all-features` and `cargo clippy --workspace --all-targets
--all-features -- -D warnings` pass.

Not checked live: the server response to a zero unit price on an optional line.

## 2026-12-12, K3 field errors on the generic forms

`state::check_form` returns every problem with its field key. The generic forms show each
problem next to its own input: the input carries `aria-invalid` and `aria-describedby`, and the
message is a `role="alert"` region with a stable id (`err-{form}-{field}`). A bad value shows as it
is typed. A blank required field shows only after a submit was refused, and a fixed value clears its
message. A server 400 or 422 still shows next to the submit button, with the values kept.

Tests: `every_bad_field_is_reported_against_its_own_key` (resource crate) and
`a_bad_field_shows_its_message_by_the_field_and_clears_when_fixed` (harness, with
`assert_accessible`). Workspace tests, domain tests, clippy with `-D warnings` and `cargo fmt --check`
are clean.

Not checked live: the server's 422 body for a create still does not name a field, so that message
stays at the form rather than beside one field.

## 2026-12-12, K2 filter bar on the generic list screens

A list reads its filters from `{api}/openapi.json` (the document the entity serves, F1) with
`kit::filters::filter_fields`. A choice filter is a select with an "Any" entry; other kinds are text
inputs. The list sends only the filters that are set, percent-encoded, with `page` and `per_page`.
"Apply filters" loads from page 1. If the document cannot be read, the list shows no filter bar and
does not ask again until the tenant changes.

Tests: `set_filters_are_sent_as_encoded_query_parameters` and
`blank_and_undeclared_filters_are_not_sent` (resource crate), and
`a_list_builds_its_filters_from_the_openapi_document_and_sends_the_ones_set` (harness, which checks
the controls by their `aria-label`). Workspace tests, clippy with `-D warnings`, and `cargo fmt
--check` are clean.

Not checked live: a real erp-server's `/ar/customers/openapi.json` response, and the server's
handling of the `name_contains` style parameters from the generic list.

## 2026-12-12, K5 reference picker on the AR invoice and AP bill forms

`Kind::Ref { path, list_key }` marks a reference. The form has a search box (`name_contains` on the
referenced list, the server's substring filter for a text field), a search button, and one
"Choose {code name}" button per match. Choosing a match stores its id in the form; the label stays
only while the form still holds that id. AR invoice `customer` (`/ar/customers`) and AP bill `vendor`
(`/ap/vendors`) use it; both list envelopes are `items`.

Tests: `ref` picker logic in `kit::picker` (search path, record to item, id-only selection), and
`a_reference_is_chosen_from_a_search_and_only_its_id_is_sent` (harness: search, choose, add a line,
create; the request carries `"customer": "c9"` and nothing else). Workspace tests, clippy with
`-D warnings`, and `cargo fmt --check` are clean. `scripts/domain-contract-test.py` compiles; it sends
the nil id for a `ref` field, as it does for other ids.

Not checked live: the server's `GET /ar/customers?name_contains=` response shape and whether the
create route accepts the id the picker stores.

## 2026-12-12, K6 status and state-gated actions on the generic detail

A record's `status` shows as `Status: {state}` on the detail screen. An `Action` with a `from` list
(wire states, snake_case as the server spells them) is offered only from those states; an action with
no list, or a record with no status, keeps the old behaviour. AP bills: submit from `draft`, approve
and reject from `pending_approval`. AR invoices: issue from `draft`, void from `issued`, record payment
from `issued` and `partially_paid` (the server's own payment rule, `examples/ar`).

Tests: `an_action_with_no_states_applies_everywhere_and_one_with_states_only_there` (resource crate) and
`a_record_offers_only_the_actions_that_apply_to_its_status` (harness, a draft and a pending bill).
Workspace tests, clippy with `-D warnings`, and `cargo fmt --check` are clean.

Not checked live: the server's detail response for a bill in each state. The gates depend on the
snake_case spelling the server uses (`examples/ap/src/bills.rs` and `examples/ar/src/invoices.rs`
both set `rename_all = "snake_case"`).

## 2026-12-12, K7 version conflict on the generic edit screens

A save sends `If-Match` with the `ETag` the record was read with. A 412 shows the conflict view
(`CONFLICT_MESSAGE`, with "Reload the record") in place of the save error. Reload re-reads the record
and its version without reseeding the form, so the user's edits stay; the server's current values show
above the form for comparison, and the conflict clears. The next save sends the new version.

Tests: `a_save_sends_the_version_the_record_was_read_with_and_shows_a_stale_refusal` (now checks the
conflict view) and `a_reload_after_a_conflict_keeps_the_edits_and_the_next_save_carries_the_new_version`
(harness: the second save carries `"v4"` and the edited name). Workspace tests, clippy with
`-D warnings`, and `cargo fmt --check` are clean.

Not checked live: a real erp-server's 412 for a stale `PUT` and its `ETag` format on `GET`.

## 2026-12-12, K8 CSV export and import on the generic list screens

Export fetches `GET {api}/export.csv` with the bearer token and the filters that are set, then offers
the text as a `data:text/csv` link with a `download` name (`ar-customers.csv`). Import posts the pasted
text as the body of `POST {api}/import.csv` and reports `{"created": n}` as "n rows created." A blank
paste sends nothing. A 400 from the server shows its message.

Server facts checked in `tpt-erp-rust` (`crates/tpt-erp-macros/src/tpt_api.rs`): the export and import
handlers require a principal, export reads every page, and import validates every row before it writes
but creates rows one at a time and answers `{"created": n}` (201). It gives no per-row errors. axum's
`String` extractor does not check the content type, so the JSON-typed request carries the CSV.

Tests: `the_export_path_for_set_filters_is_encoded_and_has_no_paging`,
`the_download_is_a_csv_data_url_with_the_text_encoded`, and
`the_import_report_is_the_count_of_rows_created` (core); and
`a_list_exports_its_csv_with_the_filters_and_offers_it_as_a_download` and
`pasted_rows_are_imported_and_the_count_is_reported` (harness). Workspace tests, clippy with `-D warnings`,
and `cargo fmt --check` are clean.

Not checked live: a real erp-server's export text and import response.

## 2026-12-12, K10 route links from generic detail screens

`route_table` records the patterns the modules mount (`app::MountedRoutes`), and the generic detail
screen offers `View {label}` for each reference field whose record it has: `link_to` fills
`{path}/:id` (the detail route of the referenced list) and returns a link only if that pattern is mounted.
The AR invoice's customer links to `/ar/customers/{id}`.

Tests: the existing `link_to` tests (core: mounted paths get links, unmounted and empty parameters do
not, values cannot add a path segment) and
`a_reference_on_a_detail_links_to_its_record_only_when_that_screen_is_mounted` (harness: the link is
present when the customers screen is mounted). The harness build mounts every module, so the no-link
case is covered by the `link_to` unit tests rather than by a harness build. Workspace tests, clippy with
`-D warnings`, and `cargo fmt --check` are clean.

Not checked live: nothing here depends on the server. The link does not check the viewer's role; a
viewer who lacks the customers read role gets the screen's own refusal.

## 2026-12-14, closing the remaining local checks (docs check, host tests, wasm size, contract)

Docs check and host tests: `cargo test --test docs` passes (4 tests). `cargo test --workspace` exits 0.

Wasm bundle size before and after the split (spec 13), measured with `trunk build --release` and
`scripts/wasm-size.sh` (`gzip -9 -n`):

| Commit | What it is | Raw bytes | gzip -9 bytes |
|--------|------------|-----------|---------------|
| a0c96b3 | Initial commit: core and gl already split into two crates | 228,465 | 98,713 |
| e49fbee | HEAD of this repo | 386,408 | 162,217 |

The history has no commit before the split. The core and gl crates were split in the initial commit,
so the 98,713 figure is the closest "before" the history holds. The growth since then comes from the
M1 and later code (see the notes in `scripts/wasm-size-baseline.txt`), not from the split itself.
HEAD passes the gate against the 161,691 baseline (+0.3%, limit +10%). The baseline file records
98,077 for the scaffold; this toolchain (rust 1.97.0, trunk on this machine) gives 98,713 for the
same commit.

Server contract, against `erp-server` built from `tpt-erp-rust` master at 08a3627 (run locally, a
throwaway data directory and a test secret):

- `scripts/contract-test.py`: all checks pass (exit 0).
- Domain manifest from `write_the_domain_manifest_when_asked`, then `scripts/domain-contract-test.py`:
  0 failures, 84 validation notes (exit 0).

Not checked: the CI run of the nightly contract workflow, which this check does not replace.

## 2026-12-14, inventory (inv) contract

`scripts/contract-test.py` gained `check_inv` (set `TPT_CONTRACT_INV=0` to skip it). It checks the
routes the inv module calls: stock, items, locations, valuation, moves, and count sheets, with the
role gates (viewer, storekeeper, buyer, no role) and the refusals that come before any record is
needed (unknown item or location, a malformed id, an unknown sheet).

Result: `python scripts/contract-test.py` against a local `erp-server` built from tpt-erp-rust master
at 08a3627 passes every check (exit 0).

Finding for the server (not changed here): `POST /inv/items` reads the JSON body before it checks
the role, and its create body must include the server-set audit fields (`created_at`,
`updated_at`, `created_by`, `updated_by`). Without them every caller gets a 422 with
"missing field `created_at`", so the check sends a complete body to reach the 403. The same
ordering probably applies to the other generated create routes. The domain contract's
"validation notes" for creates may be hiding these 422s, so they do not show that the role check
ran. Worth a look in `tpt-erp-macros` (`tpt_api.rs`, the create handler) before the next server release.

## 2026-12-14, audit fields are optional on create (fix for the inv finding above)

Change in tpt-erp-rust (uncommitted on master): every `#[audit] created_at` and `updated_at` field
(42 fields across 13 files, the examples and the CLI scaffold template) now has `#[serde(default)]`,
so a create body without them is read and the server stamps them. The derive's doc example shows the
attribute. Regression test: `create_without_audit_fields_is_stamped_by_the_server`
(`crates/tpt-erp-macros/tests/tpt_entity_api.rs`); the entity API tests pass 16 of 16.

Checks after the change, against a local `erp-server` built from tpt-erp-rust:

- `cargo test --workspace --no-fail-fast`: 181 test binaries, 743 tests, exit 0.
- `scripts/contract-test.py`: all checks pass (exit 0). The inv viewer check now sends a body without
  the audit fields and gets 403.
- `scripts/domain-contract-test.py` on the same manifest: 0 failures, 84 validation notes (unchanged).

Still open, found while re-running: 13 of the domain notes are `missing field id`. The placeholder
create bodies in `domain-contract-test.py` do not send an `id`, and the server takes the id from the
body. That is the script's gap, not a server bug, and it hides whether those routes reach their role
check. Fix: have the script send a UUID `id` in each create body, then re-read the notes.

## 2026-12-14, domain contract sends an id on creates (follow-up to the audit fix)

`scripts/domain-contract-test.py` now sends a fresh UUID `id` in each create body, because the server
takes a created record's id from the body. Run against the same local `erp-server` (tpt-erp-rust
master at 08a3627 with the audit-field change): 0 failures, 71 validation notes (down from 84). The 13
`missing field id` notes are gone. The remaining notes are business refusals from the route
(for example "an account needs a name", "unknown or inactive customer"), so the body reached the role
check and the validation. One note is a JSON placeholder rejected by `POST /tms/geofences` (400,
"fence: expected value"), which is the script's placeholder for a geometry field, not a server fault.

## 2026-12-14, geofence placeholder and a viewer refusal on every domain create

`scripts/domain-contract-test.py` changed in two ways:

- The `fence` placeholder for `POST /tms/geofences` is now a circle (`{"Circle": {"center", "radius_m"}}`).
  The route accepts it, so the 400 note from the earlier run is gone.
- Each create is now also sent with a token holding only the `viewer` role, and must get 403. The
  one exception is `/oms/orders`, listed in `CUSTOMER_CREATES` with its reason: the OMS
  `CustomerAuth` policy lets any principal without a staff role place an order, by design.

Run against the local `erp-server` built from tpt-erp-rust master at 08a3627 (with the audit-field
change): `checked 169 collection call(s) across 94 resource(s); 92 create(s) checked for a viewer
refusal`, 0 failures, 70 validation notes.

The first run of the viewer check found the `/oms/orders` 201 described above (it was the only
create a viewer could make). That is the design, so it is recorded as an exception, not a server fix.

Not checked: positive role checks (that the write role is accepted) and the create routes that take
a role other than `viewer` to refuse, such as a read-only `storekeeper`. The manifest does not carry
the write roles, so the script cannot name them yet.

## 2026-12-14, write roles in the domain manifest, and two app role lists aligned with the server

`tests/domain_modules.rs` (the manifest writer) now records `read_roles` and `write_roles` for every
resource, from each module's `Resource`. Every creatable resource has write roles, and each includes
`admin`. `read_roles` is empty for every resource: the server gates reads per module, not per resource.

`scripts/domain-contract-test.py` now uses the write roles, on top of the viewer refusal:

- a holder of a non-admin write role is not refused (401 or 403);
- a holder of a role that writes only other resources is refused with 403.

The first run found two places where the app's role list did not match the server:

- `con` subcontracts: the app required `contracts_admin`; the server (construction `CONTRACTS_ROLES`)
  requires `contracts`. The app now uses `["contracts", "admin"]`.
- `re` maintenance: the app allowed `tenant`; no server handler in the property module grants it, and
  `create_maintenance` requires `MANAGE_ROLES` (`property_manager`, `admin`). The app now uses the
  manager list. `docs/domains/re.md` (section 3, `/re/maintenance-requests`: "tenant or manager") still
  says tenants can raise requests. That is a product decision to confirm; until then the server and
  the app follow the server.

Results, against the local `erp-server` built from tpt-erp-rust master at 08a3627:

- `scripts/domain-contract-test.py`: `checked 169 collection call(s) across 94 resource(s); 92 create(s)
  checked for a viewer refusal`, 0 failures, 70 validation notes.
- `cargo test --workspace --all-features` in tpt-app-erp-rust: 67 test binaries, all ok.

## 2026-12-14, tenant maintenance question (recommendation followed)

Recommendation taken: tenants do not raise maintenance requests in v1. The server (`MANAGE_ROLES`) and
the app already grant only the manager roles. `docs/domains/re.md` now says so, and says that tenant
self-service needs a customer-facing sign-in, which v1 does not have. No server or app change.

## 2026-12-14, oms returns queue (server and app)

Server (tpt-erp-rust, `examples/oms/src/operations.rs`): `GET /oms/returns` lists the return records
(`{"items": [...], "total": n}`) and `GET /oms/returns/{id}` reads one (404 when unknown). Both are staff
only, as the return steps are. Test: `the_return_queue_is_staff_only_and_a_return_is_read_by_id`.

App (`crates/tpt-app-erp-oms/src/lib.rs`): a Returns resource with list and detail, and three steps:
Authorise (from Requested), Record received (from Authorized), Issue refund (from Received). The refund
label is "Issue refund" so the word does not clash with the refund column. Test:
`a_return_offers_only_the_steps_its_state_allows` (tests/domain_modules.rs).

Not built: rejecting a return (the server has no reject route), and requesting a return from an order.
The server's request body is a bare array of lines that each carry a `unit_price`, but the generic action
form posts an object, so that step needs a server change (accept `{"lines": [{sku, qty}]}` and price the
lines from the order) before it can be a generic action. The backorder fulfil screen is also not built.

Checks: `cargo test --workspace --all-features` in tpt-app-erp-rust: 67 test binaries, all ok.
`scripts/contract-test.py` and `scripts/domain-contract-test.py` against the rebuilt local server: all
pass, the domain check now covers 95 resources and 170 collection calls, with 0 failures.
`cargo test --workspace --no-fail-fast` in tpt-erp-rust after the oms change: 181 test binaries, 744 tests, exit 0.

## 2026-12-14, request a return from a shipped order (server change and app action)

Server (tpt-erp-rust, `examples/oms/src/operations.rs`): `POST /oms/orders/{id}/returns` now takes
`{"lines": [{"sku", "qty"}]}`. The old bare array with a client `unit_price` is gone. Each line is priced
at the order's own unit price, so the refund matches the order. A SKU that is not on the order is 422, as
before. Tests: `a_return_is_priced_at_the_orders_unit_price` (2 of 3 units at 10 refund 20) and the
existing return tests, whose helper now sends the new shape.

App (`crates/tpt-app-erp-oms/src/lib.rs`): "Request return" is an order action from status Shipped, with a
lines editor for SKU and quantity. It is staff only, as the resource's write roles are; customers placing a
return from the storefront still needs a customer-facing path, which the v1 app does not have. Test:
`a_shipped_order_offers_a_return_and_a_cart_does_not`.

Checks: the oms server tests pass (31 unit tests and the integration tests); the app test
`a_shipped_order_offers_a_return_and_a_cart_does_not` passes. Both contract scripts pass against the
rebuilt local server (contract: all checks; domain: 95 resources, 170 collection calls, 0 failures).

## 2026-12-14, backorder fulfilment (server and app)

Server (`examples/oms/src/operations.rs`): `POST /oms/backorders/fulfill` takes `{"lines": [{"sku", "qty"}]}`.
Each line is priced from the product's catalog price (`ProductRowFilter` by sku), so the client sends no
money. A SKU not in the catalog is 422 "a backordered SKU is not in the catalog"; a zero quantity is 422.
Test: `backorder_lines_are_priced_from_the_catalog_and_must_be_in_it`.

App: the oms module has a create-only "Backorders" resource whose form posts to the fulfil endpoint, with
lines of SKU and quantity. To make it reachable, the resource crate's nav now links a resource that has no
list but can be created to its form, for the roles that may create (test
`a_create_only_resource_links_to_its_form_for_its_writers`). The app test
`a_backorder_fulfilment_is_posted_with_its_lines_and_offered_to_staff_only` checks the post shape and the
write roles.

Checks: the oms server tests pass; both contract scripts pass against the rebuilt local server (contract: all
checks; domain: 96 resources, 171 collection calls, 93 creates checked for a viewer refusal, 0 failures).

## 2026-12-14, ar ageing report (read-only screen)

`crates/tpt-app-erp-ar/src/ageing.rs`: the ageing report reads `GET /ar/ageing` and shows the overall
buckets, the total open, and each customer with a balance by bucket. Read only; the server computes
every figure. The module is a `Composite` next to the resource screens (`ar::module()`), so the nav
gains "Ageing" for the roles that read it (`viewer`, `biller`, `collector`, `admin`, as the server's
`READ_ROLES`). The crate now depends on `serde` and `serde_json` (workspace versions).

Tests: unit tests in `ageing.rs` (a customer's row has its name, five buckets and total; the server shape
decodes; a malformed body is a decode error) and `the_ageing_report_shows_each_customer_by_bucket_and_the_totals`
(tests/domain_modules.rs: the as-of date, the total, the empty case, and the accessibility check on the
loaded screen). The harness does not read table cells, so the row content is covered by the unit test.

Not built: the customer statement (`/ar/customers/:id/statement`).

## 2026-12-14, ar customer statement (read-only screen)

`crates/tpt-app-erp-ar/src/statement.rs`: the screen at `/ar/customers/:id/statement` loads
`GET /ar/customers/{id}/statement` on "Load statement" and shows the customer's name, the balance owed, the
invoices (number, dates, status, total, balance) and the credit notes. Drafts and cancelled invoices are
left out by the server. The screen shows a statement only when its customer id matches the route, so a
statement loaded for one customer does not appear under another's route. A missing or null field is an
empty cell. The module has no nav link: it is reached from a customer, and the customer record does not
link to it yet.

Tests: unit tests in `statement.rs` (an invoice row, empty cells for null fields, decode, malformed body) and
`a_customers_statement_lists_its_invoices_and_credit_notes_and_what_it_owes` (tests/domain_modules.rs: the
name, balance, credit-note heading, accessibility, one request, another customer's statement not shown, and
the empty case).

Not built: a link from the customer record to its statement.

## 2026-12-14, oms reject a requested return

Server (tpt-erp-rust d49e4cc): `POST /oms/returns/{id}/reject` (staff) moves a requested return to
`Rejected` and its order to `ReturnRejected`. Only a requested return is accepted; an authorised or
received one gets 409, because a reject there would have to undo stock or a refund and that rule is
not decided. No stock moves and no refund is posted.

App (tpt-app-erp-rust 0fe53da): the Returns queue offers Reject on a requested return only.

Checks: `cargo test -p oms` in tpt-erp-rust passes (34 tests, 1 ignored); `cargo clippy -p oms
--all-targets -- -D warnings` is clean. In this repo, `cargo test --all-features --test domain_modules
return` passes (the state test covers the Reject step per state).

Not built: rejecting an authorised or received return.

## 2026-12-14, ap ageing report (read-only screen)

`crates/tpt-app-erp-ap/src/ageing.rs`: the payables ageing report reads `GET /ap/ageing` and shows the
overall buckets, the total open, and each vendor with a balance by bucket. Read only; the server computes
every figure. The module is now a `Composite` (`ap::module()`), so the nav gains "Ageing" for the roles the
server's `READ_ROLES` names (`viewer`, `ap_clerk`, `approver`, `treasurer`, `admin`).

The screen is a copy of the AR ageing module with the vendor names and AP roles. The two are not shared
yet: extract one generic report when a third ageing report needs the same code.

Tests: unit tests in `ageing.rs` (a vendor's row, the server shape, a malformed body) and
`the_payables_ageing_shows_each_vendor_by_bucket_and_the_totals` (tests/domain_modules.rs: the as-of date,
the total, the empty case, and accessibility). `cargo clippy -p tpt-app-erp-ap --all-targets -- -D warnings`
is clean.

Not built: the approval queue and the match panel.

## 2026-12-14, gl trial balance (read-only screen)

The trial balance reads `GET /gl/trial-balance` (the server's path, from `examples/gl/src/http.rs`; the
GL doc row used to say `/gl/reports/trial-balance`, now corrected) and shows the server's `balanced`
answer, its total debits and credits, and each account's code, name, type, debits, credits and balance.
The screen sums nothing; it shows what the server computed. The screen is at `/gl/reports/trial-balance`,
reached from a new nav link "Trial balance" for the roles the server's `READ_ROLES` names (`accountant`,
`viewer`, `admin`). "Refresh" reloads it.

Tests: the core decoder (2 unit tests) and five screen tests in `tests/gl_screens.rs`: a balanced ledger
shows the balanced line, the totals and a row, and loads once on first view; an unbalanced ledger says so
and shows the server's totals; Refresh loads again; a role outside the report roles is refused and sends
no request; a server failure shows the fixed message. `cargo test --all-features --test gl_screens` passes
(38 tests). `cargo clippy -p tpt-app-erp-gl -p tpt-app-erp-core --all-targets -- -D warnings` is clean.

Not built: the income statement, the balance sheet and the periods screen.

## 2026-12-14, gl income statement and balance sheet (read-only screens)

The income statement reads `GET /gl/reports/income-statement` and shows the server's rows (account, type,
amount) and totals (revenue, expense, net income). The balance sheet reads `GET /gl/reports/balance-sheet`
and shows the server's `balanced` answer, its totals, and three sections (assets, liabilities, equity) with
each account's code, name, type and balance. Neither screen sums anything. Both are at
`/gl/reports/income-statement` and `/gl/reports/balance-sheet`, each with a nav link and a Refresh button,
for the roles the server's `READ_ROLES` names (`accountant`, `viewer`, `admin`). The three report loaders
now share one helper, `load_report`, in `state.rs`.

Tests: the core decoders (3 unit tests) and six screen tests in `tests/gl_screens.rs`: the income statement
shows its totals and rows; an empty one says there are no postings; a balanced sheet shows the balanced
line and each section, with "No liabilities accounts." for an empty section; an unbalanced sheet says so;
a role outside the report roles is refused both reports and sends no request; a server failure shows the
fixed message on both. `cargo test --all-features --test gl_screens` passes (44 tests).
`cargo clippy -p tpt-app-erp-gl -p tpt-app-erp-core --all-targets -- -D warnings` is clean.

Not built: the periods screen.

## 2026-12-14, gl periods screen (close status and moves)

The periods screen reads `GET /gl/periods` and shows each period's name and status. The server's list
has `name` and `status` only; the name is the route id, so the doc row now says so (it used to list an `id`
the server never sends). Each period offers the close moves its status allows, from an advisory table in
`tpt-app-erp-core` (`next_period_statuses`), which follows the close graph in `examples/gl/src/close.rs`.
A move posts `{"to": status}` to `POST /gl/periods/{name}/transition`. On success the list reloads; a
refused move (for example closing an unbalanced ledger) shows the server's reason beside the list.
The move buttons show only for the posting roles (`accountant`, `admin`); the screen is readable for
the report roles. The server checks every move.

Tests: the core tests (`the_advisory_steps_match_the_server_close_graph` checks the eight edges of the
close graph; the list envelope and move body decode) and five screen tests in `tests/gl_screens.rs`: the
accountant sees only the moves each status allows; a viewer sees no move; a move posts the body and reloads
the list; a refused move shows the server's reason; a role outside the report roles is refused without a
request. `cargo test --all-features --test gl_screens` passes (49 tests).
`cargo clippy -p tpt-app-erp-gl -p tpt-app-erp-core --all-targets -- -D warnings` is clean.

Not built: a guard against a second move while one is in flight (a double click sends two moves; the
server answers the second with 409). Period names go into the route as they are; a name with a character
that needs escaping would need encoding first.

## 2026-12-14, subs metrics (read-only screen)

`crates/tpt-app-erp-subs/src/metrics.rs`: the metrics screen reads `GET /subs/metrics` and shows the monthly
recurring revenue (a money value), the active subscription count, and churn (the server's cancelled share
of all subscriptions, as a fraction, shown here as a percentage with one decimal). Read only; the server
computes every figure. The module is a `Composite` (`subs::module()`), so the nav gains "Metrics" for the
roles the server's `VIEW_ROLES` names (`viewer`, `support`, `invoicing_admin`, `admin`).

The screen is the third read-only report built the same way (AR ageing, AP ageing, this one). Each copies the
request helper and state; extract a shared report helper when the next one needs it.

Tests: unit tests in `metrics.rs` (churn as a percentage, churn that is not a number, the server shape, a
malformed body) and `the_subscription_metrics_show_mrr_the_active_count_and_churn` (tests/domain_modules.rs:
the MRR, the count, the churn line, accessibility, one request). `cargo clippy -p tpt-app-erp-subs
--all-targets -- -D warnings` is clean.

Not built: the billing-run results (`GET /subs/invoicing-runs/{id}`).

## 2026-12-15, crm pipeline and forecast, and role alignment (crm, rent)

The pipeline screen (`/crm/pipeline`) reads `GET /crm/pipeline` and shows each stage's name, deal count and
amount, in pipeline order. The forecast screen (`/crm/forecast`) reads `GET /crm/forecast` and shows the
weighted forecast, the open amount and the open deal count. Both are read only; the server computes every
figure. The screens are for `sales_manager` and `admin`, the server's `MANAGER_ROLES`, with nav links for
both. The board (K6) is not built.

Role alignment found while building this. The app's CRM role lists named `manager`, which the server never
grants, and left out `sales_manager`, so a sales manager who was not an admin was refused writes the server
allows. They now match the server: reps and sales managers write accounts, leads and deals; only sales
managers and admins move and win deals. The rent app had the same mismatch: its agent lists named `manager`
and left out `rental_manager`. They now match the server's `AGENT_ROLES`, and the rent doc rows follow.
The nurs app's roles already match its server.

Tests: unit tests in `pipeline.rs` (the stage list, the forecast, money that is not money, malformed bodies);
in `tests/domain_modules.rs`: `a_sales_manager_reads_the_pipeline_by_stage_and_the_forecast` (reads the grid
rows, the forecast text, accessibility), `a_pipeline_with_no_deals_says_so`,
`a_rep_is_refused_the_pipeline_and_the_forecast_and_sends_nothing`, `the_crm_write_roles_match_the_server_roles`
and `the_rent_write_roles_match_the_server_roles`. `cargo clippy -p tpt-app-erp-crm --all-targets -- -D warnings`
is clean.

Not built: the pipeline board (K6). The deal detail screen is also still open.

## 2026-12-15, tms stop scorer (form) and a 503 message in the core

The stop scorer at `/tms/score` checks that the stop id is filled in and the weight is a whole number, then
posts `{stop, weight}` to `POST /tms/dispatch/score`. It shows the score (`Stop s1 scores 42.`) or the
server's message. The screen is for `dispatcher` and `admin`, the roles the server checks (the TMS doc said
no role was checked; that note was stale, and the doc row now says what the server does).

The core gains `ApiError::Unavailable(message)` for a 503. Before this, a 503 became `Unexpected(503)` and
the server's message was lost, so a missing dispatch plugin showed only a status code. The variant keeps the
server's message, shows it, and counts as retryable by hand, like a 500 or a network failure.

Tests: the core error mapping (the 503 keeps its message, shows it, and is retryable); the scorer decoder
(two unit tests); and four integration tests in `tests/domain_modules.rs`: a dispatcher scores a stop and the
body is sent with the weight as a number; a 503 shows the server's message; a weight that is not a whole
number is refused without a request; a viewer is refused the form. `cargo clippy -p tpt-app-erp-tms -p
tpt-app-erp-core --all-targets -- -D warnings` is clean.

Not built: the trip screens, the map view and the live position feed.

Also found and not built: the MES OEE report. The doc gives `GET /mes/machines/{id}/oee`, but the server has
only the pure `ProductionRun::oee` function (tpt-erp-rust `examples/mes/src/oee.rs`) and no route serves it, so
there is no endpoint for a screen to read. That needs a server route first.

## 2026-12-15, re arrears report (read-only screen)

The arrears screen at `/re/arrears` reads `GET /re/arrears`, the server's list of leases whose charges exceed
their payments, each with its balance owed. The screen shows the count and a table of lease and balance. The
server computes every balance. The roles are the server's `PORTFOLIO_ROLES` (`viewer`, `property_manager`,
`bookkeeper`, `admin`); the RE doc row said "SignedIn", which is now corrected. The lease id is shown as sent;
there is no link to the lease yet.

Tests: unit tests in `arrears.rs` (the server shape, an empty list, a malformed body) and three integration
tests in `tests/domain_modules.rs`: the list shows the count and each lease's balance, an empty list says no
lease is in arrears, and a tenant is refused without a request. `cargo clippy -p tpt-app-erp-re
--all-targets -- -D warnings` is clean.

Not built: the occupancy calendar and the owner statement.

## 2026-12-15, cmms backlog (read-only screen)

The backlog at `/cmms/backlog` reads `GET /cmms/backlog`: the count of open work orders (not closed or
rejected), the count by priority, and the open order ids. The screen shows the total and two tables. The
server computes the counts. The roles are the server's `PLANNER_ROLES` (`planner`, `admin`), as the doc says.

The doc's downtime part is not built: the server's backlog reply has no downtime field, so there is nothing
to show. The technician's handheld list is also not built.

Tests: unit tests in `backlog.rs` (the server shape and a malformed body) and two integration tests: a planner
sees the total, the priority counts and the order ids; an empty backlog says so, and a viewer is refused.
`cargo clippy -p tpt-app-erp-cmms --all-targets -- -D warnings` is clean.

Tests: unit tests in `register.rs` (the server shape and a malformed body) and two integration tests in
`tests/domain_modules.rs`: an accountant sees the totals and each category row; an empty register says so.
The register also uses the new shared `kit::report::Report` helper (core `kit/report.rs`); the other report
screens have not moved onto it yet.
`cargo clippy -p tpt-app-erp-fa -p tpt-app-erp-core --all-targets -- -D warnings` is clean.

Nurseries availability (2026-12-15): the availability view `/nurs/availability` is built in `availability.rs`, on
the shared `kit::report::Report` helper. A typed date (YYYY-MM-DD) is sent as `from`; a bad date is refused without a
request. Tests: unit tests for the server shape, the date check and the plain-text cells; in `tests/domain_modules.rs`,
a grower sees the batch rows for the typed date, a bad date sends nothing, and a role outside the list is refused.
`cargo clippy -p tpt-app-erp-nurs -p tpt-app-erp-core --all-targets -- -D warnings` is clean.
Still open: the bench and bay map and the grower's handheld round.

Scrap stock and QMS lot trace (2026-12-15): `/scrap/stock` (`crates/tpt-app-erp-scrap/src/stock.rs`) lists stock by material
with kilograms and cost, on the shared `kit::report::Report` helper; the server row has no bay, so the screen lists by
material only. `/qms/trace` (`crates/tpt-app-erp-qms/src/trace.rs`) takes a lot or subject (percent-encoded in the query),
lists its inspections and non-conformances, and shows the server's 404 as "That item was not found."; an empty subject is
refused without a request. Tests: unit tests for each decode shape; in `tests/domain_modules.rs`, the stock list, the empty
stock, a refused role; the lot trace, the 404, the empty subject and a refused role.
`cargo clippy -p tpt-app-erp-scrap -p tpt-app-erp-qms --all-targets -- -D warnings` is clean.

Rent availability check (2026-12-15): `/rent/availability` (`crates/tpt-app-erp-rent/src/availability.rs`) takes a
resource id and a window (both ends, UTC date and time, percent-encoded in the query). It shows "free" or the count of
overlapping bookings with a grid of them. The server's 422 message (for example, the window ends before it starts) is
shown as sent. The live check on the new-booking form is still open. Tests: unit tests for the free and busy answers and
the decode error; in `tests/domain_modules.rs`, the busy answer with its grid, the 422 message, and a refused role.
`cargo clippy -p tpt-app-erp-rent --all-targets -- -D warnings` is clean.

RE owner statement (2026-12-15): `/re/owners/:id/statement` (`crates/tpt-app-erp-re/src/owner.rs`) loads the owner's
properties count, charged, received and balance owed, on the shared `kit::report::Report` helper. The screen shows a
statement only when its owner is the one in the route. The server's 403 (an owner asking for someone else's) shows the
core's refusal text, not the server's own words; the server's 404 (no property for that owner) shows the core's not-found
text. Tests: unit tests for the decode and the money text; in `tests/domain_modules.rs`, an owner sees the statement, a
different owner's is not shown under the route, and a refused owner or a tenant is refused.
`cargo clippy -p tpt-app-erp-re --all-targets -- -D warnings` is clean.

PSA approvals, FSM invoicing and my jobs (2026-12-15): `/psa/approvals` (`crates/tpt-app-erp-psa/src/approvals.rs`) lists
the submitted timesheets (the server sends every consultant's to an approver) with approve and reject per row; a
successful action reloads the list, and a failed one shows the server's text where it has some. `/fsm/invoicing`
(`crates/tpt-app-erp-fsm/src/invoicing.rs`) lists the completed jobs with an invoice action; the server answers 409 for a
job that is not completed. `/fsm/my-jobs` (`crates/tpt-app-erp-fsm/src/my_jobs.rs`) lists the signed-in technician's
jobs, which the server limits to their own. The shared job list is in `jobs.rs`. Tests: unit tests for the decodes; in
`tests/domain_modules.rs`, the approver's list, approve and reload, a consultant refused; the office invoice, the
technician's list, and a technician refused the invoicing screen.
`cargo clippy -p tpt-app-erp-psa -p tpt-app-erp-fsm --all-targets -- -D warnings` is clean.

Proc approval queue (2026-12-15): `/proc/approvals` (`crates/tpt-app-erp-proc/src/approvals.rs`) lists the submitted
requisitions (the server sends every requester's to an approver) with approve and reject per row. A successful action
reloads the queue; a failed one shows the server's text where it has some, or the core's text. Purchase orders awaiting
approval are not in the queue yet. Tests: the decode and a malformed list in the crate; in `tests/domain_modules.rs`, the
approver sees the submitted requisition and not the draft, approve posts and reloads, and a requester is refused.
`cargo clippy -p tpt-app-erp-proc --all-targets -- -D warnings` is clean.

AP bill approval queue (2026-12-15): `/ap/approvals` (`crates/tpt-app-erp-ap/src/approvals.rs`) lists the bills whose status
is pending approval, each with approve and reject; a successful action reloads the list, and a failed one shows the
server's text where it has some. Bank-change approval is not in the queue. Tests: the decode and a malformed list in the
crate; in `tests/domain_modules.rs`, the approver sees the pending bill and not the draft, approve posts and reloads, and an
AP clerk is refused. `cargo clippy -p tpt-app-erp-ap --all-targets -- -D warnings` is clean.

CRM deal board (2026-12-15): `/crm/board` (`crates/tpt-app-erp-crm/src/board.rs`) lists the deals in one column per stage,
in pipeline order, with the owner and probability. A rep, sales manager or admin sees a move button per other stage for
each deal; a viewer sees the board without them. A move posts `{"to": stage}` and reloads the board on success; a refused
move shows the server's text where it has some. Tests: the decode and a malformed list in the crate; in
`tests/domain_modules.rs`, a rep sees the stage columns and moves a deal (the body names the stage), and a viewer sees the
board with no move buttons. `cargo clippy -p tpt-app-erp-crm --all-targets -- -D warnings` is clean.

Aqua daily round (2026-12-15): `/aqua/daily` (`crates/tpt-app-erp-aqua/src/daily.rs`) lists each batch with its live count
and mean weight, and three entries per batch: feed (kilograms), deaths, and a weighed sample (count and mean grams). Each
posts to its own route; a box that is not a number is refused on screen and nothing is sent. The server's refusal (for
example, deaths above the live count) is shown as sent. An accepted entry reloads the batch list. Tests: unit tests for
the request each record builds and the refusals; in `tests/domain_modules.rs`, the technician sees the batch, records feed
(the body carries kilograms), a bad death count sends nothing, and a viewer is refused.
`cargo clippy -p tpt-app-erp-aqua --all-targets -- -D warnings` is clean.

Brew lot trace (2026-12-15): `/brew/lots/:lot` (`crates/tpt-app-erp-brew/src/trace.rs`) loads the lot's trace from
`/brew/lots/{lot}/trace` and shows its batch and status, its recipe (or that there is none on record), the vessels it
passed through and the number of readings. A trace is shown only under the lot in the route. The server's 404 shows the
core's not-found text. Tests: unit tests for the decode, including a null recipe; in `tests/domain_modules.rs`, the cellar
user sees the trace under its own lot and not another's, a missing lot shows the not-found text, and a sales user is
refused. `cargo clippy -p tpt-app-erp-brew --all-targets -- -D warnings` is clean.

MES unit detail (2026-12-15): `/mes/wip/:id` (`crates/tpt-app-erp-mes/src/unit.rs`) loads one unit from `GET /mes/wip/{id}`
and shows its state, its rework cycles, whether it has reached a terminal state, and its defects. A unit is shown only
under its own route. The server's 404 shows the core's not-found text. The unit actions are not on the screen yet. Tests:
unit tests for the decode, with and without defects; in `tests/domain_modules.rs`, the operator sees the unit under its own
route and not another's, a missing unit shows the not-found text, and a sales user is refused.
`cargo clippy -p tpt-app-erp-mes --all-targets -- -D warnings` is clean.

Subs billing screen (2026-12-15): `/subs/billing` (`crates/tpt-app-erp-subs/src/billing.rs`) starts a billing run
(`POST /subs/invoicing-runs`, which answers with the run id) and shows its result, or loads an earlier run by its id
(`GET /subs/invoicing-runs/{id}`). The result shows the number of invoices raised and the subscriptions that could not be
billed with their reasons, and lists each invoice's amount and period. Billing admin and admin only. Tests: unit tests for
the decode and the money text; in `tests/domain_modules.rs`, a billing admin starts a run and sees the invoice count, the
failure reason and the grid rows, and a support user is refused. `cargo clippy -p tpt-app-erp-subs --all-targets -- -D warnings` is clean.

TMS driver hours (2026-12-15): `/tms/drivers/:id` (`crates/tpt-app-erp-tms/src/hours.rs`) loads `GET /tms/drivers/{id}/hours`
and shows driving and on-duty time used and left, whether a rest break is due, and compliance. It is gated only by sign-in;
the server answers 403 for a driver who is not the one asked for, and 404 for an unknown driver. Its text is shown as the
core sends it.

Decision (for review): `/tms/drivers/:id` is the hours and duty screen in tms.md section 5, so the driver edit form
moved to `/tms/drivers/:id/edit` (the drivers resource keeps its list, create and save). The same was done for the CRM deal
edit form (`/crm/deals/:id/edit`), so `/crm/deals/:id` can be the deal detail. Tests: unit
tests for the decode and the clock format; in `tests/domain_modules.rs`, a dispatcher sees hours only under the driver in
the route, and a refused driver sees the refusal. `cargo clippy -p tpt-app-erp-tms --all-targets -- -D warnings` is clean.

Rent returns and TMS driver hours (2026-12-15): `/rent/returns` (`crates/tpt-app-erp-rent/src/returns.rs`) loads the bookings
and keeps the checked-out ones whose hire ends today (UTC date from the device clock; a return due late in the day may show
the next day). `/tms/drivers/:id` (`crates/tpt-app-erp-tms/src/hours.rs`) is covered in the TMS entry above. Tests: the returns
filter and the date conversion in unit tests; in `tests/domain_modules.rs`, an agent sees only the return due today, and a
sales user is refused. `cargo clippy -p tpt-app-erp-rent -p tpt-app-erp-tms --all-targets -- -D warnings` is clean.

PSA project budget (2026-12-15): `/psa/projects/:id/budget` (`crates/tpt-app-erp-psa/src/budget.rs`) loads the budget, the
amount used so far and what remains, as money. The answer does not name its project, so the screen remembers which project
it asked for and shows the figures only under that route. Tests: the decode and the money text; in
`tests/domain_modules.rs`, a finance user sees project p1's budget under p1's route and not under p2's, and a sales user is
refused. `cargo clippy -p tpt-app-erp-psa --all-targets -- -D warnings` is clean.

Proc receiving (2026-12-15): `/proc/receive` (`crates/tpt-app-erp-proc/src/receive.rs`) lists the open purchase orders
(approved or partly received) with their lines, and for each one takes a line number, a quantity and an optional lot. A
line or quantity that is not a number is refused on screen and nothing is sent. A receipt posts `{"lines": [...]}` and
reloads the orders on success. The server's over-receipt refusal is shown as sent. Not built: barcode entry, and the
`client_ref` the server uses to replay a repeated receipt, so a double tap is not yet guarded beyond disabling the button
while a receipt is in flight. Tests: unit tests for the open statuses, the receipt body and the refusals; in
`tests/domain_modules.rs`, a receiver receives a line (the body names it), a bad line sends nothing, a closed order is not
listed, and a viewer is refused. `cargo clippy -p tpt-app-erp-proc --all-targets -- -D warnings` is clean.

CRM deal detail (2026-12-15): `/crm/deals/:id` (`crates/tpt-app-erp-crm/src/deal.rs`) loads the deal (`GET /crm/deals/{id}`)
and the activities (`GET /crm/activities`), and shows the deal's stage, amount, probability, close date and owner, then the
calls, notes and tasks logged against that deal. Only the deal in the route is shown. The deal edit form is at
`/crm/deals/:id/edit`. Tests: unit tests for the decodes; in `tests/domain_modules.rs`, a rep sees the deal and its own
activity and not another deal's, a missing deal shows the not-found text, and a finance user is refused.
`cargo clippy -p tpt-app-erp-crm -p tpt-app-erp-tms --all-targets -- -D warnings` is clean.
