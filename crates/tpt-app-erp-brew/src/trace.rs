//! The lot trace (`/brew/lots/:lot`): the batch a lot came from, its recipe, the vessels it passed through and its
//! readings. Read only; the server reads `GET /brew/lots/{lot}/trace` and answers 404 when no lot has that code.
//! The screen shows a trace only when its lot is the one in the route, as the AR statement does.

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

/// Who may read a lot trace. Mirrors the server's `VIEW_ROLES` for `brew`.
pub const TRACE_ROLES: &[&str] = &["viewer", "cellar", "brewmaster", "admin"];

/// The lot's batch, as the trace shows it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TraceBatch {
    pub id: Value,
    pub status: Value,
}

/// The recipe the batch was brewed from. The server sends it as null when the recipe is gone.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TraceRecipe {
    pub name: String,
    #[serde(default)]
    pub ingredients: Value,
}

/// One lot's trace.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Trace {
    pub lot: Value,
    pub batch: TraceBatch,
    #[serde(default)]
    pub recipe: Option<TraceRecipe>,
    #[serde(default)]
    pub vessels: Vec<Value>,
    #[serde(default)]
    pub readings: Vec<Value>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum TraceMsg {
    /// Load the trace of this lot code.
    Load(String),
}

/// The per-app state of the lot trace screen.
pub type TraceState = Report<Trace>;

/// The lot trace module: a read-only screen at `/brew/lots/:lot`. Reached from a batch or a lot, so it has no nav
/// link of its own.
pub struct TraceModule;

impl Module for TraceModule {
    fn id(&self) -> &'static str {
        "brew-trace"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/brew/lots/:lot",
            Access::Roles(TRACE_ROLES),
            move |params: &Params| {
                let lot = params.get("lot").cloned().unwrap_or_default();
                screen(&trace_of(&screen_state), &lot)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<TraceMsg>() else {
            return Update::Ignored;
        };
        match message {
            TraceMsg::Load(lot) => {
                Report::load(
                    &trace_of(state),
                    state,
                    &format!("/brew/lots/{}/trace", percent_encode(lot)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The lot trace state of this app.
pub fn trace_of(state: &AppState) -> Rc<TraceState> {
    state.module_state::<TraceState>()
}

/// The lot trace screen for the lot in the route.
pub fn screen(state: &TraceState, lot: &str) -> UITree<Msg> {
    let slot = state.slot.get();
    let lot = lot.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Lot trace".to_string());
        c.button("Load trace")
            .on_click(msg(TraceMsg::Load(lot.clone())));
        match &slot {
            // A trace for another lot is not shown under this route.
            Slot::Ready(trace) if lot_code(&trace.lot) == lot => {
                c.text(format!(
                    "Lot {lot}: batch {} ({}).",
                    plain(&trace.batch.id),
                    plain(&trace.batch.status)
                ));
                let recipe_line = match &trace.recipe {
                    Some(recipe) => format!("Recipe: {}.", recipe.name),
                    None => "Recipe: none on record.".to_string(),
                };
                c.text(recipe_line);
                c.text(format!("Vessels: {}.", list_or_none(&trace.vessels)));
                c.text(format!("Readings: {}.", trace.readings.len()));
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

/// The lot code of a trace's lot, read from the server's lot record.
fn lot_code(lot: &Value) -> String {
    lot.get("lot_code").map(plain).unwrap_or_default()
}

fn list_or_none(values: &[Value]) -> String {
    if values.is_empty() {
        return "none".into();
    }
    values.iter().map(plain).collect::<Vec<_>>().join(", ")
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
    fn a_trace_with_a_recipe_decodes_its_vessels_and_readings() {
        let text = r#"{"lot":{"lot_code":"L-42"},"batch":{"id":"b7","status":"packaged"},
            "recipe":{"name":"Pale ale","ingredients":["malt"]},"vessels":["FV-1","BT-3"],"readings":[{"gravity":1.01}],"shipments":null}"#;
        let trace = decode(text).expect("the server shape decodes");
        assert_eq!(lot_code(&trace.lot), "L-42");
        assert_eq!(
            trace.recipe.as_ref().map(|r| r.name.as_str()),
            Some("Pale ale")
        );
        assert_eq!(list_or_none(&trace.vessels), "FV-1, BT-3");
    }

    #[test]
    fn a_trace_with_no_recipe_still_decodes() {
        let text = r#"{"lot":{"lot_code":"L-1"},"batch":{"id":"b1","status":"brewing"},"recipe":null,"vessels":[],"readings":[]}"#;
        let trace = decode(text).expect("the recipe may be null");
        assert!(trace.recipe.is_none());
        assert_eq!(list_or_none(&trace.vessels), "none");
    }

    #[test]
    fn a_malformed_trace_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
