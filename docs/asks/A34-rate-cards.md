# A34: customer-editable rate cards (fees, rates, discounts, tax) as data

Repository: tpt-erp-rust      Raised by: tpt-app-erp-rust      Checked against source: 2026-12-05
Labels (suggested): feature, pricing, api
Design: `docs/domains/rates.md` in tpt-app-erp-rust (sections 3 to 5 are the contract)
Status: IMPLEMENTED on master in tpt-erp-rust. Slice 1 (`crates/tpt-erp-rates`, 2ad7cd5), slice 2 (`examples/rates`, 134f495; clippy fix aaf4e59), slice 3 (gl tax-table migration in b4f1e12, and the ar and pos card modules) and slice 4 (plugin composition with the per-card bound, `AdjustmentOutOfBounds`). Open questions settled on the recommendations: new crate; bounded plugin delta applied after rules; one currency per card (USD); tax as a flag. Made directly on master, not filed.

## Problem
A deployment cannot change a fee, rate, discount or tax percentage without writing and compiling a
Wasm plugin or changing Rust. Every domain needs this (late fees, rental rates, price lists, excise,
retention), and each customer wants different values. The maintainer should not carry each variation.

## Evidence
| Where | What |
|-------|------|
| `examples/gl/src/tax.rs:64-70`, `:102` | an effective-dated rate table exists, keyed by jurisdiction, tax type and date |
| `examples/gl/src/tax.rs:50-58` | `TaxRateRow.note` is `&'static str`, so rows cannot be built from data loaded at run time |
| `examples/plugins/tax/src/lib.rs` | basis points are hardcoded in the plugin by jurisdiction string |
| `examples/pos/src/pricing.rs:121`, `examples/oms/src/promo.rs:121` | discounts are computed by plugins and return cents |

## Proposal
A rate-card service with these properties (details in the design doc):

1. **Data model.** A card has a name, currency, `facts_schema`, rounding settings and immutable
   versions. A version has `effective_from` and an ordered list of rules. Rule kinds: flat,
   percent, per_unit, tiered, banded, step, cap, discount. Conditions are equals, in, range, or a
   date window. No expression language.
2. **Evaluation.** `POST /rates/evaluate` takes a card (and optional version), and facts, and returns
   a per-rule breakdown, a total, and the version used. It is pure, deterministic and uses
   `Decimal` and `Money`. No `f64`. The version in force on the fact's date is selected, generalising
   `TaxRateTable::rate`.
3. **Governance.** Versions are immutable once published. Publishing needs a second principal. Every
   change is audited (who, when, diff). An impact route reports how many open documents a change affects.
4. **Plugin composition.** A card may name a plugin that runs after the rules, receives the rule
   result, and may adjust within a bounded delta set on the card.
5. **Validation.** On a draft: no overlapping tiers or bands, no gaps unless allowed, bounded
   percentages, known fact names and types, a rule count limit. Errors name the failing rule.
6. **Reuse.** The existing tax table is migrated to a card flagged as tax, requiring a `tax_admin`
   role to publish.

Routes (PROPOSED, JSON errors as in A10):

| Method | Path | Roles (suggested) |
|--------|------|-------------------|
| CRUD | /rates/cards | rate_admin write, read roles read |
| GET, POST | /rates/cards/{id}/versions | rate_admin |
| POST | /rates/cards/{id}/versions/{v}/publish | a second rate_admin |
| POST | /rates/evaluate | read roles |
| GET | /rates/cards/{id}/impact | rate_admin |

## Acceptance
- A card with a flat rule, a percent rule and a tiered rule evaluates to exact, documented totals,
  including a rounding case that differs between per-line and per-total rounding.
- A version published with an effective date in the past or future is chosen correctly by fact date.
- The same author cannot publish their own draft (403).
- An overlapping tier draft is refused with 422 naming the rule.
- Two verticals (suggest `ar` late fee and `pos` discount) price through the service, and the
  breakdown is stored on the document.
- Changing a published version is impossible; a new version is required.

## Out of scope
A formula or scripting language, cross-entity rules, built-in tax tables, and client-side evaluation.

## Open questions
- New crate (`tpt-erp-rates`) or inside `tpt-erp-entity`?
- Plugin composition limits.
- Multi-currency cards.
