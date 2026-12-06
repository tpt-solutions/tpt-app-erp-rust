//! The shared lines editor model (kit K9): a list of amount rows, each with a kind chosen by the
//! module. `ar`, `ap` and `proc` all edit lines this way, so the rules live here once.
//!
//! The kind is generic. A journal uses debit or credit; an invoice might use "charge" or "credit
//! note". Rows that are debit-side are told apart by the `is_debit` function passed to
//! [`Lines::check`], so this type never assumes a ledger.
//!
//! Amounts stay as the user typed them until [`Lines::check`] parses them, so a half-typed value
//! is kept in the draft and reported, never silently dropped.

use rust_decimal::Decimal;

use crate::money::{parse_amount, BalanceCheck, MoneyError};

/// One row: a kind and the amount as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Line<K> {
    pub kind: K,
    pub amount_text: String,
}

/// Why a draft cannot be submitted. Checked in this order, so the first reason shown is the most
/// basic one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubmitBlock {
    /// Fewer than two rows. A ledger entry needs at least two.
    TooFewLines,
    /// Row `index` (zero-based) has an amount that does not parse.
    InvalidLine { index: usize, error: MoneyError },
    /// Debits and credits differ by this much (debits minus credits).
    Unbalanced { difference: Decimal },
}

/// The editable list of rows.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Lines<K> {
    rows: Vec<Line<K>>,
}

impl<K> Default for Lines<K> {
    fn default() -> Self {
        Self { rows: Vec::new() }
    }
}

impl<K: Clone> Lines<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a row. Returns its index.
    pub fn add(&mut self, kind: K, amount_text: impl Into<String>) -> usize {
        self.rows.push(Line {
            kind,
            amount_text: amount_text.into(),
        });
        self.rows.len() - 1
    }

    /// Remove the row at `index`, if it exists.
    pub fn remove(&mut self, index: usize) -> Option<Line<K>> {
        (index < self.rows.len()).then(|| self.rows.remove(index))
    }

    /// Replace the kind of row `index` (for example, the account a leg posts to). Returns false
    /// if there is no such row.
    pub fn set_kind(&mut self, index: usize, kind: K) -> bool {
        match self.rows.get_mut(index) {
            Some(row) => {
                row.kind = kind;
                true
            }
            None => false,
        }
    }

    /// Replace the amount text of row `index`. Returns false if there is no such row.
    pub fn set_amount(&mut self, index: usize, amount_text: impl Into<String>) -> bool {
        match self.rows.get_mut(index) {
            Some(row) => {
                row.amount_text = amount_text.into();
                true
            }
            None => false,
        }
    }

    pub fn rows(&self) -> &[Line<K>] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Per-row parse results, in row order.
    pub fn parsed(&self) -> Vec<Result<Decimal, MoneyError>> {
        self.rows
            .iter()
            .map(|row| parse_amount(&row.amount_text))
            .collect()
    }

    /// Debit and credit totals over the rows that parse. `is_debit` says which side a kind is on.
    /// Rows that do not parse add nothing; [`Lines::check`] reports them.
    pub fn totals(&self, is_debit: impl Fn(&K) -> bool) -> BalanceCheck {
        let mut debits = Vec::new();
        let mut credits = Vec::new();
        for (row, parsed) in self.rows.iter().zip(self.parsed()) {
            if let Ok(amount) = parsed {
                if is_debit(&row.kind) {
                    debits.push(amount);
                } else {
                    credits.push(amount);
                }
            }
        }
        BalanceCheck::of(&debits, &credits)
    }

    /// Whether the draft can be submitted on its own rules: at least two rows, every amount
    /// parses, and the totals balance. `None` means it can be submitted. Whether a request is
    /// already in flight is the screen's concern, not the draft's.
    pub fn check(&self, is_debit: impl Fn(&K) -> bool) -> Option<SubmitBlock> {
        if self.rows.len() < 2 {
            return Some(SubmitBlock::TooFewLines);
        }
        for (index, parsed) in self.parsed().into_iter().enumerate() {
            if let Err(error) = parsed {
                return Some(SubmitBlock::InvalidLine { index, error });
            }
        }
        let totals = self.totals(is_debit);
        if !totals.is_balanced() {
            return Some(SubmitBlock::Unbalanced {
                difference: totals.difference(),
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Debit,
        Credit,
    }

    fn is_debit(kind: &Kind) -> bool {
        *kind == Kind::Debit
    }

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn empty_draft_has_too_few_lines() {
        let lines: Lines<Kind> = Lines::new();
        assert_eq!(lines.check(is_debit), Some(SubmitBlock::TooFewLines));
    }

    #[test]
    fn one_line_is_too_few_even_if_it_would_balance() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "10.00");
        assert_eq!(lines.check(is_debit), Some(SubmitBlock::TooFewLines));
    }

    #[test]
    fn balanced_two_line_draft_can_submit() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "100.00");
        lines.add(Kind::Credit, "100.00");
        assert_eq!(lines.check(is_debit), None);
    }

    #[test]
    fn unbalanced_draft_reports_the_exact_gap() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "100.00");
        lines.add(Kind::Credit, "99.99");
        assert_eq!(
            lines.check(is_debit),
            Some(SubmitBlock::Unbalanced {
                difference: d("0.01")
            })
        );
    }

    #[test]
    fn unparsed_line_is_reported_by_index_before_balance() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "100.00");
        lines.add(Kind::Credit, "abc");
        assert_eq!(
            lines.check(is_debit),
            Some(SubmitBlock::InvalidLine {
                index: 1,
                error: MoneyError::NotDecimal,
            })
        );
    }

    #[test]
    fn zero_and_negative_amounts_are_invalid_lines() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "0");
        lines.add(Kind::Credit, "5");
        assert_eq!(
            lines.check(is_debit),
            Some(SubmitBlock::InvalidLine {
                index: 0,
                error: MoneyError::NotPositive,
            })
        );
    }

    #[test]
    fn totals_ignore_rows_that_do_not_parse() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "40.00");
        lines.add(Kind::Debit, "");
        lines.add(Kind::Credit, "40.00");
        let totals = lines.totals(is_debit);
        assert_eq!(totals.debits, d("40.00"));
        assert_eq!(totals.credits, d("40.00"));
    }

    #[test]
    fn remove_and_set_amount_work_by_index() {
        let mut lines = Lines::new();
        let a = lines.add(Kind::Debit, "1");
        let b = lines.add(Kind::Credit, "2");
        assert!(lines.set_amount(a, "3.00"));
        assert!(!lines.set_amount(9, "3.00"));
        assert_eq!(lines.remove(b).map(|l| l.amount_text), Some("2".into()));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines.remove(5), None);
    }

    #[test]
    fn typed_text_is_kept_until_checked() {
        let mut lines = Lines::new();
        lines.add(Kind::Debit, "1.2.3");
        assert_eq!(lines.rows()[0].amount_text, "1.2.3");
    }
}
