//! The transfer screen (`/brew/transfers/new`): move litres from one vessel to another, and the transfers already made.
//! The form posts `POST /brew/transfers` with `{from, to, litres}`. The server checks that the source holds the litres,
//! that the destination has room, and that the destination holds only the same batch; a refusal (409 for a transfer
//! over the litres, 422 for a bad body) is shown as the server sends it. The screen checks that the litres are a
//! positive number before it sends anything. After an accepted transfer the list reloads.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::CELLAR;

/// One transfer on the list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Transfer {
    pub from: Value,
    pub to: Value,
    pub litres: Value,
    pub batch: Value,
}

/// The transfer list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Transfers {
    pub transfers: Vec<Transfer>,
}

/// The transfer form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransferDraft {
    pub from: String,
    pub to: String,
    pub litres: String,
}

/// What the last transfer said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum TransferMsg {
    /// Load the transfers (`GET /brew/transfers`).
    Load,
    /// A form box changed. `field` is `from`, `to` or `litres`.
    Typed { field: &'static str, text: String },
    /// Send the transfer on the form.
    Send,
}

/// The per-app state of the transfer screen.
pub struct TransferState {
    pub transfers: Rc<Report<Transfers>>,
    pub draft: Signal<TransferDraft>,
    pub post: Signal<Post>,
}

impl Default for TransferState {
    fn default() -> Self {
        Self {
            transfers: Rc::new(Report::default()),
            draft: Signal::new(TransferDraft::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The transfer module at `/brew/transfers/new`.
pub struct TransferModule;

impl Module for TransferModule {
    fn id(&self) -> &'static str {
        "brew-transfers"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/brew/transfers/new",
            Access::Roles(CELLAR),
            move |_: &Params| screen(&transfer_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<TransferMsg>() else {
            return Update::Ignored;
        };
        let st = transfer_of(state);
        match message {
            TransferMsg::Load => load(state),
            TransferMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "from" => draft.from = text.clone(),
                    "to" => draft.to = text.clone(),
                    _ => draft.litres = text.clone(),
                }
                st.draft.set(draft);
            }
            TransferMsg::Send => match transfer_request(&st.draft.get()) {
                Ok(body) => send(state, body),
                Err(message) => st.post.set(Post::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The transfer state of this app.
pub fn transfer_of(state: &AppState) -> Rc<TransferState> {
    state.module_state::<TransferState>()
}

fn load(state: &AppState) {
    Report::load(
        &transfer_of(state).transfers,
        state,
        "/brew/transfers",
        decode,
    );
}

/// Post the transfer, then reload the list. The reload happens only when the server accepts it.
fn send(state: &AppState, body: String) {
    let st = transfer_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let draft = st.draft.get();
    let done = format!(
        "Moved {} litres from {} to {}.",
        draft.litres.trim(),
        draft.from.trim(),
        draft.to.trim()
    );
    call_server(
        state,
        Method::Post,
        "/brew/transfers".to_string(),
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(done));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// Check the transfer form and build the body. The vessel ids must be filled in and the litres a positive number. The
/// litres are sent as typed, so the server reads the exact figure.
pub fn transfer_request(draft: &TransferDraft) -> Result<String, String> {
    let from = draft.from.trim();
    let to = draft.to.trim();
    if from.is_empty() || to.is_empty() {
        return Err("Enter the vessel to move from and the vessel to move to.".into());
    }
    if from == to {
        return Err("Choose two different vessels.".into());
    }
    let litres = draft.litres.trim();
    match litres.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => {}
        _ => return Err("Enter the litres to move as a positive number.".into()),
    }
    Ok(json!({ "from": from, "to": to, "litres": litres }).to_string())
}

/// The transfer screen body: the form and the transfers already made.
pub fn screen(st: &TransferState) -> UITree<Msg> {
    let slot = st.transfers.slot.get();
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Transfer between vessels".to_string());
        c.text("Move litres from one vessel to another. The server refuses a move the source cannot cover or the destination cannot hold.".to_string());
        let fields: [(&'static str, &str, &str); 3] = [
            ("from", "From vessel id", draft.from.as_str()),
            ("to", "To vessel id", draft.to.as_str()),
            ("litres", "Litres", draft.litres.as_str()),
        ];
        for (field, label, value) in fields {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(TransferMsg::Typed { field, text }));
        }
        let send = c.button("Send transfer").on_click(msg(TransferMsg::Send));
        if in_flight {
            send.attr("disabled", "disabled");
        }
        c.button("Load transfers").on_click(msg(TransferMsg::Load));
        c.heading(3, "Transfers made".to_string());
        match &slot {
            Slot::Ready(list) if list.transfers.is_empty() => {
                c.text("No transfers yet.".to_string());
            }
            Slot::Ready(list) => {
                for transfer in &list.transfers {
                    c.text(format!(
                        "{} litres from {} to {}, batch {}.",
                        plain(&transfer.litres),
                        plain(&transfer.from),
                        plain(&transfer.to),
                        plain(&transfer.batch)
                    ));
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

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: TransferMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Transfers, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(from: &str, to: &str, litres: &str) -> TransferDraft {
        TransferDraft {
            from: from.into(),
            to: to.into(),
            litres: litres.into(),
        }
    }

    #[test]
    fn a_transfer_sends_the_vessels_and_the_litres_as_typed() {
        let body = transfer_request(&draft(" v1 ", "v2", " 450.5 ")).expect("sent");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body, json!({ "from": "v1", "to": "v2", "litres": "450.5" }));
    }

    #[test]
    fn a_missing_vessel_or_the_same_vessel_sends_nothing() {
        assert!(transfer_request(&draft("", "v2", "10")).is_err());
        assert!(transfer_request(&draft("v1", "v1", "10")).is_err());
    }

    #[test]
    fn litres_must_be_a_positive_number() {
        assert!(transfer_request(&draft("v1", "v2", "ten")).is_err());
        assert!(transfer_request(&draft("v1", "v2", "0")).is_err());
        assert!(transfer_request(&draft("v1", "v2", "-3")).is_err());
        assert!(transfer_request(&draft("v1", "v2", "")).is_err());
    }

    #[test]
    fn the_transfer_list_decodes_each_transfer() {
        let text =
            r#"{"transfers":[{"id":"t1","from":"v1","to":"v2","litres":"100","batch":"b1"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(plain(&list.transfers[0].litres), "100");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
