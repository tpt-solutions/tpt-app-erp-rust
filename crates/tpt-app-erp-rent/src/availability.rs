//! The availability check (`/rent/availability`): is a resource free for a window, and if not, which bookings
//! overlap it. Read only; the server reads `GET /rent/availability?resource=&from=&to=` and answers
//! `{free, conflicts}`. The server checks the window (it must end after it starts) and answers 422 with its
//! own message, which the screen shows as sent.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may check availability. Mirrors the server's `VIEW_ROLES` for `rent`.
pub const AVAILABILITY_ROLES: &[&str] = &["viewer", "agent", "rental_manager", "admin"];

/// One booking that overlaps the window.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Conflict {
    pub id: Value,
    pub customer: Value,
    pub start: Value,
    pub end: Value,
    pub status: Value,
}

/// The availability answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Availability {
    pub free: bool,
    pub conflicts: Vec<Conflict>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum AvailabilityMsg {
    Resource(String),
    From(String),
    To(String),
    /// Check the typed resource and window.
    Check,
}

/// The per-app state: the typed resource and window, and the answer on screen.
pub struct AvailabilityState {
    pub resource: Signal<String>,
    pub from: Signal<String>,
    pub to: Signal<String>,
    pub report: Rc<Report<Availability>>,
}

impl Default for AvailabilityState {
    fn default() -> Self {
        Self {
            resource: Signal::new(String::new()),
            from: Signal::new(String::new()),
            to: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// The availability module: a read-only check at `/rent/availability`.
pub struct AvailabilityModule;

impl Module for AvailabilityModule {
    fn id(&self) -> &'static str {
        "rent-availability"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Availability",
            "/rent/availability",
            Access::Roles(AVAILABILITY_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/rent/availability",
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
            AvailabilityMsg::Resource(text) => st.resource.set(text.clone()),
            AvailabilityMsg::From(text) => st.from.set(text.clone()),
            AvailabilityMsg::To(text) => st.to.set(text.clone()),
            AvailabilityMsg::Check => {
                let resource = st.resource.get().trim().to_string();
                let from = st.from.get().trim().to_string();
                let to = st.to.get().trim().to_string();
                if resource.is_empty() || from.is_empty() || to.is_empty() {
                    st.report.fail(ApiError::BadRequest(
                        "Enter the resource and both ends of the window.".into(),
                    ));
                } else {
                    Report::load(
                        &st.report,
                        state,
                        &format!(
                            "/rent/availability?resource={}&from={}&to={}",
                            percent_encode(&resource),
                            percent_encode(&from),
                            percent_encode(&to)
                        ),
                        decode,
                    );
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

/// The availability screen body.
pub fn screen(state: &AvailabilityState) -> UITree<Msg> {
    let slot = state.report.slot.get();
    let resource = state.resource.get();
    let from = state.from.get();
    let to = state.to.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Availability".to_string());
        c.text("Is a resource free for a window? If not, these bookings overlap it.".to_string());
        c.input(resource)
            .aria("label", "Resource id")
            .on_input(|v| msg(AvailabilityMsg::Resource(v)));
        c.input(from)
            .aria("label", "From (date and time, UTC)")
            .on_input(|v| msg(AvailabilityMsg::From(v)));
        c.input(to)
            .aria("label", "To (date and time, UTC)")
            .on_input(|v| msg(AvailabilityMsg::To(v)));
        c.button("Check availability")
            .on_click(msg(AvailabilityMsg::Check));
        match &slot {
            Slot::Ready(answer) if answer.free => {
                c.text("The resource is free in that window.".to_string());
            }
            Slot::Ready(answer) => {
                c.text(format!(
                    "{} booking(s) overlap that window.",
                    answer.conflicts.len()
                ));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Booking", "Customer", "Start", "End", "Status"],
                        answer.conflicts.iter().map(|b| {
                            [
                                plain(&b.id),
                                plain(&b.customer),
                                plain(&b.start),
                                plain(&b.end),
                                plain(&b.status),
                            ]
                        }),
                    );
                }))
                .class("table-scroll");
            }
            Slot::Loading(_) => {
                c.text("Checking…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
    })
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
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
    fn a_free_answer_has_no_conflicts() {
        let answer = decode(r#"{"free":true,"conflicts":[]}"#).expect("decodes");
        assert!(answer.free);
        assert!(answer.conflicts.is_empty());
    }

    #[test]
    fn a_busy_answer_lists_each_overlapping_booking() {
        let text = r#"{"free":false,"conflicts":[{"id":"b1","customer":"c1","start":"2026-12-20T09:00:00Z","end":"2026-12-21T09:00:00Z","status":"booked"}]}"#;
        let answer = decode(text).expect("decodes");
        assert!(!answer.free);
        assert_eq!(plain(&answer.conflicts[0].status), "booked");
    }

    #[test]
    fn a_malformed_answer_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
