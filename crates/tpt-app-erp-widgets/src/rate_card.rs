//! K15: rate card editor (shared-kit.md, rates.md section 7).
//!
//! The model mirrors the server's rate-card JSON (ask A34, `examples/rates` in tpt-erp-rates).
//! Decimals stay as the text the server sends and receives, so nothing is rounded or saved on the
//! client. This module edits a draft, checks it against the rules the server applies so the user
//! sees a problem before the server refuses it, and reads the server's breakdown for a preview.
//! The server remains the authority on every rule.

use std::collections::BTreeMap;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tpt_app_erp_core::kit::money_wire::{parse_wire_money, WireMoney};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::UITree;

// ---- wire model -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactType {
    Text,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactField {
    pub name: String,
    pub kind: FactType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundingMode {
    HalfUp,
    HalfEven,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundScope {
    PerLine,
    Total,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rounding {
    pub mode: RoundingMode,
    pub scale: u32,
    pub scope: RoundScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierBand {
    pub up_to: Option<String>,
    pub rate: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceBand {
    pub from: String,
    pub to: Option<String>,
    pub unit: String,
}

/// The size of a discount: a flat amount or a fraction. Externally tagged on the wire, so
/// `{"percent":"0.10"}` is ten percent off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Off {
    Flat(String),
    Percent(String),
}

/// What a rule computes. The tag is `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleKind {
    Flat {
        amount: String,
    },
    Percent {
        rate: String,
    },
    PerUnit {
        rate: String,
    },
    Tiered {
        bands: Vec<TierBand>,
    },
    Banded {
        bands: Vec<PriceBand>,
    },
    Step {
        per: String,
        amount: String,
    },
    Cap {
        min: Option<String>,
        max: Option<String>,
    },
    Discount {
        off: Off,
    },
}

/// A condition the facts must meet. The tag is `op`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Condition {
    Equals {
        fact: String,
        value: String,
    },
    In {
        fact: String,
        values: Vec<String>,
    },
    Range {
        fact: String,
        min: Option<String>,
        max: Option<String>,
    },
    DateWindow {
        from: Option<String>,
        to: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub label: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub when: Vec<Condition>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(flatten)]
    pub kind: RuleKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionState {
    Draft,
    Published,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub number: u32,
    pub effective_from: String,
    pub state: VersionState,
    pub author: String,
    pub approver: Option<String>,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginBound {
    pub name: String,
    pub max_delta: String,
}

/// A rate card as `GET /rates/cards/{id}` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateCard {
    pub id: String,
    pub name: String,
    pub currency: String,
    pub tax: bool,
    pub facts_schema: Vec<FactField>,
    pub rounding: Rounding,
    #[serde(default)]
    pub allow_negative_total: bool,
    pub versions: Vec<Version>,
    #[serde(default)]
    pub plugin: Option<PluginBound>,
}

impl RateCard {
    /// The newest published version, which is where the editor starts.
    pub fn latest_published(&self) -> Option<&Version> {
        self.versions
            .iter()
            .filter(|v| v.state == VersionState::Published)
            .max_by_key(|v| v.number)
    }
}

// ---- kinds ----------------------------------------------------------------------------------

/// The rule kinds the picker offers. Only the fields a kind needs are shown for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Flat,
    Percent,
    PerUnit,
    Tiered,
    Banded,
    Step,
    Cap,
    Discount,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Flat,
        Kind::Percent,
        Kind::PerUnit,
        Kind::Tiered,
        Kind::Banded,
        Kind::Step,
        Kind::Cap,
        Kind::Discount,
    ];

    pub fn of(rule: &RuleKind) -> Kind {
        match rule {
            RuleKind::Flat { .. } => Kind::Flat,
            RuleKind::Percent { .. } => Kind::Percent,
            RuleKind::PerUnit { .. } => Kind::PerUnit,
            RuleKind::Tiered { .. } => Kind::Tiered,
            RuleKind::Banded { .. } => Kind::Banded,
            RuleKind::Step { .. } => Kind::Step,
            RuleKind::Cap { .. } => Kind::Cap,
            RuleKind::Discount { .. } => Kind::Discount,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Flat => "Flat amount",
            Kind::Percent => "Percentage of base",
            Kind::PerUnit => "Amount per unit",
            Kind::Tiered => "Graduated bands",
            Kind::Banded => "Whole-quantity band",
            Kind::Step => "Amount per block",
            Kind::Cap => "Minimum or maximum",
            Kind::Discount => "Discount",
        }
    }

    /// The parameter names this kind shows, in order.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Kind::Flat => &["amount"],
            Kind::Percent | Kind::PerUnit => &["rate"],
            Kind::Tiered | Kind::Banded => &["bands"],
            Kind::Step => &["per", "amount"],
            Kind::Cap => &["min", "max"],
            Kind::Discount => &["off"],
        }
    }

    /// A starting value for the kind: zeros, one open band, or no limits.
    pub fn blank(self) -> RuleKind {
        match self {
            Kind::Flat => RuleKind::Flat {
                amount: "0.00".into(),
            },
            Kind::Percent => RuleKind::Percent { rate: "0".into() },
            Kind::PerUnit => RuleKind::PerUnit {
                rate: "0.00".into(),
            },
            Kind::Tiered => RuleKind::Tiered {
                bands: vec![TierBand {
                    up_to: None,
                    rate: "0.00".into(),
                }],
            },
            Kind::Banded => RuleKind::Banded {
                bands: vec![PriceBand {
                    from: "0".into(),
                    to: None,
                    unit: "0.00".into(),
                }],
            },
            Kind::Step => RuleKind::Step {
                per: "1".into(),
                amount: "0.00".into(),
            },
            Kind::Cap => RuleKind::Cap {
                min: None,
                max: None,
            },
            Kind::Discount => RuleKind::Discount {
                off: Off::Percent("0".into()),
            },
        }
    }
}

