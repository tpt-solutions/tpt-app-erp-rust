//! Exact money handling for the journal form. Amounts are `Decimal`, never floats.
//!
//! The rules here mirror the server's (`examples/gl/src/http.rs`): a leg is positive and at the
//! currency's minor-unit scale. The server repeats every check, so these are advisory, and they
//! exist so the form can say what is wrong before a request is sent.

use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;

/// Minor-unit scale for the reporting currency (USD: two decimal places).
pub const USD_SCALE: u32 = 2;

/// Why an amount was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MoneyError {
    /// The field was empty or only whitespace.
    Empty,
    /// Contains characters other than digits and at most one decimal point, or is not a number.
    NotDecimal,
    /// Zero or negative. Journal legs are always positive; the side says which way they go.
    NotPositive,
    /// More decimal places than the currency's minor unit allows.
    TooManyDecimals,
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            MoneyError::Empty => "Enter an amount",
            MoneyError::NotDecimal => "Enter a number such as 100.00",
            MoneyError::NotPositive => "Amount must be greater than zero",
            MoneyError::TooManyDecimals => "At most two decimal places",
        };
        f.write_str(text)
    }
}

/// Parse a user-entered journal leg amount: a plain decimal that is greater than zero.
pub fn parse_amount(input: &str) -> Result<Decimal, MoneyError> {
    let value = check_amount(input)?;
    if value.is_zero() {
        return Err(MoneyError::NotPositive);
    }
    Ok(value)
}

/// Check a user-entered amount without the sign rule: a plain decimal with at most two significant
/// decimal places, zero allowed. Optional money fields (such as a line's unit price) use this.
/// No sign, no exponent, no separators.
pub fn check_amount(input: &str) -> Result<Decimal, MoneyError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(MoneyError::Empty);
    }
    let mut dots = 0;
    for ch in text.chars() {
        match ch {
            '0'..='9' => {}
            '.' => dots += 1,
            _ => return Err(MoneyError::NotDecimal),
        }
    }
    if dots > 1 || text == "." {
        return Err(MoneyError::NotDecimal);
    }
    let value = Decimal::from_str(text).map_err(|_| MoneyError::NotDecimal)?;
    // Trailing zeros are fine ("100.50" and "100.00"); only significant decimals count.
    if value.normalize().scale() > USD_SCALE {
        return Err(MoneyError::TooManyDecimals);
    }
    Ok(value)
}

/// Format an amount for display: two decimal places and thousands separators, such as
/// `1,234.50`. Display only: the stored value is never rounded by this function.
pub fn format_amount(value: Decimal) -> String {
    let rounded = value.round_dp(USD_SCALE);
    let negative = rounded.is_sign_negative() && !rounded.is_zero();
    let fixed = format!("{:.2}", rounded.abs());
    let (whole, frac) = fixed.split_once('.').unwrap_or((fixed.as_str(), "00"));
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let sign = if negative { "-" } else { "" };
    format!("{sign}{grouped}.{frac}")
}

/// Format an amount the server sent as text, such as `"1234.5"`. If it does not parse, the text
/// is shown unchanged: the display never hides what the server said.
pub fn format_server_amount(text: &str) -> String {
    match Decimal::from_str(text.trim()) {
        Ok(value) => format_amount(value),
        Err(_) => text.to_string(),
    }
}

/// The debit and credit totals of a draft entry, and how far apart they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct BalanceCheck {
    pub debits: Decimal,
    pub credits: Decimal,
}

impl BalanceCheck {
    /// Compute totals from the legs that parsed successfully.
    pub fn of(debits: &[Decimal], credits: &[Decimal]) -> Self {
        Self {
            debits: debits.iter().copied().sum(),
            credits: credits.iter().copied().sum(),
        }
    }

    /// Debits minus credits. Zero means the entry balances.
    pub fn difference(&self) -> Decimal {
        self.debits - self.credits
    }

