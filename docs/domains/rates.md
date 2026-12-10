# Rates and fees: customer-editable pricing rules

Cross-cutting design. Not a domain. Applies to every domain that charges, discounts, taxes or
deducts. Status: design draft, 2026-12-05. Server side is PROPOSED (ask A34). Shared-kit piece K15.

## 1. The problem
Every domain has fees and rates: late fees (`ar`, `re`), rental and berth rates (`rent`, `marina`),
discounts and shipping (`oms`, `pos`), plan tiers (`subs`), retention (`con`), price lists and
deductions (`scrap`), excise (`brew`), haulage (`tms`), project rates (`psa`). Each customer wants
different ones: a flat fee here, a percentage there, a tier above a threshold. If each permutation
is code, the maintainer carries every customer's variation.

Goal: a customer changes a fee or rate by editing **data**, with no release and no code from you.
Code (a Wasm plugin) is for the rare case data cannot express.

## 2. What the server has today (verified 2026-12-05)
| Fact | Source |
|------|--------|
| Tax rates are an effective-dated table keyed by jurisdiction, tax type and date, so a 2020 sale uses the 2020 rate. | `examples/gl/src/tax.rs:64-70`, `:102` |
| That table is built in Rust. A row's note is `&'static str`, so rows cannot be loaded from edited data at run time. | `examples/gl/src/tax.rs:50-58` |
| The sample tax plugin hardcodes basis points per jurisdiction string. | `examples/plugins/tax/src/lib.rs` |
| POS pricing and OMS promotions are Wasm plugins that return a discounted amount in cents. | `examples/pos/src/pricing.rs:121`, `examples/oms/src/promo.rs:121` |
| Plugins are computation-only and hot-swappable per client, with no I/O. | `examples/plugins/*/README.md` |

So today a customer can change a rate only by writing and compiling a plugin. The point-in-time idea
is right and should be generalised. The storage and the editing are what is missing.

## 3. Design: three layers
1. **Rate cards (data).** A named card holds ordered rules and has immutable, effective-dated
   versions. A customer edits these through the app. This covers most cases.
2. **Conditions (data, no scripting).** A rule applies when facts match: equals, in a list, a range,
   or a date window. There is no expression language in v1.
3. **Plugin (code).** A card can name a Wasm plugin that runs after the rules, receiving the rule
   result and the facts. It is the escape hatch for logic data cannot express. The sandbox and
   hot-swap already exist.

### 3.1 Rule kinds
| Kind | Meaning | Example |
|------|---------|---------|
| flat | a fixed amount | $25 late fee |
| percent | a percentage of a named base | 1.5 percent of the overdue balance |
| per_unit | an amount per unit of a quantity | $4.00 per metre of berth length |
| tiered | graduated: each band charged at its own rate | first 100 units at 2.00, the rest at 1.50 |
| banded | the whole amount at the band the quantity falls in | 1 to 9: 5.00 each, 10 and over: 4.00 each |
| step | an amount per full N units | $10 per 5 started days |
| cap | a minimum or maximum on the running total | at least $5, at most $200 |
| discount | a negative flat or percent | 10 percent off for class gold |

A rule has: `label`, `kind`, `params`, `when` (conditions), `base` (which fact it applies to),
`priority` (order), `mode` (`add`, `replace`, or `compound`), and `account` (optional ledger
account for the server to post to).

### 3.2 Facts in, breakdown out
Input facts are a small JSON object: `{"date":"2026-12-05","qty":"3","base":"100.00",
"attrs":{"customer_class":"gold","jurisdiction":"US-CA"}}`. Each card declares a `facts_schema`
(names and types), so the editor can offer valid attribute names.

The result always includes the breakdown, never just a total:
`{"lines":[{"rule":"late-fee","label":"Late fee","amount":{"amount":"25.00","currency":"USD"}}],
"total":{...},"card":"<id>","version":3}`. A bill, invoice or booking stores the card and version
it used, so any total can be reproduced and explained later.

### 3.3 Money and rounding
- Amounts are `Money` objects (README F5). Percentages and quantities are decimal strings. No floats anywhere.
- Each card sets rounding: mode (half up, half even, down), scale, and where it applies (per rule line or on the total). Totals differ by where rounding happens, so it is explicit and visible.
- Negative results are allowed only for `discount` rules and are bounded by a card setting.

### 3.4 Versions, approval and audit
- A version is immutable once published. Edits create a draft; publishing needs a different person from the author (two-person rule).
- Each version has an `effective_from` date. The server picks the version in force on the fact's date, as `tax.rs` does today.
- Every change records who, when and a diff. History is readable and cannot be deleted.
- The server can report how many open documents would be affected by a change.
- Tax cards need a `tax_admin` role. Tax rates are the customer's responsibility; the app does not supply them.

## 4. Where the work happens
The server evaluates. The app never computes a fee or a rate that is saved.

| Step | Who |
|------|-----|
| Store cards, versions, audit | server |
| Evaluate a card for given facts (dry run and real) | server |
| Apply a card when a document is priced, posted or billed | the domain's server vertical |
| Edit cards, preview a result, publish | the app (K15) |

The preview in the editor calls the evaluate route with sample facts and shows the server's
breakdown. The app does no arithmetic on it beyond display.

## 5. Proposed server contract (ask A34)

Roles decided 2026-12-10 (owner): the roles the server enforces today are the decision. `viewer`,
`rate_admin` and `tax_admin` may read cards. `rate_admin` drafts, saves and renames. A second
`rate_admin` publishes (not the author). A tax card also needs `tax_admin` to publish. The app
shows these rules (rates_module, `VIEW_ROLES`, `EDIT_ROLES`) and the server enforces them.
The routes themselves are still awaiting the owner's acceptance of ask A34.

| Method | Path | Roles | Success | Errors |
|--------|------|-------|---------|--------|
| CRUD | /rates/cards | rate_admin write | CRUD (F1 to F5); card header and `facts_schema` | 412 |
| GET | /rates/cards/{id}/versions | read roles | list | |
| POST | /rates/cards/{id}/versions | rate_admin | 201 draft version (rules in body) | 422 (overlap, gap, bad param) |
| POST | /rates/cards/{id}/versions/{v}/publish | a second rate_admin | 200 | 403 (same author), 409 |
| POST | /rates/evaluate | read roles | 200 breakdown | 422 |
| GET | /rates/cards/{id}/impact?version= | rate_admin | `{open_documents: n}` | |

Server validation on every draft: no overlapping tiers or bands, no gaps unless allowed, no negative
percentage outside `discount`, percentages within a stated bound, known facts only, `when` values of
the declared type, and a rule count limit. Errors name the rule that failed.

## 6. How domains use it
A domain's vertical holds a `rate_card` id on the entity that needs one (a plan, a berth class, a
lease, a customer class) and calls evaluate when it prices, bills or posts. A new fee is a new card, not a
new release.

| Domain | Cards it would reference |
|--------|--------------------------|
| ar, re | late fee, interest, early-pay discount |
| oms, pos | shipping, promotions, loyalty accrual, tax code mapping |
| subs | plan price tiers, usage tiers, proration rule choice |
| psa | bill rates by role, markup on expenses |
| con | retention percentage, markup |
| rent, marina | hourly, daily, seasonal rates, utilities, damage and cleaning fees |
| scrap | price list by grade, deductions for moisture or contamination |
| brew | excise by product and strength, per-unit fees |
| tms | haulage by distance, weight, zone |
| aqua, nurs | price by size grade, volume discounts |
| gl | none directly; tax rates live in tax cards |

## 7. The editor (shared-kit K15)
One module-agnostic screen, in the widgets crate. A domain links to it by route path (K10) with the
card id, so no domain writes its own.
- List of rules in priority order, with add, remove, reorder (by keyboard as well as by mouse).
- A kind picker that shows only the fields that kind needs, using K4 for money and decimals.
- A conditions row built from the card's `facts_schema`.
- Effective date, and a diff against the previous version.
- A preview panel: enter sample facts, see the server's breakdown.
- Publish, with the impact count and the second-person step.
Accessibility follows spec 8.3; every control has a label and errors are announced.

### 7.1 Test cases for the editor
Each case names the test that covers it. Server tests are in `tpt-erp-rust/crates/tpt-erp-rates/tests/rates.rs`; app tests are in `tests/rates_screens.rs` and the widget unit tests in `crates/tpt-app-erp-widgets/src/rate_card.rs`; the live check is `scripts/contract-test.py` (`check_rates`).

| Case | Covered by | Gap |
|------|------------|-----|
| Rounding per line differs from rounding on the total | server `rounding_scope_changes_the_total` | none; the editor does not set rounding (it is a card setting, not a draft field) |
| Overlapping tiers are refused, naming the rule | server `an_overlapping_tier_is_refused_naming_the_rule`; app `overlapping_tier_limits_are_named_on_the_rule_before_the_server_sees_them` and `a_draft_with_overlapping_bands_is_never_sent` | none |
| Bands must be contiguous and open at the end | server `price_bands_must_be_contiguous_and_open_at_the_end` | none in the app (the server answers 422 and the editor shows it) |
| Author cannot publish their own draft | server `the_author_cannot_publish_their_own_draft`; contract test (HTTP 403); app `a_refused_publish_names_the_second_admin_rule_not_the_role` | none |
| Publish only after the impact check, and only when asked | app `impact_is_checked_then_publish_is_sent_only_when_asked`; `an_edit_after_a_save_clears_the_impact_check` | none |
| A published version is never changed | server `a_published_version_is_immutable` | none |
| Viewer cannot draft or save | app `a_viewer_reads_the_card_but_cannot_draft_or_save` | none |

## 8. What this does not do
- No scripting or free-form formulas in v1. A formula language is a large attack and support surface.
- No cross-entity logic ("cheaper if the customer also bought X over the last year"). Use a plugin.
- No tax advice or built-in tax tables. A customer supplies and owns their rates.
- No client-side evaluation that is saved. The client previews only what the server returned.
- No silent change to existing documents. A new version applies to documents priced after its effective date.

## 9. Risks and open questions
- A wrong rate is expensive and silent. The two-person rule, impact count, preview and history exist for that reason; they are not optional.
- Expressiveness creep. Each new rule kind is a maintained feature. Keep the list in 3.1 closed until a real customer needs another.
- Open: does evaluation live in a new framework crate (suggested `tpt-erp-rates`) or in `tpt-erp-entity`? A34 decides.
- Open: how a plugin composes with rules. Suggested: rules first, then the plugin may adjust within a bounded delta set on the card.
- Open: multi-currency cards. v1 is USD (spec 4.4); the card names its currency.
- Open: should tax cards be a separate type with stricter roles, or the same type with a flag? Suggested: a flag, so the editor is shared.
