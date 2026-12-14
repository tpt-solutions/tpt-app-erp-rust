//! The driver's hours (`/tms/drivers/:id`): the driving and on-duty time a driver has used and has left in the
//! current window, whether a break is due, and whether the driver is compliant. Read only; the server reads
//! `GET /tms/drivers/{id}/hours`. A driver reads their own; a dispatcher or admin reads any driver's. The server
//! refuses the rest with 403 and answers 404 for an unknown driver. The screen shows hours only under the driver in
//! its route.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// One driver's hours, as the server reports them. Times are seconds.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Hours {
    pub driver: String,
    pub driving_used_s: u64,
    pub driving_left_s: u64,
    pub on_duty_used_s: u64,
    pub on_duty_left_s: u64,
    pub break_required: bool,
    pub compliant: bool,
    #[serde(flatten)]
    pub rest: serde_json::Map<String, Value>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum HoursMsg {
    /// Load the hours of this driver id.
    Load(String),
}

/// The per-app state of the driver hours screen.
pub type HoursState = Report<Hours>;

/// The driver hours module at `/tms/drivers/:id`. Reached from a driver, so it has no nav link of its own.
pub struct HoursModule;

impl Module for HoursModule {
    fn id(&self) -> &'static str {
        "tms-hours"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/tms/drivers/:id",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&hours_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<HoursMsg>() else {
            return Update::Ignored;
        };
        match message {
            HoursMsg::Load(id) => {
                Report::load(
                    &hours_of(state),
                    state,
                    &format!("/tms/drivers/{}/hours", percent_encode(id)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The driver hours state of this app.
pub fn hours_of(state: &AppState) -> Rc<HoursState> {
    state.module_state::<HoursState>()
}

/// The driver hours screen for the driver in the route.
pub fn screen(state: &HoursState, id: &str) -> UITree<Msg> {
    let slot = state.slot.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Driver hours".to_string());
        c.button("Load hours")
            .on_click(msg(HoursMsg::Load(id.clone())));
        match &slot {
            // Hours for another driver are not shown under this route.
            Slot::Ready(hours) if hours.driver == id => {
                c.text(format!(
                    "Driving: {} used, {} left in the window.",
                    clock(hours.driving_used_s),
                    clock(hours.driving_left_s)
                ));
                c.text(format!(
                    "On duty: {} used, {} left in the window.",
                    clock(hours.on_duty_used_s),
                    clock(hours.on_duty_left_s)
                ));
                c.text(if hours.break_required {
                    "A rest break is due before more driving.".to_string()
                } else {
                    "No rest break is due yet.".to_string()
                });
                c.text(if hours.compliant {
                    "Compliant with the hours-of-service rules.".to_string()
                } else {
                    "Not compliant with the hours-of-service rules.".to_string()
                });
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

/// Seconds as hours and minutes, for example `3h 05m`.
pub fn clock(seconds: u64) -> String {
    format!("{}h {:02}m", seconds / 3600, (seconds % 3600) / 60)
}

fn msg(message: HoursMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Hours, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_decode_and_format_as_hours_and_minutes() {
        let text = r#"{"driver":"d1","driving_used_s":11100,"driving_left_s":3600,"on_duty_used_s":36000,"on_duty_left_s":14400,
            "break_required":true,"compliant":false,"extra":"kept"}"#;
        let hours = decode(text).expect("the server shape decodes");
        assert_eq!(clock(hours.driving_used_s), "3h 05m");
        assert!(hours.break_required);
        assert!(!hours.compliant);
    }

    #[test]
    fn a_malformed_answer_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
