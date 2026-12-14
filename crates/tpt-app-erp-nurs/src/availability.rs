//! The availability view (`/nurs/availability`): the saleable plants ready by a date, by batch, oldest
//! ready first. Read only; the server reads `GET /nurs/availability?from=YYYY-MM-DD` and counts the
//! unreserved plants, and respects withdrawal.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read availability. Mirrors the server's `VIEW_ROLES` for `nurs`.
pub const AVAILABILITY_ROLES: &[&str] = &["viewer", "grower", "sales", "manager", "admin"];

/// One batch's saleable plants. Ids are read as the server writes them, so they stay plain values.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Row {
    pub batch: Value,
    pub variety: Value,
    #[serde(default)]
    pub ready_on: Value,
    pub available: u64,
}

/// The availability answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Availability {
    pub availability: Vec<Row>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum AvailabilityMsg {
    /// The date typed in the "ready by" field.
    From(String),
    /// Load the availability for the typed date.
    Load,
}

/// The per-app state of the availability screen: the typed date and the report on screen.
pub struct AvailabilityState {
    pub from: Signal<String>,
    pub report: Rc<Report<Availability>>,
}

impl Default for AvailabilityState {
    fn default() -> Self {
        Self {
            from: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// The availability module: a read-only view at `/nurs/availability`.
pub struct AvailabilityModule;

impl Module for AvailabilityModule {
    fn id(&self) -> &'static str {
        "nurs-availability"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Availability",
            "/nurs/availability",
            Access::Roles(AVAILABILITY_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/nurs/availability",
            Access::Roles(AVAILABILITY_ROLES),
            move |_: &Params| screen(&availability_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<AvailabilityMsg>() else {
            return Update::Ignored;
        };
        let st = availability_of(state);
        match message {
            AvailabilityMsg::From(text) => st.from.set(text.clone()),
            AvailabilityMsg::Load => {
                let from = st.from.get();
                if valid_day(&from) {
                    Report::load(
                        &st.report,
                        state,
                        &format!("/nurs/availability?from={from}"),
                        decode,
                    );
                } else {
                    st.report
                        .fail(ApiError::BadRequest("Enter the date as YYYY-MM-DD.".into()));
                }
            }
        }
        Update::Stay
    }
}

/// The availability state of this app.
pub fn availability_of(state: &AppState) -> Rc<AvailabilityState> {
    state.module_state::<AvailabilityState>()
}

/// Whether the text is a calendar day written `YYYY-MM-DD`. The server checks it again; this only
/// stops a malformed day being sent.
pub fn valid_day(text: &str) -> bool {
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

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The availability screen body.
pub fn screen(state: &AvailabilityState) -> UITree<Msg> {
    let slot = state.report.slot.get();
    let from = state.from.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Availability".to_string());
        c.text(
            "Saleable plants ready by the date, by batch. Each figure is unreserved plants."
                .to_string(),
        );
        c.input(from)
            .aria("label", "Ready by (YYYY-MM-DD)")
            .on_input(|v| msg(AvailabilityMsg::From(v)));
        c.button("Load availability")
            .on_click(msg(AvailabilityMsg::Load));
        match &slot {
            Slot::Ready(report) if report.availability.is_empty() => {
                c.text("Nothing is ready by that date.".to_string());
            }
            Slot::Ready(report) => {
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Batch", "Variety", "Ready on", "Available"],
                        report.availability.iter().map(|row| {
                            [
                                plain(&row.batch),
                                plain(&row.variety),
                                plain(&row.ready_on),
                                row.available.to_string(),
                            ]
                        }),
                    );
                }))
                .class("table-scroll");
            }
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
    })
}

fn msg(message: AvailabilityMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Availability, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_availability_answer_decodes_each_batch() {
        let text = r#"{"availability":[{"batch":"b1","variety":"v1","ready_on":"2026-12-01","available":40}]}"#;
        let answer = decode(text).expect("the server shape decodes");
        assert_eq!(answer.availability[0].available, 40);
        assert_eq!(plain(&answer.availability[0].ready_on), "2026-12-01");
    }

    #[test]
    fn a_malformed_answer_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }

    #[test]
    fn only_a_calendar_day_is_sent() {
        assert!(valid_day("2026-12-15"));
        assert!(!valid_day("15/12/2026"));
        assert!(!valid_day("2026-13-01"));
    }
}
