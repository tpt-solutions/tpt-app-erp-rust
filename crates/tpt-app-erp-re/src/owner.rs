//! The owner statement (`/re/owners/:id/statement`): the rent charged, received and balance across one owner's
//! properties. Read only; the server reads `GET /re/owners/{id}/statement`. An owner reads only their own; the
//! server refuses the rest with 403, and answers 404 when the owner has no property. The screen shows a statement
//! only when its owner is the one in the route.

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
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// Who may read an owner statement. Mirrors the server's `OWNER_ROLES` for `re`; the server also limits an owner
/// to their own.
pub const OWNER_ROLES: &[&str] = &["owner", "property_manager", "bookkeeper", "admin"];

/// One owner's statement.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OwnerStatement {
    pub owner: String,
    pub properties: u64,
    pub charged: Value,
    pub received: Value,
    pub balance: Value,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum OwnerMsg {
    /// Load the statement of this owner id (`GET /re/owners/{id}/statement`).
    Load(String),
}

/// The per-app state of the owner statement screen.
pub type OwnerState = Report<OwnerStatement>;

/// The owner statement module: a read-only screen at `/re/owners/:id/statement`. Reached from an owner, so it
/// has no nav link of its own.
pub struct OwnerModule;

impl Module for OwnerModule {
    fn id(&self) -> &'static str {
        "re-owner"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/re/owners/:id/statement",
            Access::Roles(OWNER_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&owner_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<OwnerMsg>() else {
            return Update::Ignored;
        };
        match message {
            OwnerMsg::Load(id) => {
                Report::load(
                    &owner_of(state),
                    state,
                    &format!("/re/owners/{}/statement", percent_encode(id)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The owner statement state of this app.
pub fn owner_of(state: &AppState) -> Rc<OwnerState> {
    state.module_state::<OwnerState>()
}

/// The owner statement screen for the owner in the route.
pub fn screen(state: &OwnerState, id: &str) -> UITree<Msg> {
    let slot = state.slot.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Owner statement".to_string());
        c.button("Load statement")
            .on_click(msg(OwnerMsg::Load(id.clone())));
        match &slot {
            // A statement for another owner is not shown under this route.
            Slot::Ready(statement) if statement.owner == id => {
                c.text(format!(
                    "{} propert{}: charged {}, received {}, balance owed {}.",
                    statement.properties,
                    if statement.properties == 1 {
                        "y"
                    } else {
                        "ies"
                    },
                    money_text(&statement.charged),
                    money_text(&statement.received),
                    money_text(&statement.balance)
                ));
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

/// A money value from the server as display text, or its raw text if it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => value.to_string(),
    }
}

fn msg(message: OwnerMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<OwnerStatement, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_statement_decodes_its_money() {
        let text = r#"{"owner":"o1","properties":2,"charged":{"amount":"1200","currency":"USD"},
            "received":{"amount":"1000","currency":"USD"},"balance":{"amount":"200","currency":"USD"}}"#;
        let statement = decode(text).expect("the server shape decodes");
        assert_eq!(statement.properties, 2);
        assert_eq!(money_text(&statement.balance), "200.00 USD");
    }

    #[test]
    fn a_malformed_statement_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
