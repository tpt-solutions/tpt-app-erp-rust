//! The vessel board (`/brew/board`): each tank and barrel with what it holds now, how full it is and the batch it holds.
//!
//! Read only. The server reads `GET /brew/vessels`, and the screen reads it when the user asks, so the board never
//! polls. Fill is litres held over capacity; a vessel with no capacity on record shows no percentage.

use std::any::Any;
use std::rc::Rc;

use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::trace::{plain, TRACE_ROLES};

/// Who may open the vessel board. Mirrors the server's `VIEW_ROLES` for `brew`, as the lot trace does.
pub const BOARD_ROLES: &[&str] = TRACE_ROLES;

/// One vessel on the board, as the server sends it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vessel {
    pub id: Value,
    pub name: String,
    pub kind: Value,
    pub capacity_litres: Value,
    pub content_litres: Value,
    /// The batch the content belongs to, or null when the vessel is empty.
    #[serde(default)]
    pub batch: Value,
}

/// The vessel list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vessels {
    pub vessels: Vec<Vessel>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BoardMsg {
    /// Load the vessels.
    Load,
}

/// The per-app state of the vessel board.
#[derive(Default)]
pub struct BoardState {
    pub vessels: Rc<Report<Vessels>>,
}

/// The vessel board module at `/brew/board`.
pub struct BoardModule;

impl Module for BoardModule {
    fn id(&self) -> &'static str {
        "brew-board"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Vessel board",
            "/brew/board",
            Access::Roles(BOARD_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/brew/board",
            Access::Roles(BOARD_ROLES),
            move |_: &Params| screen(&board_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BoardMsg>() else {
            return Update::Ignored;
        };
        match message {
            BoardMsg::Load => {
                Report::load(&board_of(state).vessels, state, "/brew/vessels", decode);
            }
        }
        Update::Stay
    }
}

/// The vessel board state of this app.
pub fn board_of(state: &AppState) -> Rc<BoardState> {
    state.module_state::<BoardState>()
}

/// A server number as a decimal: a JSON number or a numeric string. Anything else is `None`.
pub fn decimal_of(value: &Value) -> Option<Decimal> {
    match value {
        Value::String(text) => text.parse().ok(),
        Value::Number(number) => number.to_string().parse().ok(),
        _ => None,
    }
}

/// The line that says how full a vessel is, from its litres held and its capacity.
pub fn fill_text(content: &Value, capacity: &Value) -> String {
    let (Some(held), Some(capacity)) = (decimal_of(content), decimal_of(capacity)) else {
        return "Capacity not on record.".into();
    };
    if capacity <= Decimal::ZERO {
        return format!("{held} litres held; capacity not on record.");
    }
    let percent = (held * Decimal::from(100) / capacity).round_dp(0);
    format!("{held} of {capacity} litres ({percent}% full).")
}

/// Whether a vessel holds no batch.
pub fn is_empty(batch: &Value) -> bool {
    batch.is_null() || plain(batch).is_empty()
}

/// The line that says what a vessel holds: its batch, or that it is empty.
pub fn content_text(batch: &Value) -> String {
    if is_empty(batch) {
        "Empty.".into()
    } else {
        format!("Holds batch {}.", plain(batch))
    }
}

/// The vessel board body.
pub fn screen(state: &BoardState) -> UITree<Msg> {
    let slot = state.vessels.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Vessel board".to_string());
        c.text("Each tank and barrel with what it holds and how full it is.".to_string());
        c.button("Load vessels").on_click(msg(BoardMsg::Load));
        match &slot {
            Slot::Ready(list) if list.vessels.is_empty() => {
                c.text("No vessels yet.".to_string());
            }
            Slot::Ready(list) => {
                let empty = list.vessels.iter().filter(|v| is_empty(&v.batch)).count();
                c.text(format!("{} vessels, {} empty.", list.vessels.len(), empty));
                for vessel in &list.vessels {
                    c.heading(3, vessel.name.clone());
                    c.text(format!("{}.", plain(&vessel.kind)));
                    c.text(fill_text(&vessel.content_litres, &vessel.capacity_litres));
                    c.text(content_text(&vessel.batch));
                }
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

fn msg(message: BoardMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Vessels, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_vessel_list_decodes_with_a_null_batch_for_an_empty_vessel() {
        let text = r#"{"vessels":[
            {"id":"v1","name":"FV-1","kind":"tank","capacity_litres":"1000","content_litres":"250.5","batch":"b7"},
            {"id":"v2","name":"BT-3","kind":"barrel","capacity_litres":"225","content_litres":"0","batch":null}
        ]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.vessels.len(), 2);
        assert_eq!(list.vessels[1].name, "BT-3");
        assert!(list.vessels[1].batch.is_null());
    }

    #[test]
    fn fill_is_litres_held_over_capacity_as_a_whole_percentage() {
        assert_eq!(
            fill_text(&json!("250"), &json!("1000")),
            "250 of 1000 litres (25% full)."
        );
        assert_eq!(
            fill_text(&json!(225.0), &json!("225")),
            "225.0 of 225 litres (100% full)."
        );
    }

    #[test]
    fn a_vessel_with_no_capacity_shows_no_percentage() {
        assert_eq!(
            fill_text(&json!("10"), &json!(null)),
            "Capacity not on record."
        );
        assert_eq!(
            fill_text(&json!("10"), &json!("0")),
            "10 litres held; capacity not on record."
        );
    }

    #[test]
    fn an_empty_vessel_says_so_and_a_filled_one_names_its_batch() {
        assert_eq!(content_text(&Value::Null), "Empty.");
        assert_eq!(content_text(&json!("")), "Empty.");
        assert_eq!(content_text(&json!("b7")), "Holds batch b7.");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("nope"), Err(ApiError::Decode(_))));
    }
}