// ---- the editor -----------------------------------------------------------------------------

/// One problem with the draft. `rule` is the index of the rule it is about, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub rule: Option<usize>,
    pub message: String,
}

/// What changed between two versions, by rule label.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
}

/// The rules and effective date of a draft version, as the user edits them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    pub effective_from: String,
    pub rules: Vec<Rule>,
}

impl Editor {
    /// Start a draft from a version's rules.
    pub fn from_version(effective_from: &str, rules: &[Rule]) -> Self {
        Self {
            effective_from: effective_from.to_string(),
            rules: rules.to_vec(),
        }
    }

    /// Add a rule of `kind` at the end, with a label no other rule uses.
    pub fn add_rule(&mut self, kind: Kind) {
        let mut n = self.rules.len() + 1;
        let label = loop {
            let candidate = format!("New rule {n}");
            if !self.rules.iter().any(|r| r.label == candidate) {
                break candidate;
            }
            n += 1;
        };
        self.rules.push(Rule {
            label,
            priority: self.rules.len() as i32,
            when: Vec::new(),
            account: None,
            kind: kind.blank(),
        });
    }

    pub fn remove_rule(&mut self, index: usize) -> bool {
        if index < self.rules.len() {
            self.rules.remove(index);
            self.renumber();
            true
        } else {
            false
        }
    }

    /// Move a rule one place up or down. Priorities follow the new order.
    pub fn move_rule(&mut self, index: usize, up: bool) -> bool {
        if index >= self.rules.len() {
            return false;
        }
        let target = if up {
            match index.checked_sub(1) {
                Some(t) => t,
                None => return false,
            }
        } else {
            if index + 1 >= self.rules.len() {
                return false;
            }
            index + 1
        };
        self.rules.swap(index, target);
        self.renumber();
        true
    }

    /// Change a rule's kind. The parameters restart from the kind's blank values.
    pub fn set_kind(&mut self, index: usize, kind: Kind) -> bool {
        match self.rules.get_mut(index) {
            Some(rule) => {
                rule.kind = kind.blank();
                true
            }
            None => false,
        }
    }

    pub fn set_label(&mut self, index: usize, label: &str) -> bool {
        match self.rules.get_mut(index) {
            Some(rule) => {
                rule.label = label.to_string();
                true
            }
            None => false,
        }
    }

