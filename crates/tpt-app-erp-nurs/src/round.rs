//! The grower round (`/nurs/round`): a handheld layout that walks the batches one at a time, to record a loss or move a
//! batch to another bench or bay.
//!
//! The server reads `GET /nurs/batches` and `GET /nurs/locations`. A loss posts to `POST /nurs/batches/{id}/loss` as
//! `{count, reason}`, and a move posts to `POST /nurs/batches/{id}/move` as `{to_location}`. The screen checks the count
//! is a positive whole number and the reason is not blank before it sends a loss, and that a location is chosen before it
//! sends a move. The server's refusals (a loss above the live count, a full location) are shown as sent. After an accepted
//! change the batch list reloads, so the counts on screen stay current. Moving to the next batch sends nothing.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who walks the round. Mirrors the server's `GROWER` roles for `nurs`.
pub const ROUND_ROLES: &[&str] = &["grower", "manager", "admin"];

/// One batch on the round.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batch {
    pub id: Value,
    pub variety: Value,
    #[serde(default)]
    pub count: Value,
    #[serde(default)]
    pub stage: Value,
    #[serde(default)]
    pub location: Value,
}

/// The batch list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batches {
    pub batches: Vec<Batch>,
}

/// One location a batch can move to.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Location {
    pub id: Value,
    pub name: String,
}

/// The location list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Locations {
    pub locations: Vec<Location>,
}

/// The round's boxes as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub loss_count: String,
    pub loss_reason: String,
    pub move_to: String,
}

/// What the last change said.
#[derive(Clone, Debug, PartialEq)]
pub enum RoundPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum RoundMsg {
    /// Load the batches and the locations.
    Load,
    /// Show the next batch.
    Next,
    /// Show the previous batch.
    Previous,
    /// A box changed. `field` is `loss_count`, `loss_reason` or `move_to`.
    Typed { field: &'static str, text: String },
    /// Record a loss on the batch on screen.
    Loss,
    /// Move the batch on screen to the chosen location.
    Move,
}

/// The per-app state of the grower round.
pub struct RoundState {
    pub batches: Rc<Report<Batches>>,
    pub locations: Rc<Report<Locations>>,
    pub index: Signal<usize>,
    pub draft: Signal<Draft>,
    pub post: Signal<RoundPost>,
}

impl Default for RoundState {
    fn default() -> Self {
        Self {
            batches: Rc::new(Report::default()),
            locations: Rc::new(Report::default()),
            index: Signal::new(0),
            draft: Signal::new(Draft::default()),
            post: Signal::new(RoundPost::Idle),
        }
    }
}

/// The grower round module at `/nurs/round`.
pub struct RoundModule;

impl Module for RoundModule {
    fn id(&self) -> &'static str {
        "nurs-round"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Grower round",
            "/nurs/round",
            Access::Roles(ROUND_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/nurs/round",
            Access::Roles(ROUND_ROLES),
            move |_: &Params| screen(&round_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<RoundMsg>() else {
            return Update::Ignored;
        };
        let st = round_of(state);
        match message {
            RoundMsg::Load => {
                Report::load(&st.batches, state, "/nurs/batches", decode_batches);
                Report::load(&st.locations, state, "/nurs/locations", decode_locations);
            }
            RoundMsg::Next => {
                let count = batch_count(&st);
                let next = st.index.get() + 1;
                if next < count {
                    st.index.set(next);
                }
            }
            RoundMsg::Previous => st.index.set(st.index.get().saturating_sub(1)),
            RoundMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "loss_count" => draft.loss_count = text.clone(),
                    "loss_reason" => draft.loss_reason = text.clone(),
                    _ => draft.move_to = text.clone(),
                }
                st.draft.set(draft);
            }
            RoundMsg::Loss => match loss_request(&st.draft.get()) {
                Ok(body) => send(state, "loss", body),
                Err(text) => st.post.set(RoundPost::Failed(text)),
            },
            RoundMsg::Move => match move_request(&st.draft.get()) {
                Ok(body) => send(state, "move", body),
                Err(text) => st.post.set(RoundPost::Failed(text)),
            },
        }
        Update::Stay
    }
}

/// The grower round state of this app.
pub fn round_of(state: &AppState) -> Rc<RoundState> {
    state.module_state::<RoundState>()
}

fn batch_count(st: &RoundState) -> usize {
    match st.batches.slot.get() {
        Slot::Ready(list) => list.batches.len(),
        _ => 0,
    }
}

/// Check the loss box: a positive whole number of plants and a reason. Returns the body to send.
pub fn loss_request(draft: &Draft) -> Result<String, String> {
    let count = draft.loss_count.trim();
    match count.parse::<u32>() {
        Ok(n) if n > 0 => {}
        _ => return Err("Enter the plants lost as a whole number above zero.".into()),
    }
    let reason = draft.loss_reason.trim();
    if reason.is_empty() {
        return Err("A loss needs a reason, such as frost or disease.".into());
    }
    Ok(json!({ "count": count.parse::<u32>().unwrap_or(0), "reason": reason }).to_string())
}

/// Check the move box: a location is chosen. Returns the body to send.
pub fn move_request(draft: &Draft) -> Result<String, String> {
    let to = draft.move_to.trim();
    if to.is_empty() {
        return Err("Choose the bench or bay to move the batch to.".into());
    }
    Ok(json!({ "to_location": to }).to_string())
}

