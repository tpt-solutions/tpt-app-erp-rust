//! The WIP board (`/mes/wip`): the work-in-process units grouped by state, each with the advances its state allows.
//!
//! The server has no list of units: `POST /mes/wip` makes one and `GET /mes/wip/{id}` reads one. So the board shows
//! the units this session has created or opened by id, and reads each again on refresh. A unit made on another
//! screen or by another user appears once it is opened by its id. Each advance posts to the unit's own route, and the
//! unit's record on the board is replaced by the answer. The server refuses an illegal jump with 409, and that text
//! is shown as sent.

use std::any::Any;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde_json::json;
use tpt_app_erp_core::api::Method;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::unit::{advance_options, decode, plain, roles_of, unit_path, Post, Unit, UNIT_ROLES};

/// The states in the order the board shows them, as the server names them (mes.md section 4).
pub const BOARD_STATES: &[&str] = &[
    "Raw",
    "Machined",
    "Welded",
    "Assembled",
    "Inspected",
    "Reworking",
    "Quarantined",
    "Finished",
    "Scrapped",
];

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BoardMsg {
    /// Make a new unit (`POST /mes/wip`) and put it on the board.
    Create,
    /// Read the unit whose id is typed in the box and put it on the board.
    Open,
    /// The id box changed.
    Typed(String),
    /// Read every unit on the board again.
    Refresh,
    /// Advance the unit to this state (`POST /mes/wip/{id}/advance`).
    Advance { id: String, to: String },
}

/// The per-app state of the board.
pub struct BoardState {
    /// The ids this session has created or opened, in the order they were added.
    pub ids: Signal<Vec<String>>,
    /// The last record of each id on the board.
    pub units: Signal<BTreeMap<String, Unit>>,
    pub typed: Signal<String>,
    pub post: Signal<Post>,
}