    /// Set one parameter of a rule's kind, for example `amount` or `rate`. Returns false if the
    /// rule has no such parameter. The value itself is checked by [`Editor::problems`].
    pub fn set_field(&mut self, index: usize, field: &str, value: &str) -> bool {
        let Some(rule) = self.rules.get_mut(index) else {
            return false;
        };
        let value = value.trim().to_string();
        let optional = if value.is_empty() {
            None
        } else {
            Some(value.clone())
        };
        match (&mut rule.kind, field) {
            (RuleKind::Flat { amount }, "amount") => *amount = value,
            (RuleKind::Percent { rate }, "rate") => *rate = value,
            (RuleKind::PerUnit { rate }, "rate") => *rate = value,
            (RuleKind::Step { per, .. }, "per") => *per = value,
            (RuleKind::Step { amount, .. }, "amount") => *amount = value,
            (RuleKind::Cap { min, .. }, "min") => *min = optional,
            (RuleKind::Cap { max, .. }, "max") => *max = optional,
            (RuleKind::Discount { off }, "off") => {
                *off = match off {
                    Off::Percent(_) => Off::Percent(value),
                    Off::Flat(_) => Off::Flat(value),
                }
            }
            _ => return false,
        }
        true
    }

    /// Choose whether a discount is a fraction off (`percent`) or a flat amount off. The amount
    /// is kept, so switching the kind does not lose what was typed.
    pub fn set_discount_kind(&mut self, index: usize, percent: bool) -> bool {
        let Some(rule) = self.rules.get_mut(index) else {
            return false;
        };
        match &mut rule.kind {
            RuleKind::Discount { off } => {
                let text = match off {
                    Off::Percent(t) | Off::Flat(t) => t.clone(),
                };
                *off = if percent {
                    Off::Percent(text)
                } else {
                    Off::Flat(text)
                };
                true
            }
            _ => false,
        }
    }

    /// Replace a tiered or banded rule's bands from the text form the screen shows. Tiered: one
    /// band per line, `up_to rate` with `-` for the open last band. Banded: `from to unit`, with
    /// `-` for the open last band. Blank lines are skipped. A line that does not fit is an error.
    pub fn set_bands(&mut self, index: usize, text: &str) -> Result<(), String> {
        let Some(rule) = self.rules.get_mut(index) else {
            return Err("No such rule.".into());
        };
        let lines: Vec<Vec<&str>> = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .filter(|parts| !parts.is_empty())
            .collect();
        let open = |s: &str| if s == "-" { None } else { Some(s.to_string()) };
        match &mut rule.kind {
            RuleKind::Tiered { bands } => {
                let mut out = Vec::new();
                for parts in &lines {
                    match parts.as_slice() {
                        [up, rate] => out.push(TierBand {
                            up_to: open(up),
                            rate: rate.to_string(),
                        }),
                        _ => return Err("Each tier band needs two values: up_to and rate.".into()),
                    }
                }
                *bands = out;
                Ok(())
            }
            RuleKind::Banded { bands } => {
                let mut out = Vec::new();
                for parts in &lines {
                    match parts.as_slice() {
                        [from, to, unit] => out.push(PriceBand {
                            from: from.to_string(),
                            to: open(to),
                            unit: unit.to_string(),
                        }),
                        _ => {
                            return Err(
                                "Each price band needs three values: from, to and unit.".into()
                            )
                        }
                    }
                }
                *bands = out;
                Ok(())
            }
            _ => Err("This rule has no bands.".into()),
        }
    }

    fn renumber(&mut self) {
        for (i, rule) in self.rules.iter_mut().enumerate() {
            rule.priority = i as i32;
        }
    }

    /// The problems the server would refuse, found here first so the user can fix them in place.
    /// The server repeats every check, so passing here does not promise a save.
    pub fn problems(&self, schema: &[FactField]) -> Vec<Problem> {
        let mut out = Vec::new();
        if !valid_date(&self.effective_from) {
            out.push(Problem {
                rule: None,
                message: "Effective date must be a date like 2026-07-01.".into(),
            });
        }
        if self.rules.is_empty() {
            out.push(Problem {
                rule: None,
                message: "A version needs at least one rule.".into(),
            });
        }
        for (i, rule) in self.rules.iter().enumerate() {
            let name = if rule.label.trim().is_empty() {
                format!("Rule {}", i + 1)
            } else {
                format!("Rule \"{}\"", rule.label.trim())
            };
            let mut messages: Vec<String> = Vec::new();
            if rule.label.trim().is_empty() {
                messages.push("give the rule a name.".into());
            } else if self.rules.iter().filter(|r| r.label == rule.label).count() > 1 {
                messages.push("the name is used by another rule.".into());
            }
            check_kind(&rule.kind, &mut messages);
            for condition in &rule.when {
                check_condition(condition, schema, &mut messages);
            }
            out.extend(messages.into_iter().map(|m| Problem {
                rule: Some(i),
                message: format!("{name}: {m}"),
            }));
        }
        out
    }

