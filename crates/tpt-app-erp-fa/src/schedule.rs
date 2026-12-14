//! The asset schedule screen (`/fa/assets/:id/schedule`): one row per depreciation period of an asset, with the charge
//! for the period, the accumulated depreciation and the net book value. The server reads
//! `GET /fa/assets/{id}/schedule`, which answers `{"periods": [...]}`. Every amount is computed by the server and shown
//! as sent; the app does not recompute any of them. Read only.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// One depreciation period of an asset.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Period {
    pub period: Value,
    pub depreciation: Value,
    pub accumulated: Value,
    pub net: Value,
}

/// The schedule answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Schedule {
    pub periods: Vec<Period>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ScheduleMsg {
    /// Load the schedule of this asset id.
    Load(String),
}

/// The per-app state: the asset last asked for and its schedule.
pub struct ScheduleState {
    pub asked: Signal<String>,
    pub report: Rc<Report<Schedule>>,
}

impl Default for ScheduleState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// The schedule module at `/fa/assets/:id/schedule`. Reached from an asset, so it has no nav link of its own.
pub struct ScheduleModule;

impl Module for ScheduleModule {
    fn id(&self) -> &'static str {
        "fa-schedule"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fa/assets/:id/schedule",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&schedule_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ScheduleMsg>() else {
            return Update::Ignored;
        };
        match message {
            ScheduleMsg::Load(id) => {
                let st = schedule_of(state);
                st.asked.set(id.clone());
                let path = format!("/fa/assets/{}/schedule", percent_encode(id));
                Report::load(&st.report, state, &path, decode);
            }
        }
        Update::Stay
    }
}

/// The schedule state of this app.
pub fn schedule_of(state: &AppState) -> Rc<ScheduleState> {
    state.module_state::<ScheduleState>()
}

/// A server amount as display text, or its raw text when it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => plain(value),
    }
}

/// The schedule screen for the asset in the route. Nothing is shown under a route for a different asset.
pub fn screen(st: &ScheduleState, id: &str) -> UITree<Msg> {
    let asked = st.asked.get();
    let report = st.report.slot.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Depreciation schedule".to_string());
        c.button("Load schedule")
            .on_click(msg(ScheduleMsg::Load(id.clone())));
        match &report {
            Slot::Ready(schedule) if asked == id => {
                if schedule.periods.is_empty() {
                    c.text("This asset has no depreciation periods.".to_string());
                }
                for period in &schedule.periods {
                    c.text(format!(
                        "Period {}: charge {}, accumulated {}, net book value {}.",
                        plain(&period.period),
                        money_text(&period.depreciation),
                        money_text(&period.accumulated),
                        money_text(&period.net)
                    ));
                }
            }
            Slot::Ready(_) => {}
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

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: ScheduleMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Schedule, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schedule_shows_each_period_as_the_server_sent_it() {
        let text = r#"{"periods":[{"period":"2026-12","depreciation":{"amount":"250.00","currency":"USD"},"accumulated":{"amount":"250.00","currency":"USD"},"net":{"amount":"9750.00","currency":"USD"}}]}"#;
        let schedule = decode(text).expect("the server shape decodes");
        assert_eq!(money_text(&schedule.periods[0].net), "9,750.00 USD");
        assert_eq!(plain(&schedule.periods[0].period), "2026-12");
    }

    #[test]
    fn a_malformed_schedule_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
