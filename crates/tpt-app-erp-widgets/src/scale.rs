//! K11: scale and weight entry (shared-kit.md).
//!
//! The scale reaches the server over MQTT. The widget shows the server's latest reading and never
//! reads a scale itself. Gross and tare are entered or taken from a reading; net is always
//! computed here as gross minus tare and is read-only. A value typed by hand is marked as manual
//! so the record can show it.

use std::str::FromStr;

use rust_decimal::Decimal;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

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

/// What the entry screen holds: the texts the user typed, and the scale's latest reading if the
/// server has one. The texts are kept as typed, so a half-typed value such as `12.` is not
/// rewritten while the user is still typing it.
#[derive(Debug, Clone, Copy)]
pub struct Fields<'a> {
    pub gross_text: &'a str,
    pub tare_text: &'a str,
    pub latest: Option<&'a Reading>,
}

/// The weight entry (K11). Gross and tare are typed or taken from the scale; net is calculated
/// here, read only. `on_gross` and `on_tare` turn an edit into a screen message. `use_latest`, if
/// given, is the message for the "use the scale reading" button.
pub fn view<Msg: Clone + 'static>(
    fields: &Fields<'_>,
    on_gross: impl Fn(String) -> Msg + Send + Sync + 'static,
    on_tare: impl Fn(String) -> Msg + Send + Sync + 'static,
    use_latest: Option<Msg>,
) -> UITree<Msg> {
    let gross_text = fields.gross_text.trim();
    let tare_text = fields.tare_text.trim();
    let mut entry = WeightEntry::default();
    let gross_problem = if gross_text.is_empty() {
        None
    } else {
        entry.set_gross(gross_text).err()
    };
    let tare_problem = if tare_text.is_empty() {
        None
    } else {
        entry.set_tare(tare_text).err()
    };
    // Net is worked out only when both weights are usable. Otherwise its problem names the cause.
    let net = if gross_text.is_empty() || gross_problem.is_some() || tare_problem.is_some() {
        None
    } else {
        entry.net().ok()
    };
    let net_problem = match (&gross_problem, &tare_problem, gross_text.is_empty()) {
        (None, None, false) => entry.net().err(),
        _ => None,
    };
    let typed = parse_text(gross_text);
    let manual = match fields.latest {
        Some(reading) => typed != Some(reading.weight),
        None => true,
    };

    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Weight".to_string());
        if let Some(reading) = fields.latest {
            c.text(format!(
                "Latest scale reading: {} kg, at time {}",
                reading.weight, reading.at
            ));
            if let Some(message) = use_latest {
                c.button("Use the scale reading").on_click(message);
            }
        } else {
            c.text("No scale reading yet. Enter the weight by hand.".to_string());
        }

        c.text("Gross weight (kg)".to_string());
        {
            let field = c
                .input(fields.gross_text.to_string())
                .aria("label", "Gross weight (kg)")
                .on_input(on_gross);
            if gross_problem.is_some() {
                field.aria("describedby", "gross-error");
            }
        }
        if let Some(problem) = &gross_problem {
            c.with(ui::field_error("gross-error", &problem.message()));
        }

        c.text("Tare weight (kg)".to_string());
        {
            let field = c
                .input(fields.tare_text.to_string())
                .aria("label", "Tare weight (kg)")
                .on_input(on_tare);
            if tare_problem.is_some() {
                field.aria("describedby", "tare-error");
            }
        }
        if let Some(problem) = &tare_problem {
            c.with(ui::field_error("tare-error", &problem.message()));
        }

        match (net, &net_problem) {
            (Some(net), _) => {
                c.text(format!("Net weight: {net} kg"));
            }
            (None, Some(problem)) => {
                c.with(ui::field_error("net-error", &problem.message()));
            }
            (None, None) => {}
        }
        c.text(if manual {
            "Gross weight entered by hand.".to_string()
        } else {
            "Gross weight from the scale.".to_string()
        });
    })
}

fn parse_text(text: &str) -> Option<Decimal> {
    Decimal::from_str(text.trim()).ok()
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

    fn screen_text(ui: &UITree<String>) -> String {
        tpt_appfront::test::walk(ui)
            .into_iter()
            .filter_map(tpt_appfront::test::text_of)
            .map(str::to_string)
            .collect::<Vec<_>>()
            .join(" | ")
    }

    fn reading(weight: &str) -> Reading {
        Reading {
            weight: d(weight),
            at: 1_700_000_000,
        }
    }

    #[test]
    fn the_entry_view_shows_the_net_and_marks_a_weight_typed_over_the_scale_reading() {
        let latest = reading("800");
        let fields = Fields {
            gross_text: "1250.75",
            tare_text: "0.25",
            latest: Some(&latest),
        };
        let ui = view(
            &fields,
            |v| v,
            |v| v,
            Some("use the scale reading".to_string()),
        );
        let text = screen_text(&ui);
        assert!(text.contains("Net weight: 1250.50 kg"), "{text}");
        assert!(text.contains("entered by hand"), "{text}");
        assert!(text.contains("Use the scale reading"), "{text}");
        tpt_appfront::test::assert_accessible(&ui);
    }

    #[test]
    fn a_gross_equal_to_the_scale_reading_is_not_marked_manual() {
        let latest = reading("800");
        let fields = Fields {
            gross_text: "800",
            tare_text: "",
            latest: Some(&latest),
        };
        let text = screen_text(&view(&fields, |v| v, |v| v, None));
        assert!(text.contains("from the scale"), "{text}");
        assert!(text.contains("Net weight: 800 kg"), "{text}");
    }

    #[test]
    fn a_tare_above_gross_is_named_next_to_its_field_and_hides_the_net() {
        let fields = Fields {
            gross_text: "10",
            tare_text: "12",
            latest: None,
        };
        let ui = view(&fields, |v| v, |v| v, None);
        let text = screen_text(&ui);
        assert!(text.contains("Tare cannot be more than gross."), "{text}");
        assert!(!text.contains("Net weight:"), "{text}");
        tpt_appfront::test::assert_accessible(&ui);
    }

    #[test]
    fn with_no_reading_and_nothing_typed_the_screen_asks_for_the_weight_by_hand() {
        let fields = Fields {
            gross_text: "",
            tare_text: "",
            latest: None,
        };
        let text = screen_text(&view(&fields, |v| v, |v| v, None));
        assert!(
            text.contains("No scale reading yet. Enter the weight by hand."),
            "{text}"
        );
        assert!(!text.contains("Net weight:"), "{text}");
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