    /// The rules added, removed or changed against the previous version, by label. The label is
    /// the key, as the server keys it.
    pub fn diff_against(&self, previous: &[Rule]) -> Diff {
        let mut diff = Diff::default();
        for rule in &self.rules {
            match previous.iter().find(|p| p.label == rule.label) {
                None => diff.added.push(rule.label.clone()),
                Some(old) if old != rule => diff.changed.push(rule.label.clone()),
                Some(_) => {}
            }
        }
        for old in previous {
            if !self.rules.iter().any(|r| r.label == old.label) {
                diff.removed.push(old.label.clone());
            }
        }
        diff
    }

    /// The body for `POST /rates/cards/{id}/versions`, or the problems if there are any.
    pub fn draft_body(&self, schema: &[FactField]) -> Result<String, Vec<Problem>> {
        let problems = self.problems(schema);
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(json!({
            "effective_from": self.effective_from,
            "rules": self.rules,
        })
        .to_string())
    }
}

fn parse_number(text: &str, field: &str, messages: &mut Vec<String>) -> Option<Decimal> {
    match Decimal::from_str(text.trim()) {
        Ok(value) => Some(value),
        Err(_) => {
            messages.push(format!("{field} must be a number, not \"{text}\"."));
            None
        }
    }
}

fn check_kind(kind: &RuleKind, messages: &mut Vec<String>) {
    match kind {
        RuleKind::Flat { amount } => {
            if let Some(v) = parse_number(amount, "amount", messages) {
                if v.is_sign_negative() {
                    messages.push("the amount cannot be negative.".into());
                }
            }
        }
        RuleKind::PerUnit { rate } => {
            if let Some(v) = parse_number(rate, "rate", messages) {
                if v.is_sign_negative() {
                    messages.push("the rate cannot be negative.".into());
                }
            }
        }
        RuleKind::Percent { rate } => {
            if let Some(v) = parse_number(rate, "rate", messages) {
                if v < Decimal::ZERO || v > Decimal::ONE {
                    messages.push("the rate must be between 0 and 1 (0.10 is ten percent).".into());
                }
            }
        }
        RuleKind::Step { per, amount } => {
            if let Some(v) = parse_number(per, "block size", messages) {
                if v <= Decimal::ZERO {
                    messages.push("the block size must be more than zero.".into());
                }
            }
            parse_number(amount, "amount", messages);
        }
        RuleKind::Cap { min, max } => {
            let lo = min
                .as_deref()
                .and_then(|t| parse_number(t, "minimum", messages));
            let hi = max
                .as_deref()
                .and_then(|t| parse_number(t, "maximum", messages));
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if lo > hi {
                    messages.push("the minimum is more than the maximum.".into());
                }
            }
        }
        RuleKind::Discount { off } => match off {
            Off::Percent(text) => {
                if let Some(v) = parse_number(text, "discount", messages) {
                    if v < Decimal::ZERO || v > Decimal::ONE {
                        messages.push("the discount must be between 0 and 1.".into());
                    }
                }
            }
            Off::Flat(text) => {
                if let Some(v) = parse_number(text, "discount", messages) {
                    if v.is_sign_negative() {
                        messages
                            .push("the discount cannot be negative; the rule takes it off.".into());
                    }
                }
            }
        },
        RuleKind::Tiered { bands } => {
            if bands.is_empty() {
                messages.push("add at least one band.".into());
            }
            let mut last: Option<Decimal> = None;
            for (i, band) in bands.iter().enumerate() {
                parse_number(&band.rate, "band rate", messages);
                let is_last = i + 1 == bands.len();
                match band.up_to.as_deref() {
                    Some(text) => {
                        if is_last {
                            messages.push("the last band must have no upper limit.".into());
                        }
                        if let Some(v) = parse_number(text, "band limit", messages) {
                            if last.is_some_and(|prev| v <= prev) {
                                messages.push(
                                    "band limits must rise from one band to the next.".into(),
                                );
                            }
                            last = Some(v);
                        }
                    }
                    None if !is_last => {
                        messages.push("only the last band may have no upper limit.".into())
                    }
                    None => {}
                }
            }
        }
        RuleKind::Banded { bands } => {
            if bands.is_empty() {
                messages.push("add at least one band.".into());
            }
            for band in bands {
                parse_number(&band.from, "band start", messages);
                parse_number(&band.unit, "band price", messages);
                if let Some(to) = &band.to {
                    parse_number(to, "band end", messages);
                }
            }
        }
    }
}