/// Send one change to the batch on screen, then reload the batches. The reload happens only when the server accepts it.
fn send(state: &AppState, action: &str, body: String) {
    let st = round_of(state);
    let batch = st.batches.slot.get();
    let at = match batch {
        Slot::Ready(list) if !list.batches.is_empty() => {
            let index = st.index.get().min(list.batches.len() - 1);
            plain(&list.batches[index].id)
        }
        _ => return,
    };
    st.post.set(RoundPost::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let path = format!("/nurs/batches/{}/{action}", percent_encode(&at));
    let done = if action == "loss" {
        "Recorded the loss."
    } else {
        "Moved the batch."
    };
    call_server(
        state,
        Method::Post,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(RoundPost::Done(done.into()));
                Report::load(
                    &round_of(&reload_state).batches,
                    &reload_state,
                    "/nurs/batches",
                    decode_batches,
                );
            }
            Err(error) => post.set(RoundPost::Failed(error.user_message())),
        },
    );
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The grower round body: one batch with its figures, the loss and move forms, and the last answer.
pub fn screen(st: &RoundState) -> UITree<Msg> {
    let batches = st.batches.slot.get();
    let locations = st.locations.slot.get();
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, RoundPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Grower round".to_string());
        c.text("Walk the batches one at a time to record a loss or move a batch.".to_string());
        c.button("Load round").on_click(msg(RoundMsg::Load));
        match &batches {
            Slot::Ready(list) if list.batches.is_empty() => {
                c.text("No batches yet.".to_string());
            }
            Slot::Ready(list) => {
                let count = list.batches.len();
                let at = st.index.get().min(count - 1);
                let batch = &list.batches[at];
                c.text(format!(
                    "Batch {} of {count}: {} ({}).",
                    at + 1,
                    plain(&batch.id),
                    plain(&batch.variety)
                ));
                c.text(format!(
                    "{} plants, {}, on {}.",
                    plain(&batch.count),
                    plain(&batch.stage),
                    plain(&batch.location)
                ));
                let previous = c.button("Previous batch").on_click(msg(RoundMsg::Previous));
                if at == 0 {
                    previous.attr("disabled", "disabled");
                }
                let next = c.button("Next batch").on_click(msg(RoundMsg::Next));
                if at + 1 >= count {
                    next.attr("disabled", "disabled");
                }
                c.heading(3, "Record a loss".to_string());
                c.input(draft.loss_count.clone())
                    .aria("label", "Plants lost")
                    .on_input(|text| {
                        msg(RoundMsg::Typed {
                            field: "loss_count",
                            text,
                        })
                    });
                c.input(draft.loss_reason.clone())
                    .aria("label", "Reason for the loss")
                    .on_input(|text| {
                        msg(RoundMsg::Typed {
                            field: "loss_reason",
                            text,
                        })
                    });
                let loss = c.button("Record loss").on_click(msg(RoundMsg::Loss));
                if in_flight {
                    loss.attr("disabled", "disabled");
                }
                c.heading(3, "Move the batch".to_string());
                match &locations {
                    Slot::Ready(places) => {
                        let options =
                            std::iter::once(("".to_string(), "Choose a location".to_string()))
                                .chain(
                                    places
                                        .locations
                                        .iter()
                                        .map(|l| (plain(&l.id), l.name.clone())),
                                );
                        c.select(options, draft.move_to.clone())
                            .aria("label", "Move to")
                            .on_input(|text| {
                                msg(RoundMsg::Typed {
                                    field: "move_to",
                                    text,
                                })
                            });
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    _ => {
                        c.text("Loading the locations…".to_string());
                    }
                }
                let moved = c.button("Move batch").on_click(msg(RoundMsg::Move));
                if in_flight {
                    moved.attr("disabled", "disabled");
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
        match &post {
            RoundPost::Done(text) => {
                c.with(ui::live_text(text));
            }
            RoundPost::Failed(text) => {
                c.with(ui::alert(text));
            }
            RoundPost::Idle | RoundPost::InFlight => {}
        }
    })
}

fn msg(message: RoundMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_batches(text: &str) -> Result<Batches, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_locations(text: &str) -> Result<Locations, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(count: &str, reason: &str, to: &str) -> Draft {
        Draft {
            loss_count: count.into(),
            loss_reason: reason.into(),
            move_to: to.into(),
        }
    }

    #[test]
    fn a_loss_needs_a_positive_count_and_a_reason() {
        assert!(loss_request(&draft("0", "frost", "")).is_err());
        assert!(loss_request(&draft("two", "frost", "")).is_err());
        assert!(loss_request(&draft("4", "  ", "")).is_err());
        let body: Value =
            serde_json::from_str(&loss_request(&draft(" 4 ", " frost ", "")).unwrap()).unwrap();
        assert_eq!(body["count"], 4);
        assert_eq!(body["reason"], "frost");
    }

    #[test]
    fn a_move_needs_a_location() {
        assert!(move_request(&draft("", "", "  ")).is_err());
        let body: Value =
            serde_json::from_str(&move_request(&draft("", "", "L2")).unwrap()).unwrap();
        assert_eq!(body["to_location"], "L2");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_batches("nope"), Err(ApiError::Decode(_))));
        assert!(matches!(decode_locations("nope"), Err(ApiError::Decode(_))));
    }
}
