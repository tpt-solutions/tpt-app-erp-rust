//! The asset downtime screen (`/cmms/assets/:id/downtime`): each breakdown work order on one asset that has both a start
//! and a finish, with the hours it ran, and the total. The server reads `GET /cmms/assets/{id}/downtime`, which answers
//! `{"events": [...], "total_hours": ...}`. Read only; the server counts only breakdowns that were started and completed.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// One breakdown that ran.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DowntimeEvent {
    pub work_order: Value,
    pub started_at: String,
    pub completed_at: String,
    pub hours: Value,
}

/// The downtime answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Downtime {
    pub events: Vec<DowntimeEvent>,
    pub total_hours: Value,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum DowntimeMsg {
    /// Load the downtime of this asset id.
    Load(String),
}

/// The per-app state: the asset last asked for and its answer.
pub struct DowntimeState {
    pub asked: Signal<String>,
    pub report: Rc<Report<Downtime>>,
}

impl Default for DowntimeState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// The downtime module at `/cmms/assets/:id/downtime`. Reached from an asset, so it has no nav link of its own.
pub struct DowntimeModule;

impl Module for DowntimeModule {
    fn id(&self) -> &'static str {
        "cmms-downtime"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/cmms/assets/:id/downtime",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&downtime_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<DowntimeMsg>() else {
            return Update::Ignored;
        };
        match message {
            DowntimeMsg::Load(id) => {
                let st = downtime_of(state);
                st.asked.set(id.clone());
                let path = format!("/cmms/assets/{}/downtime", percent_encode(id));
                Report::load(&st.report, state, &path, decode);
            }
        }
        Update::Stay
    }
}

/// The downtime state of this app.
pub fn downtime_of(state: &AppState) -> Rc<DowntimeState> {
    state.module_state::<DowntimeState>()
}

/// The downtime screen for the asset in the route. Nothing is shown under a route for a different asset.
pub fn screen(st: &DowntimeState, id: &str) -> UITree<Msg> {
    let asked = st.asked.get();
    let report = st.report.slot.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Asset downtime".to_string());
        c.button("Load downtime")
            .on_click(msg(DowntimeMsg::Load(id.clone())));
        match &report {
            Slot::Ready(downtime) if asked == id => {
                c.text(format!(
                    "Total downtime {} hours.",
                    plain(&downtime.total_hours)
                ));
                if downtime.events.is_empty() {
                    c.text("No breakdown has run on this asset.".to_string());
                }
                for event in &downtime.events {
                    c.text(format!(
                        "Work order {}: from {} to {}, {} hours.",
                        plain(&event.work_order),
                        event.started_at,
                        event.completed_at,
                        plain(&event.hours)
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

fn msg(message: DowntimeMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Downtime, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downtime_answer_decodes_each_event_and_the_total() {
        let text = r#"{"events":[{"work_order":"wo1","started_at":"2026-12-01T08:00:00Z","completed_at":"2026-12-01T10:30:00Z","hours":"2.50"}],"total_hours":"2.50"}"#;
        let downtime = decode(text).expect("the server shape decodes");
        assert_eq!(downtime.events.len(), 1);
        assert_eq!(plain(&downtime.total_hours), "2.50");
    }

    #[test]
    fn a_malformed_answer_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
