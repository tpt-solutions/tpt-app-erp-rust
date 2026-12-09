//! K11: scale and weight entry (shared-kit.md).
//!
//! The scale reaches the server over MQTT. The widget shows the server's latest reading and never
//! reads a scale itself. Gross and tare are entered or taken from a reading; net is always
//! computed here as gross minus tare and is read-only. A value typed by hand is marked as manual
//! so the record can show it.

use std::str::FromStr;

use rust_decimal::Decimal;

/// Where a weight came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Scale,
    Manual,
}

/// The server's latest reading from a scale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub weight: Decimal,
    /// Unix seconds, as the server stamped it.
    pub at: i64,
}

/// Why a weight entry cannot be used yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeightProblem {
    /// The text is not a plain decimal.
    NotANumber(String),
    Negative,
    TareAboveGross,
}

impl WeightProblem {
    /// The sentence shown next to the field.
    pub fn message(&self) -> String {
        match self {
            WeightProblem::NotANumber(text) => format!("\"{text}\" is not a weight."),
            WeightProblem::Negative => "A weight cannot be negative.".into(),
            WeightProblem::TareAboveGross => "Tare cannot be more than gross.".into(),
        }
    }
}

/// A gross, tare and net weight, with the source of each entered value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeightEntry {
    gross: Decimal,
    tare: Decimal,
    gross_source: Source,
}

impl Default for WeightEntry {
    fn default() -> Self {
        Self {
            gross: Decimal::ZERO,
            tare: Decimal::ZERO,
            gross_source: Source::Manual,
        }
    }
}

impl WeightEntry {
    /// Take the gross weight from the server's latest reading.
    pub fn from_scale(&mut self, reading: &Reading) {
        self.gross = reading.weight;
        self.gross_source = Source::Scale;
    }

    /// Type the gross weight by hand. The value is marked manual.
    pub fn set_gross(&mut self, text: &str) -> Result<(), WeightProblem> {
        self.gross = parse(text)?;
        self.gross_source = Source::Manual;
        Ok(())
    }

    /// Type the tare weight.
    pub fn set_tare(&mut self, text: &str) -> Result<(), WeightProblem> {
        self.tare = parse(text)?;
        Ok(())
    }

    /// Net weight, gross minus tare. Refused when the two do not make sense together.
    pub fn net(&self) -> Result<Decimal, WeightProblem> {
        if self.gross.is_sign_negative() || self.tare.is_sign_negative() {
            return Err(WeightProblem::Negative);
        }
        if self.tare > self.gross {
            return Err(WeightProblem::TareAboveGross);
        }
        Ok(self.gross - self.tare)
    }

    /// Whether the gross weight was typed by hand rather than read from the scale.
    pub fn is_manual(&self) -> bool {
        self.gross_source == Source::Manual
    }

    pub fn gross(&self) -> Decimal {
        self.gross
    }

    pub fn tare(&self) -> Decimal {
        self.tare
    }
}

fn parse(text: &str) -> Result<Decimal, WeightProblem> {
    let trimmed = text.trim();
    let value =
        Decimal::from_str(trimmed).map_err(|_| WeightProblem::NotANumber(trimmed.to_string()))?;
    if value.is_sign_negative() {
        return Err(WeightProblem::Negative);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    #[test]
    fn net_is_gross_minus_tare_and_exact() {
        let mut entry = WeightEntry::default();
        entry.set_gross("1250.75").unwrap();
        entry.set_tare("0.25").unwrap();
        assert_eq!(entry.net(), Ok(d("1250.50")));
    }

    #[test]
    fn a_scale_reading_is_not_marked_manual_and_a_typed_gross_is() {
        let mut entry = WeightEntry::default();
        entry.from_scale(&Reading {
            weight: d("800"),
            at: 1,
        });
        assert!(!entry.is_manual());
        entry.set_gross("801").unwrap();
        assert!(entry.is_manual());
    }

    #[test]
    fn tare_above_gross_and_negative_values_are_refused() {
        let mut entry = WeightEntry::default();
        entry.set_gross("10").unwrap();
        entry.set_tare("12").unwrap();
        assert_eq!(entry.net(), Err(WeightProblem::TareAboveGross));
        assert_eq!(entry.set_tare("-1"), Err(WeightProblem::Negative));
    }

    #[test]
    fn text_that_is_not_a_number_is_named_back_to_the_user() {
        let mut entry = WeightEntry::default();
        let problem = entry.set_gross("ten kilos").unwrap_err();
        assert_eq!(
            problem.message(),
            "\"ten kilos\" is not a weight.".to_string()
        );
        assert_eq!(
            entry.gross(),
            Decimal::ZERO,
            "a bad entry keeps the old value"
        );
    }
}