    /// True when the entry can be submitted on balance grounds.
    pub fn is_balanced(&self) -> bool {
        self.difference().is_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    #[test]
    fn parses_plain_decimals_exactly() {
        assert_eq!(parse_amount("100").unwrap(), d("100"));
        assert_eq!(parse_amount("100.5").unwrap(), d("100.5"));
        assert_eq!(parse_amount("  0.01 ").unwrap(), d("0.01"));
        // The classic float trap: 0.1 + 0.2 must be exactly 0.3.
        let sum = parse_amount("0.1").unwrap() + parse_amount("0.2").unwrap();
        assert_eq!(sum, d("0.3"));
    }

    #[test]
    fn trailing_zeros_are_not_extra_decimals() {
        assert_eq!(parse_amount("100.500").unwrap(), d("100.5"));
        assert_eq!(parse_amount("100.00").unwrap(), d("100"));
    }

    #[test]
    fn parses_large_amounts_exactly() {
        assert_eq!(
            parse_amount("999999999999.99").unwrap(),
            d("999999999999.99")
        );
        assert_eq!(parse_amount("0.01").unwrap(), d("0.01"));
    }

    #[test]
    fn rejects_empty_and_blank() {
        assert_eq!(parse_amount(""), Err(MoneyError::Empty));
        assert_eq!(parse_amount("   "), Err(MoneyError::Empty));
    }

    #[test]
    fn rejects_non_decimal_input() {
        for bad in ["abc", "1e3", "1,000", "-5", "+5", "1.2.3", ".", "12a"] {
            assert_eq!(
                parse_amount(bad),
                Err(MoneyError::NotDecimal),
                "input {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_zero() {
        assert_eq!(parse_amount("0"), Err(MoneyError::NotPositive));
        assert_eq!(parse_amount("0.00"), Err(MoneyError::NotPositive));
    }

    #[test]
    fn check_amount_allows_zero_but_not_negative_or_loose_input() {
        assert_eq!(check_amount("0").unwrap(), d("0"));
        assert_eq!(check_amount("0.00").unwrap(), d("0"));
        assert_eq!(check_amount("-5"), Err(MoneyError::NotDecimal));
        assert_eq!(check_amount("1e3"), Err(MoneyError::NotDecimal));
        assert_eq!(check_amount("5.001"), Err(MoneyError::TooManyDecimals));
        assert_eq!(check_amount(""), Err(MoneyError::Empty));
    }

    #[test]
    fn rejects_sub_minor_unit_scale() {
        assert_eq!(parse_amount("0.001"), Err(MoneyError::TooManyDecimals));
        assert_eq!(parse_amount("10.555"), Err(MoneyError::TooManyDecimals));
    }

    #[test]
    fn formats_with_grouping_and_two_places() {
        assert_eq!(format_amount(d("0")), "0.00");
        assert_eq!(format_amount(d("5")), "5.00");
        assert_eq!(format_amount(d("1234.5")), "1,234.50");
        assert_eq!(format_amount(d("1234567.89")), "1,234,567.89");
        assert_eq!(format_amount(d("-1234.5")), "-1,234.50");
    }

    #[test]
    fn formatting_does_not_change_the_stored_value() {
        let value = d("1.005");
        let _ = format_amount(value);
        assert_eq!(value, d("1.005"));
    }

    #[test]
    fn balanced_entry_has_zero_difference() {
        let check = BalanceCheck::of(&[d("100.00")], &[d("60.00"), d("40.00")]);
        assert!(check.is_balanced());
        assert_eq!(check.difference(), d("0"));
    }

    #[test]
    fn unbalanced_entry_reports_the_gap_exactly() {
        let check = BalanceCheck::of(&[d("100.00")], &[d("99.99")]);
        assert!(!check.is_balanced());
        assert_eq!(check.difference(), d("0.01"));
    }

    #[test]
    fn decimal_sums_are_exact_where_floats_drift() {
        // 0.1 * 3 is not representable as f64; the check must still say balanced.
        let debits = [d("0.1"), d("0.1"), d("0.1")];
        let credits = [d("0.3")];
        assert!(BalanceCheck::of(&debits, &credits).is_balanced());
    }
}
