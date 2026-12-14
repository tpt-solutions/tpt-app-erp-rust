//! The lot trace (`/qms/trace`): the quality history of one subject, its inspections and non-conformances,
//! in time order. Read only; the server reads `GET /qms/trace?lot=` and answers 404 when nothing is recorded
//! against the subject. This vertical's records only: the cross-domain trace is the server's to add.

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

/// Who may read the trace. Mirrors the server's `VIEW_ROLES` for `qms`.
pub const TRACE_ROLES: &[&str] = &["auditor", "inspector", "quality_manager", "admin"];

/// One inspection in the trace.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct InspectionEntry {
    pub id: Value,
    pub status: Value,
    #[serde(default)]
    pub outcome: Option<Value>,
    #[serde(default)]
    pub inspector: Option<Value>,
    #[serde(default)]
    pub created_at: Value,
}

/// One non-conformance in the trace.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NcEntry {
    pub id: Value,
    pub source: Value,
    pub severity: Value,
    pub status: Value,
    pub description: Value,
    #[serde(default)]
    pub raised_by: Option<Value>,
    #[serde(default)]
    pub created_at: Value,
}

/// The trace answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Trace {
    pub subject: String,
    pub inspections: Vec<InspectionEntry>,
    pub nonconformances: Vec<NcEntry>,
}

/// The per-app state of the trace screen: the typed subject and the report on screen.
pub struct TraceState {
    pub lot: Signal<String>,
    pub report: Rc<Report<Trace>>,
}

impl Default for TraceState {
    fn default() -> Self {
        Self {
            lot: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum TraceMsg {
    /// The subject typed in the lot field.
    Lot(String),
    /// Load the trace for the typed subject.
    Load,
}

/// The trace module: a read-only view at `/qms/trace`.
pub struct TraceModule;

impl Module for TraceModule {
    fn id(&self) -> &'static str {
        "qms-trace"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Lot trace",
            "/qms/trace",
            Access::Roles(TRACE_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/qms/trace",
            Access::Roles(TRACE_ROLES),
            move |_: &Params| screen(&trace_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<TraceMsg>() else {
            return Update::Ignored;
        };
        let st = trace_of(state);
        match message {
            TraceMsg::Lot(text) => st.lot.set(text.clone()),
            TraceMsg::Load => {
                let lot = st.lot.get().trim().to_string();
                if lot.is_empty() {
                    st.report.fail(ApiError::BadRequest(
                        "Enter the lot or subject to trace.".into(),
                    ));
                } else {
                    Report::load(
                        &st.report,
                        state,
                        &format!("/qms/trace?lot={}", percent_encode(&lot)),
                        decode,
                    );
                }
            }
        }
        Update::Stay
    }
}

/// The trace state of this app.
pub fn trace_of(state: &AppState) -> Rc<TraceState> {
    state.module_state::<TraceState>()
}

/// The trace screen body.
pub fn screen(state: &TraceState) -> UITree<Msg> {
    let slot = state.report.slot.get();
    let lot = state.lot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Lot trace".to_string());
        c.text("The quality history of one lot or subject, in time order.".to_string());
        c.input(lot)
            .aria("label", "Lot or subject")
            .on_input(|v| msg(TraceMsg::Lot(v)));
        c.button("Trace").on_click(msg(TraceMsg::Load));
        match &slot {
            Slot::Ready(trace) => {
                c.text(format!(
                    "{}: {} inspections, {} non-conformances.",
                    trace.subject,
                    trace.inspections.len(),
                    trace.nonconformances.len()
                ));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.heading(3, "Inspections".to_string());
                    t.data_grid(
                        ["Id", "Status", "Outcome", "Inspector", "Created"],
                        trace.inspections.iter().map(|i| {
                            [
                                plain(&i.id),
                                plain(&i.status),
                                i.outcome.as_ref().map(plain).unwrap_or_default(),
                                i.inspector.as_ref().map(plain).unwrap_or_default(),
                                plain(&i.created_at),
                            ]
                        }),
                    );
                    t.heading(3, "Non-conformances".to_string());
                    t.data_grid(
                        [
                            "Id",
                            "Source",
                            "Severity",
                            "Status",
                            "Description",
                            "Raised by",
                            "Created",
                        ],
                        trace.nonconformances.iter().map(|n| {
                            [
                                plain(&n.id),
                                plain(&n.source),
                                plain(&n.severity),
                                plain(&n.status),
                                plain(&n.description),
                                n.raised_by.as_ref().map(plain).unwrap_or_default(),
                                plain(&n.created_at),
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

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: TraceMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Trace, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trace_decodes_both_lists() {
        let text = r#"{"subject":"LOT-1",
            "inspections":[{"id":"i1","status":"completed","outcome":"pass","inspector":"Ana","created_at":"2026-12-01T09:00:00Z"}],
            "nonconformances":[{"id":"n1","source":"inspection","severity":"major","status":"open","description":"Dent","raised_by":"Ana","created_at":"2026-12-02T09:00:00Z"}]}"#;
        let trace = decode(text).expect("the server shape decodes");
        assert_eq!(trace.subject, "LOT-1");
        assert_eq!(plain(&trace.nonconformances[0].description), "Dent");
        assert_eq!(
            trace.inspections[0].outcome.as_ref().map(plain).as_deref(),
            Some("pass")
        );
    }

    #[test]
    fn a_trace_with_no_outcome_or_inspector_still_decodes() {
        let text = r#"{"subject":"LOT-2","inspections":[{"id":"i2","status":"open"}],"nonconformances":[]}"#;
        let trace = decode(text).expect("optional fields may be absent");
        assert_eq!(trace.inspections[0].outcome, None);
    }

    #[test]
    fn a_malformed_trace_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
