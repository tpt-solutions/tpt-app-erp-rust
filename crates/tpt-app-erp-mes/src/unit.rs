//! The unit detail (`/mes/wip/:id`): one work-in-process unit's state, its rework count, its recorded defects, and
//! whether it has reached a terminal state. Read only; the server reads `GET /mes/wip/{id}` and answers 404 for an
//! unknown unit. The screen shows a unit only under its own route. Advancing, recording a defect and the rework,
//! finish, scrap and quarantine actions are not on this screen yet.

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

/// Who may read a unit. Mirrors the server's `VIEW_ROLES` for `mes`.
pub const UNIT_ROLES: &[&str] = &["viewer", "planner", "operator", "inspector", "admin"];

/// One unit's detail.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Unit {
    pub id: Value,
    pub state: Value,
    pub rework_count: u64,
    pub terminal: bool,
    #[serde(default)]
    pub defects: Vec<Value>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum UnitMsg {
    /// Load the unit with this id (`GET /mes/wip/{id}`).
    Load(String),
}

/// The per-app state of the unit detail screen.
pub type UnitState = Report<Unit>;

/// The unit detail module at `/mes/wip/:id`. Reached from the WIP board, so it has no nav link of its own.
pub struct UnitModule;

impl Module for UnitModule {
    fn id(&self) -> &'static str {
        "mes-unit"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/mes/wip/:id",
            Access::Roles(UNIT_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&unit_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<UnitMsg>() else {
            return Update::Ignored;
        };
        match message {
            UnitMsg::Load(id) => {
                Report::load(
                    &unit_of(state),
                    state,
                    &format!("/mes/wip/{}", percent_encode(id)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The unit detail state of this app.
pub fn unit_of(state: &AppState) -> Rc<UnitState> {
    state.module_state::<UnitState>()
}

/// The unit detail screen for the unit in the route.
pub fn screen(state: &UnitState, id: &str) -> UITree<Msg> {
    let slot = state.slot.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Unit detail".to_string());
        c.button("Load unit").on_click(msg(UnitMsg::Load(id.clone())));
        match &slot {
            // A unit other than the one in the route is not shown here.
            Slot::Ready(unit) if plain(&unit.id) == id => {
                c.text(format!("Unit {id}: {}.", plain(&unit.state)));
                c.text(format!("Rework cycles: {}.", unit.rework_count));
                c.text(if unit.terminal {
                    "The unit has reached a terminal state.".to_string()
                } else {
                    "The unit is still in production.".to_string()
                });
                if unit.defects.is_empty() {
                    c.text("No defects recorded.".to_string());
                } else {
                    c.heading(3, "Defects".to_string());
                    for defect in &unit.defects {
                        c.text(plain(defect));
                    }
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

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: UnitMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Unit, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_decodes_its_state_rework_and_defects() {
        let text = r#"{"id":"u1","state":"reworking","rework_count":2,"defects":["scratch"],"terminal":false}"#;
        let unit = decode(text).expect("the server shape decodes");
        assert_eq!(plain(&unit.state), "reworking");
        assert_eq!(unit.rework_count, 2);
        assert_eq!(unit.defects.len(), 1);
    }

    #[test]
    fn a_unit_with_no_defects_field_still_decodes() {
        let text = r#"{"id":"u2","state":"finished","rework_count":0,"terminal":true}"#;
        let unit = decode(text).expect("defects may be absent");
        assert!(unit.defects.is_empty());
        assert!(unit.terminal);
    }

    #[test]
    fn a_malformed_unit_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
