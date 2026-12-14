//! The deal board (`/crm/board`): the open and closed deals in one column per stage, in pipeline order. Read from
//! `GET /crm/deals` (`{"deals": [...]}`). A rep or manager moves a deal with `POST /crm/deals/{id}/stage` and body
//! `{"to": stage}`; the server refuses a move by someone who is not the owner or a manager, and the refusal text is
//! shown as the server sends it. Move buttons appear only for the roles that may move deals.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read the board. Mirrors the server's `VIEW_ROLES` for `crm`.
pub const BOARD_ROLES: &[&str] = &["viewer", "rep", "sales_manager", "admin"];
/// Who may move a deal. Mirrors the server's `REP_ROLES` for `crm`.
pub const MOVE_ROLES: &[&str] = &["rep", "sales_manager", "admin"];

/// The stages in pipeline order, as the server names them.
pub const STAGES: &[&str] = &[
    "Prospecting",
    "Qualification",
    "Proposal",
    "Negotiation",
    "Won",
    "Lost",
];

/// One deal on the board. Only the fields the board shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Deal {
    pub id: Value,
    pub name: String,
    pub stage: String,
    pub amount: Value,
    pub owner: String,
    #[serde(default)]
    pub probability: Value,
}

/// The deal list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Deals {
    pub deals: Vec<Deal>,
}

/// What the last move said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BoardMsg {
    /// Load the deals (`GET /crm/deals`).
    Load,
    /// Move the deal with this id to this stage.
    Move { id: String, to: String },
}

/// The per-app state of the board.
pub struct BoardState {
    pub deals: Rc<Report<Deals>>,
    pub post: Signal<Post>,
}

impl Default for BoardState {
    fn default() -> Self {
        Self {
            deals: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The deal board module at `/crm/board`.
pub struct BoardModule;

impl Module for BoardModule {
    fn id(&self) -> &'static str {
        "crm-board"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Deal board",
            "/crm/board",
            Access::Roles(BOARD_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/crm/board",
            Access::Roles(BOARD_ROLES),
            move |_: &Params| {
                let can_move = screen_state
                    .session
                    .current()
                    .is_some_and(|s| s.has_any_role(MOVE_ROLES));
                screen(&board_of(&screen_state), can_move)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BoardMsg>() else {
            return Update::Ignored;
        };
        match message {
            BoardMsg::Load => load(state),
            BoardMsg::Move { id, to } => move_deal(state, id, to),
        }
        Update::Stay
    }
}

/// The board state of this app.
pub fn board_of(state: &AppState) -> Rc<BoardState> {
    state.module_state::<BoardState>()
}

fn load(state: &AppState) {
    Report::load(&board_of(state).deals, state, "/crm/deals", decode);
}

/// Move one deal, then reload the board. The reload happens only when the server accepts the move.
fn move_deal(state: &AppState, id: &str, to: &str) {
    let st = board_of(state);
    st.post.set(Post::InFlight);
    let path = format!("/crm/deals/{}/stage", percent_encode(id));
    let body = json!({ "to": to }).to_string();
    let post = st.post.clone();
    let reload_state = state.clone();
    let target = to.to_string();
    call_server(
        state,
        Method::Post,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(format!("Moved the deal to {target}.")));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The board body: one column per stage, each deal with the stages it may move to.
pub fn screen(st: &BoardState, can_move: bool) -> UITree<Msg> {
    let slot = st.deals.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Deal board".to_string());
        c.text("Deals by stage, in pipeline order.".to_string());
        c.button("Load deals").on_click(msg(BoardMsg::Load));
        match &slot {
            Slot::Ready(deals) => {
                for stage in STAGES {
                    let in_stage: Vec<&Deal> =
                        deals.deals.iter().filter(|d| d.stage == *stage).collect();
                    c.heading(3, format!("{stage} ({})", in_stage.len()));
                    if in_stage.is_empty() {
                        c.text("No deals.".to_string());
                    }
                    for deal in in_stage {
                        c.text(format!(
                            "{}: {}, owner {}, probability {}.",
                            deal.name,
                            money_text(&deal.amount),
                            deal.owner,
                            plain(&deal.probability)
                        ));
                        if !can_move {
                            continue;
                        }
                        for other in STAGES.iter().filter(|s| *s != stage) {
                            let button = c
                                .button(format!("Move {} to {other}", deal.name))
                                .on_click(msg(BoardMsg::Move {
                                    id: plain(&deal.id),
                                    to: other.to_string(),
                                }));
                            if in_flight {
                                button.attr("disabled", "disabled");
                            }
                        }
                    }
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
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(text) => {
                c.with(ui::live_text(&text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

/// A money value from the server as display text, or its raw text if it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => plain(value),
    }
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: BoardMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Deals, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deal_list_decodes_each_deal() {
        let text = r#"{"deals":[{"id":"d1","name":"Pump order","stage":"Proposal","amount":{"amount":"5000","currency":"USD"},"probability":"0.4","owner":"ana"}]}"#;
        let deals = decode(text).expect("the server shape decodes");
        assert_eq!(deals.deals[0].stage, "Proposal");
        assert_eq!(money_text(&deals.deals[0].amount), "5,000.00 USD");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
