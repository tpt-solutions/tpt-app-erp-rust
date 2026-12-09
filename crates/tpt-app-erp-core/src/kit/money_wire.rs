//! K4: the two money shapes the server sends (shared-kit.md, F5 and F6).
//!
//! The Money object is `{"amount": "100.00", "currency": "USD"}` (F5). The bare decimal string,
//! as GL sends it, is `"100.00"` (F6). Both decode to an exact `Decimal`. The stored value is
//! never rounded; display uses [`crate::money::format_amount`].

use rust_decimal::Decimal;
use serde_json::Value;

use crate::money::format_amount;

/// A money value from the server, in either wire shape.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WireMoney {
    /// The Money object: an amount and its currency code.
    Object { amount: Decimal, currency: String },
    /// A bare decimal in the reporting currency (USD in v1).
    Bare(Decimal),
}

impl WireMoney {
    /// The exact amount, whichever shape it came in.
    pub fn amount(&self) -> Decimal {
        match self {
            WireMoney::Object { amount, .. } => *amount,
            WireMoney::Bare(amount) => *amount,
        }
    }
}

/// Why a server money value could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireMoneyError {
    /// Not a string, and not an object with `amount` and `currency`.
    Shape,
    /// The amount text is not a plain decimal.
    Amount(String),
}

/// Read a money value from the server. An amount may be a string or a number in the object; a
/// number is read through its text form so no binary float is involved.
pub fn parse_wire_money(value: &Value) -> Result<WireMoney, WireMoneyError> {
    match value {
        Value::String(text) => decimal(text).map(WireMoney::Bare),
        Value::Object(map) => {
            let amount = match map.get("amount") {
                Some(Value::String(text)) => decimal(text)?,
                Some(Value::Number(number)) => decimal(&number.to_string())?,
                _ => return Err(WireMoneyError::Shape),
            };
            let currency = map
                .get("currency")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .ok_or(WireMoneyError::Shape)?;
            Ok(WireMoney::Object {
                amount,
                currency: currency.to_string(),
            })
        }
        _ => Err(WireMoneyError::Shape),
    }
}

/// Display text: `1,234.50 USD` for the object, `1,234.50` for the bare decimal.
pub fn format_wire(money: &WireMoney) -> String {
    match money {
        WireMoney::Object { amount, currency } => format!("{} {currency}", format_amount(*amount)),
        WireMoney::Bare(amount) => format_amount(*amount),
    }
}

fn decimal(text: &str) -> Result<Decimal, WireMoneyError> {
    // Server amounts are read as exact decimals. They may be negative (a balance) and may carry
    // more places than a user may type, so the user-input rules in `parse_amount` do not apply.
    let text = text.trim();
    text.parse::<Decimal>()
        .map_err(|_| WireMoneyError::Amount(text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_bare_decimal_string_is_read_exactly() {
        let value = parse_wire_money(&json!("100.00")).unwrap();
        assert_eq!(value, WireMoney::Bare(Decimal::new(10000, 2)));
        assert_eq!(format_wire(&value), "100.00");
    }

    #[test]
    fn the_money_object_keeps_its_currency() {
        let value = parse_wire_money(&json!({"amount": "1234.5", "currency": "USD"})).unwrap();
        assert_eq!(format_wire(&value), "1,234.50 USD");
        assert_eq!(value.amount(), Decimal::new(12345, 1));
    }

    #[test]
    fn a_numeric_amount_is_read_through_its_text() {
        let value = parse_wire_money(&json!({"amount": 0.1, "currency": "USD"})).unwrap();
        assert_eq!(value.amount(), "0.1".parse::<Decimal>().unwrap());
    }

    #[test]
    fn the_stored_value_is_not_rounded_for_display() {
        let value = parse_wire_money(&json!("1.005")).unwrap();
        assert_eq!(value.amount(), "1.005".parse::<Decimal>().unwrap());
    }

    #[test]
    fn a_missing_currency_or_a_wrong_shape_is_refused() {
        assert_eq!(
            parse_wire_money(&json!({"amount": "1.00"})),
            Err(WireMoneyError::Shape)
        );
        assert_eq!(parse_wire_money(&json!(42)), Err(WireMoneyError::Shape));
        assert!(matches!(
            parse_wire_money(&json!("ten")),
            Err(WireMoneyError::Amount(_))
        ));
    }
}
