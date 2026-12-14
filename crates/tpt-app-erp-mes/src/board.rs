//! The WIP board (`/mes/wip`): the work-in-process units grouped by state, each with the advances its state allows.
//!
//! The board lists every unit with `GET /mes/wip` (`{"units": [...]}`, in id order): "Load units" replaces the board
//! with that list. `POST /mes/wip` makes a unit and `GET /mes/wip/{id}` reads one; a unit made or opened here is put on
//! the board at once. Each advance posts to the unit's own route, and the unit's record on the board is replaced by
//! the answer. The server refuses an illegal jump with 409, and that text is shown as sent.

use std::any::Any;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::json;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::unit::{advance_options, decode, plain, roles_of, unit_path, Post, Unit, UNIT_ROLES};

/// The list answer: every unit on the server.
#[derive(Deserialize)]
struct Listed {
    units: Vec<Unit>,
}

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
    /// Load every unit from the server (`GET /mes/wip`) and show them on the board.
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
                    board_of(state)
                        .post
                        .set(Post::Failed("Enter a unit id to open.".into()));
                } else {
                    read_unit(state, &id);
                }
            }
            BoardMsg::Typed(text) => board_of(state).typed.set(text.clone()),
            BoardMsg::Refresh => refresh(state),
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
    call_server(
        state,
        Method::Post,
        "/mes/wip".to_string(),
        None,
        move |result| match result.and_then(|text| decode(&text)) {
            Ok(unit) => {
                let id = plain(&unit.id);
                put(&board, &id, unit);
                post.set(Post::Done(format!("Made unit {id}.")));
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// Load every unit from the server and replace the board with them, in the order the server gives.
fn refresh(state: &AppState) {
    let st = board_of(state);
    st.post.set(Post::InFlight);
    let board = Rc::clone(&st);
    let post = st.post.clone();
    call_server(
        state,
        Method::Get,
        "/mes/wip".to_string(),
        None,
        move |result| match result.and_then(|text| decode_list(&text)) {
            Ok(units) => {
                let count = units.len();
                replace(&board, units);
                post.set(Post::Done(format!("Loaded {count} units.")));
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// Read one unit and put it on the board.
fn read_unit(state: &AppState, id: &str) {
    let st = board_of(state);
    st.post.set(Post::InFlight);
    let board = Rc::clone(&st);
    let post = st.post.clone();
    let asked = id.to_string();
    call_server(
        state,
        Method::Get,
        unit_path(id, ""),
        None,
        move |result| match result.and_then(|text| decode(&text)) {
            Ok(unit) => {
                put(&board, &asked, unit);
                post.set(Post::Done(format!("Opened unit {asked}.")));
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

fn decode_list(text: &str) -> Result<Vec<Unit>, ApiError> {
    serde_json::from_str::<Listed>(text)
        .map(|listed| listed.units)
        .map_err(|e| ApiError::Decode(e.to_string()))
}

/// Replace the board's units with the server's list, keeping the server's order.
fn replace(st: &BoardState, units: Vec<Unit>) {
    let mut ids = Vec::with_capacity(units.len());
    let mut by_id = BTreeMap::new();
    for unit in units {
        let id = plain(&unit.id);
        ids.push(id.clone());
        by_id.insert(id, unit);
    }
    st.ids.set(ids);
    st.units.set(by_id);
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
            "Units by state, as the server lists them. Load units to read every unit again."
                .to_string(),
        );
        let load = c.button("Load units").on_click(msg(BoardMsg::Refresh));
        if in_flight {
            load.attr("disabled", "disabled");
        }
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
        if ids.is_empty() {
            c.text(
                "No units on the board yet. Load units, make one, or open one by its id."
                    .to_string(),
            );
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
                    let advance = c
                        .button(format!("Advance unit {id} to {to}"))
                        .on_click(msg(BoardMsg::Advance { id: id.clone(), to }));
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
    fn the_server_list_decodes_every_unit_in_its_order() {
        let text = r#"{"units":[{"id":"u2","state":"Raw","rework_count":0,"terminal":false},{"id":"u1","state":"Welded","rework_count":1,"terminal":false,"defects":[]}]}"#;
        let units = decode_list(text).expect("the server shape decodes");
        assert_eq!(units.len(), 2);
        assert_eq!(plain(&units[0].id), "u2");
        assert_eq!(plain(&units[1].state), "Welded");
        assert!(matches!(decode_list("not json"), Err(ApiError::Decode(_))));
    }

    #[test]
    fn a_new_board_holds_no_units() {
        let board = BoardState::default();
        assert!(board.ids.get().is_empty());
        assert!(board.units.get().is_empty());
    }
}