fn check_condition(condition: &Condition, schema: &[FactField], messages: &mut Vec<String>) {
    let known =
        |fact: &str| matches!(fact, "qty" | "base") || schema.iter().any(|f| f.name == fact);
    let fact = match condition {
        Condition::Equals { fact, .. }
        | Condition::In { fact, .. }
        | Condition::Range { fact, .. } => Some(fact.as_str()),
        Condition::DateWindow { from, to } => {
            for date in [from, to].into_iter().flatten() {
                if !valid_date(date) {
                    messages.push(format!(
                        "a date condition needs a date like 2026-07-01, not \"{date}\"."
                    ));
                }
            }
            None
        }
    };
    if let Some(fact) = fact {
        if !known(fact) {
            messages.push(format!(
                "the condition uses \"{fact}\", which the card does not declare."
            ));
        }
    }
}

/// A plain `YYYY-MM-DD` check. The server parses the date for real; this catches typos early.
pub fn valid_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let month: u32 = text[5..7].parse().unwrap_or(0);
    let day: u32 = text[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

// ---- preview --------------------------------------------------------------------------------

/// The sample facts an editor preview sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleFacts {
    pub date: String,
    pub qty: String,
    pub base: String,
    pub attrs: BTreeMap<String, String>,
}

/// The body for `POST /rates/evaluate`. The server prices only published versions: a pinned
/// version must be published, and otherwise the version in force on the date is used. A draft
/// cannot be previewed until it is published, so the preview always says which version priced it.
pub fn evaluate_body(card_id: &str, version: Option<u32>, facts: &SampleFacts) -> String {
    let mut body = json!({
        "card": card_id,
        "facts": {
            "date": facts.date,
            "qty": facts.qty,
            "base": facts.base,
            "attrs": facts.attrs,
        },
    });
    if let Some(n) = version {
        body["version"] = json!(n);
    }
    body.to_string()
}

/// One priced line of the server's breakdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakdownLine {
    pub rule: String,
    pub amount: WireMoney,
}

/// The server's answer to an evaluate request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakdown {
    pub card: String,
    pub version: u32,
    pub lines: Vec<BreakdownLine>,
    pub total: WireMoney,
}

const UNREADABLE: &str = "The preview could not be read.";

/// Read the evaluate answer. The app shows it; it does not add it up itself.
pub fn read_breakdown(text: &str) -> Result<Breakdown, String> {
    let value: Value = serde_json::from_str(text).map_err(|_| UNREADABLE.to_string())?;
    let card = value["card"].as_str().unwrap_or_default().to_string();
    let version = value["version"].as_u64().unwrap_or(0) as u32;
    let mut lines = Vec::new();
    for line in value["lines"].as_array().into_iter().flatten() {
        let rule = line["rule"].as_str().unwrap_or_default().to_string();
        let amount = parse_wire_money(&line["amount"]).map_err(|_| UNREADABLE.to_string())?;
        lines.push(BreakdownLine { rule, amount });
    }
    let total = parse_wire_money(&value["total"]).map_err(|_| UNREADABLE.to_string())?;
    Ok(Breakdown {
        card,
        version,
        lines,
        total,
    })
}

// ---- routes ---------------------------------------------------------------------------------

/// `GET` and `POST` on the card list (relative to the API base).
pub fn cards_path() -> &'static str {
    "/rates/cards"
}

pub fn versions_path(card_id: &str) -> String {
    format!("/rates/cards/{card_id}/versions")
}

pub fn publish_path(card_id: &str, version: u32) -> String {
    format!("/rates/cards/{card_id}/versions/{version}/publish")
}

/// `GET /rates/cards/{id}/impact?version=n`: how many documents a change would touch.
pub fn impact_path(card_id: &str, version: u32) -> String {
    format!("/rates/cards/{card_id}/impact?version={version}")
}

pub fn evaluate_path() -> &'static str {
    "/rates/evaluate"
}