impl Default for BoardState {
    fn default() -> Self {
        Self {
            ids: Signal::new(Vec::new()),
            units: Signal::new(BTreeMap::new()),
            typed: Signal::new(String::new()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The WIP board module at `/mes/wip`.
pub struct BoardModule;

impl Module for BoardModule {
    fn id(&self) -> &'static str {
        "mes-wip-board"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/mes/wip",
            Access::Roles(UNIT_ROLES),
            move |_: &Params| {
                let roles = roles_of(&screen_state);
                screen(&board_of(&screen_state), roles.operate)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BoardMsg>() else {
            return Update::Ignored;
        };
        match message {
            BoardMsg::Create => create(state),
            BoardMsg::Open => {
                let id = board_of(state).typed.get().trim().to_string();
                if id.is_empty() {
                    board_of(state).post.set(Post::Failed("Enter a unit id to open.".into()));
                } else {
                    read_unit(state, &id, true);
                }
            }
            BoardMsg::Typed(text) => board_of(state).typed.set(text.clone()),
            BoardMsg::Refresh => {
                for id in board_of(state).ids.get() {
                    read_unit(state, &id, false);
                }
            }
            BoardMsg::Advance { id, to } => advance(state, id, to),
        }
        Update::Stay
    }
}

/// The board state of this app.
pub fn board_of(state: &AppState) -> Rc<BoardState> {
    state.module_state::<BoardState>()
}

/// Make a unit and add it to the board.
fn create(state: &AppState) {
    let st = board_of(state);
    st.post.set(Post::InFlight);
    let board = Rc::clone(&st);
    let post = st.post.clone();
    call_server(state, Method::Post, "/mes/wip".to_string(), None, move |result| {
        match result.and_then(|text| decode(&text)) {
            Ok(unit) => {
                let id = plain(&unit.id);
                put(&board, &id, unit);
                post.set(Post::Done(format!("Made unit {id}.")));
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        }
    });
}

/// Read one unit. `open` marks a unit the user asked for, which is added to the board. A refresh only updates units
/// already on it.
fn read_unit(state: &AppState, id: &str, open: bool) {
    let st = board_of(state);
    if open {
        st.post.set(Post::InFlight);
    }
    let board = Rc::clone(&st);
    let post = st.post.clone();
    let asked = id.to_string();
    call_server(state, Method::Get, unit_path(id, ""), None, move |result| {
        match result.and_then(|text| decode(&text)) {
            Ok(unit) => {
                put(&board, &asked, unit);
                if open {
                    post.set(Post::Done(format!("Opened unit {asked}.")));
                }
            }
            Err(error) => {
                if open {
                    post.set(Post::Failed(error.user_message()));
                }
            }
        }
    });
}

/// Post one advance, and replace the unit on the board with the answer.
fn advance(state: &AppState, id: &str, to: &str) {
    let st = board_of(state);
    st.post.set(Post::InFlight);
    let board = Rc::clone(&st);
    let post = st.post.clone();
    let asked = id.to_string();
    let body = json!({ "to": to }).to_string();
    let target = to.to_string();
    call_server(
        state,
        Method::Post,
        unit_path(id, "/advance"),
        Some(body),
        move |result| match result.and_then(|text| decode(&text)) {
            Ok(unit) => {
                put(&board, &asked, unit);
                post.set(Post::Done(format!("Advanced unit {asked} to {target}.")));
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// Keep a unit on the board under the id it was asked for, adding the id if it is new.
fn put(st: &BoardState, id: &str, unit: Unit) {
    let mut ids = st.ids.get();
    if !ids.iter().any(|known| known == id) {
        ids.push(id.to_string());
        st.ids.set(ids);
    }
    let mut units = st.units.get();
    units.insert(id.to_string(), unit);
    st.units.set(units);
}

/// The board body: one group per state, each unit with its open, and its advances when the user may make them.
pub fn screen(st: &BoardState, can_operate: bool) -> UITree<Msg> {
    let ids = st.ids.get();
    let units = st.units.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "WIP board".to_string());
        c.text(
            "Units by state. The server has no list of units, so a unit appears here once it is made or opened by its id."
                .to_string(),
        );
        if can_operate {
            let create = c.button("Make a unit").on_click(msg(BoardMsg::Create));
            if in_flight {
                create.attr("disabled", "disabled");
            }
        }
        let typed = st.typed.get();
        c.input(typed)
            .aria("label", "Unit id to open")
            .on_input(|text| msg(BoardMsg::Typed(text)));
        c.button("Open unit by id").on_click(msg(BoardMsg::Open));
        if !ids.is_empty() {
            c.button("Refresh units").on_click(msg(BoardMsg::Refresh));
        }
        if ids.is_empty() {
            c.text("No units on the board yet.".to_string());
        }
        for state in BOARD_STATES {
            let in_state: Vec<(&String, &Unit)> = ids
                .iter()
                .filter_map(|id| units.get(id).map(|unit| (id, unit)))
                .filter(|(_, unit)| plain(&unit.state) == *state)
                .collect();
            c.heading(3, format!("{state} ({})", in_state.len()));
            for (id, unit) in in_state {
                c.text(format!(
                    "Unit {id}, rework cycles {}{}.",
                    unit.rework_count,
                    if unit.terminal { ", terminal" } else { "" }
                ));
                c.button(format!("Open unit {id}"))
                    .on_click(Msg::Navigate(format!("/mes/wip/{id}")));
                if !can_operate {
                    continue;
                }
                for to in advance_options(unit) {
                    let advance = c.button(format!("Advance unit {id} to {to}")).on_click(msg(BoardMsg::Advance {
                        id: id.clone(),
                        to,
                    }));
                    if in_flight {
                        advance.attr("disabled", "disabled");
                    }
                }
            }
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

fn msg(message: BoardMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_board_state_is_a_state_the_engine_knows() {
        for (from, to) in crate::unit::WIP_TRANSITIONS {
            assert!(BOARD_STATES.contains(from), "{from} is not on the board");
            assert!(BOARD_STATES.contains(to), "{to} is not on the board");
        }
        assert_eq!(BOARD_STATES.len(), 9);
    }

    #[test]
    fn a_new_board_holds_no_units() {
        let board = BoardState::default();
        assert!(board.ids.get().is_empty());
        assert!(board.units.get().is_empty());
    }
}