/// The text of one parameter of a rule, as the editor shows it in its input.
pub fn field_text(kind: &RuleKind, field: &str) -> String {
    match (kind, field) {
        (RuleKind::Flat { amount }, "amount") => amount.clone(),
        (RuleKind::Percent { rate }, "rate") | (RuleKind::PerUnit { rate }, "rate") => rate.clone(),
        (RuleKind::Step { per, .. }, "per") => per.clone(),
        (RuleKind::Step { amount, .. }, "amount") => amount.clone(),
        (RuleKind::Cap { min, .. }, "min") => min.clone().unwrap_or_default(),
        (RuleKind::Cap { max, .. }, "max") => max.clone().unwrap_or_default(),
        (
            RuleKind::Discount {
                off: Off::Percent(t) | Off::Flat(t),
            },
            "off",
        ) => t.clone(),
        _ => String::new(),
    }
}

/// The bands of a tiered or banded rule in the text form [`Editor::set_bands`] reads.
pub fn bands_text(kind: &RuleKind) -> String {
    match kind {
        RuleKind::Tiered { bands } => bands
            .iter()
            .map(|b| format!("{} {}", b.up_to.as_deref().unwrap_or("-"), b.rate))
            .collect::<Vec<_>>()
            .join("\n"),
        RuleKind::Banded { bands } => bands
            .iter()
            .map(|b| format!("{} {} {}", b.from, b.to.as_deref().unwrap_or("-"), b.unit))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The label an input for a parameter is given.
pub fn field_label(field: &str) -> &'static str {
    match field {
        "amount" => "Amount",
        "rate" => "Rate",
        "per" => "Block size",
        "min" => "Minimum (blank for none)",
        "max" => "Maximum (blank for none)",
        "off" => "Discount amount",
        "bands" => "Bands",
        _ => "Value",
    }
}

// ---- views ----------------------------------------------------------------------------------

/// The draft's rules in priority order, with the problems listed under the list.
pub fn rules_view<Msg: Clone + 'static>(editor: &Editor, problems: &[Problem]) -> UITree<Msg> {
    UITree::container(|c| {
        c.heading(2, "Draft rules".to_string());
        if editor.rules.is_empty() {
            c.text("No rules yet.".to_string());
        }
        for (i, rule) in editor.rules.iter().enumerate() {
            c.text(format!(
                "{}. {} ({})",
                i + 1,
                rule.label,
                Kind::of(&rule.kind).label()
            ));
        }
        if !problems.is_empty() {
            let summary = format!(
                "{} problem(s) to fix before this version can be saved.",
                problems.len()
            );
            c.with(ui::alert(&summary));
            for problem in problems {
                c.text(problem.message.clone());
            }
        }
    })
}

/// The server's breakdown for a preview: each line, then the total.
pub fn breakdown_view<Msg: Clone + 'static>(breakdown: &Breakdown) -> UITree<Msg> {
    UITree::container(|c| {
        c.heading(2, "Preview".to_string());
        c.text(format!(
            "Priced under version {} of card {}.",
            breakdown.version, breakdown.card
        ));
        for line in &breakdown.lines {
            c.text(format!("{}: {}", line.rule, line.amount.amount()));
        }
        c.text(format!("Total: {}", breakdown.total.amount()));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiered(label: &str, bands: &[(Option<&str>, &str)]) -> Rule {
        Rule {
            label: label.into(),
            priority: 0,
            when: vec![],
            account: None,
            kind: RuleKind::Tiered {
                bands: bands
                    .iter()
                    .map(|(up, rate)| TierBand {
                        up_to: up.map(String::from),
                        rate: rate.to_string(),
                    })
                    .collect(),
            },
        }
    }

    fn editor_with(rules: Vec<Rule>) -> Editor {
        Editor::from_version("2026-07-01", &rules)
    }

    // The server's own fixtures (tpt-erp-rates tests and examples/rates tests) must read as-is.
    #[test]
    fn a_flat_rule_reads_the_way_the_server_sends_it() {
        let text = r#"{"label":"late fee","kind":"flat","amount":"25.00","when":[{"op":"equals","fact":"class","value":"gold"}]}"#;
        let rule: Rule = serde_json::from_str(text).unwrap();
        assert_eq!(
            rule.kind,
            RuleKind::Flat {
                amount: "25.00".into()
            }
        );
        assert_eq!(rule.when.len(), 1);
    }

    #[test]
    fn a_tiered_rule_with_an_open_last_band_reads_the_way_the_server_sends_it() {
        let text = r#"{"label":"volume","kind":"tiered","bands":[{"up_to":"100","rate":"2.00"},{"up_to":null,"rate":"0.50"}]}"#;
        let rule: Rule = serde_json::from_str(text).unwrap();
        assert_eq!(Kind::of(&rule.kind), Kind::Tiered);
    }

    #[test]
    fn a_discount_is_externally_tagged_by_its_size() {
        let text = r#"{"label":"gold","kind":"discount","off":{"percent":"0.10"}}"#;
        let rule: Rule = serde_json::from_str(text).unwrap();
        assert_eq!(
            rule.kind,
            RuleKind::Discount {
                off: Off::Percent("0.10".into())
            }
        );
    }

    #[test]
    fn a_rule_round_trips_through_json() {
        let rule = tiered("volume", &[(Some("100"), "2.00"), (None, "0.50")]);
        let back: Rule = serde_json::from_str(&serde_json::to_string(&rule).unwrap()).unwrap();
        assert_eq!(back, rule);
    }

    #[test]
    fn a_valid_draft_becomes_the_draft_body_the_server_takes() {
        let editor = editor_with(vec![tiered(
            "volume",
            &[(Some("100"), "2.00"), (None, "0.50")],
        )]);
        let body: Value = serde_json::from_str(&editor.draft_body(&[]).unwrap()).unwrap();
        assert_eq!(body["effective_from"], "2026-07-01");
        assert_eq!(body["rules"][0]["kind"], "tiered");
    }

    #[test]
    fn overlapping_tier_limits_are_named_on_the_rule_before_the_server_sees_them() {
        let editor = editor_with(vec![tiered(
            "volume",
            &[(Some("100"), "2.00"), (Some("50"), "1.00"), (None, "0.50")],
        )]);
        let problems = editor.problems(&[]);
        assert!(problems.iter().any(|p| p.rule == Some(0)
            && p.message.contains("\"volume\"")
            && p.message.contains("rise")));
        assert!(editor.draft_body(&[]).is_err());
    }

    #[test]
    fn a_percent_rate_outside_zero_to_one_is_refused() {
        let mut editor = editor_with(vec![]);
        editor.add_rule(Kind::Percent);
        assert!(editor.set_field(0, "rate", "15"));
        assert!(editor
            .problems(&[])
            .iter()
            .any(|p| p.message.contains("between 0 and 1")));
    }

    #[test]
    fn a_condition_on_an_undeclared_fact_is_refused() {
        let mut editor = editor_with(vec![]);
        editor.add_rule(Kind::Flat);
        editor.rules[0].when.push(Condition::Equals {
            fact: "tier".into(),
            value: "gold".into(),
        });
        let schema = vec![FactField {
            name: "class".into(),
            kind: FactType::Text,
        }];
        assert!(editor
            .problems(&schema)
            .iter()
            .any(|p| p.message.contains("\"tier\"")));
    }

    #[test]
    fn duplicate_and_empty_labels_are_both_caught() {
        let mut editor = editor_with(vec![]);
        editor.add_rule(Kind::Flat);
        editor.add_rule(Kind::Flat);
        editor.set_label(1, "New rule 1");
        assert!(editor
            .problems(&[])
            .iter()
            .any(|p| p.message.contains("another rule")));
        editor.set_label(1, "  ");
        assert!(editor
            .problems(&[])
            .iter()
            .any(|p| p.message.contains("give the rule a name")));
    }

    #[test]
    fn moving_a_rule_renumbers_its_priority_to_the_new_place() {
        let mut editor = editor_with(vec![]);
        editor.add_rule(Kind::Flat);
        editor.add_rule(Kind::Percent);
        editor.add_rule(Kind::Cap);
        assert!(editor.move_rule(2, true));
        let kinds: Vec<Kind> = editor.rules.iter().map(|r| Kind::of(&r.kind)).collect();
        assert_eq!(kinds, [Kind::Flat, Kind::Cap, Kind::Percent]);
        let priorities: Vec<i32> = editor.rules.iter().map(|r| r.priority).collect();
        assert_eq!(priorities, [0, 1, 2]);
        assert!(!editor.move_rule(0, true), "the first rule cannot move up");
        assert!(
            !editor.move_rule(2, false),
            "the last rule cannot move down"
        );
    }

    #[test]
    fn the_diff_lists_added_removed_and_changed_rules_by_label() {
        let old = vec![tiered("volume", &[(None, "1.00")])];
        let mut editor = editor_with(old.clone());
        editor.set_kind(0, Kind::Flat);
        editor.add_rule(Kind::Cap);
        let diff = editor.diff_against(&old);
        assert_eq!(diff.changed, ["volume"]);
        assert_eq!(diff.added, ["New rule 2"]);
        assert!(diff.removed.is_empty());
    }

    #[test]
    fn a_preview_body_pins_the_version_only_when_asked() {
        let facts = SampleFacts {
            date: "2026-08-01".into(),
            qty: "3".into(),
            base: "100.00".into(),
            attrs: BTreeMap::from([("class".to_string(), "gold".to_string())]),
        };
        let unpinned: Value = serde_json::from_str(&evaluate_body("c1", None, &facts)).unwrap();
        assert!(unpinned.get("version").is_none());
        let pinned: Value = serde_json::from_str(&evaluate_body("c1", Some(2), &facts)).unwrap();
        assert_eq!(pinned["version"], 2);
        assert_eq!(pinned["facts"]["attrs"]["class"], "gold");
    }

    #[test]
    fn the_breakdown_shows_the_server_lines_and_total_as_given() {
        let text = r#"{"card":"c1","version":3,"lines":[{"rule":"late-fee","account":null,"amount":{"amount":"25.00","currency":"USD"}}],"total":{"amount":"25.00","currency":"USD"}}"#;
        let breakdown = read_breakdown(text).unwrap();
        assert_eq!(breakdown.version, 3);
        assert_eq!(breakdown.lines[0].rule, "late-fee");
        assert_eq!(breakdown.total.amount().to_string(), "25.00");
    }

    #[test]
    fn a_malformed_breakdown_is_a_plain_message_not_a_panic() {
        assert!(read_breakdown("not json").is_err());
    }

    #[test]
    fn valid_date_rejects_impossible_shapes() {
        assert!(valid_date("2026-07-01"));
        assert!(!valid_date("2026-7-1"));
        assert!(!valid_date("2026-13-01"));
        assert!(!valid_date("2026/07/01"));
    }

    #[test]
    fn bands_are_read_from_their_text_form_and_back() {
        let mut editor = editor_with(vec![]);
        editor.add_rule(Kind::Tiered);
        editor.set_bands(0, "100 2.00\n- 0.50\n").unwrap();
        assert_eq!(bands_text(&editor.rules[0].kind), "100 2.00\n- 0.50");
        assert!(
            editor.set_bands(0, "100").is_err(),
            "a band with one value is refused"
        );
        editor.add_rule(Kind::Banded);
        editor.set_bands(1, "0 9 5.00\n10 - 4.00").unwrap();
        assert_eq!(bands_text(&editor.rules[1].kind), "0 9 5.00\n10 - 4.00");
        assert!(
            editor.set_bands(0, "").is_ok(),
            "no bands is an empty list, which the checks refuse"
        );
        assert!(editor
            .problems(&[])
            .iter()
            .any(|p| p.message.contains("add at least one band")));
    }

    #[test]
    fn switching_a_discount_kind_keeps_the_amount_typed() {
        let mut editor = editor_with(vec![]);
        editor.add_rule(Kind::Discount);
        assert!(editor.set_field(0, "off", "10"));
        assert!(editor.set_discount_kind(0, false));
        assert_eq!(field_text(&editor.rules[0].kind, "off"), "10");
        assert_eq!(
            editor.rules[0].kind,
            RuleKind::Discount {
                off: Off::Flat("10".into())
            }
        );
        assert!(
            editor.set_discount_kind(0, true),
            "switching back keeps it a discount"
        );
        assert_eq!(field_text(&editor.rules[0].kind, "off"), "10");
        assert!(!editor.set_discount_kind(1, true), "no rule 1 here");
    }

    #[test]
    fn paths_match_the_server_routes() {
        assert_eq!(versions_path("c1"), "/rates/cards/c1/versions");
        assert_eq!(publish_path("c1", 2), "/rates/cards/c1/versions/2/publish");
        assert_eq!(impact_path("c1", 2), "/rates/cards/c1/impact?version=2");
    }
}
