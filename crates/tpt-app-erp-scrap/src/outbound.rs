//! The outbound ticket screen (`/scrap/outbound`): open a ticket for a vehicle that is leaving the yard, and list the
//! outbound tickets with their weights.
//!
//! The server reads `GET /scrap/tickets` and opens a ticket with `POST /scrap/tickets` and `{"direction": "out",
//! "vehicle": ...}`. The vehicle is optional. The weights on an outbound ticket are recorded on the weigh station
//! (`/scrap/weigh`), which takes any ticket; this screen does not repeat that form. After an accepted create the list
//! reloads.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::weigh::{weight_text, SCALE_ROLES};

/// One ticket as the outbound screen reads it. The server's direction is `in` or `out`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Ticket {
    pub id: Value,
    pub status: Value,
    #[serde(default)]
    pub direction: Value,
    #[serde(default)]
    pub vehicle: Value,
    #[serde(default)]
    pub gross: Value,
    #[serde(default)]
    pub tare: Value,
    #[serde(default)]
    pub net: Value,
}

/// The ticket list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tickets {
    pub tickets: Vec<Ticket>,
}

/// What the last create said.
#[derive(Clone, Debug, PartialEq)]
pub enum OutboundPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum OutboundMsg {
    /// Load the tickets (`GET /scrap/tickets`).
    Load,
    /// The vehicle box changed.
    Typed(String),
    /// Open an outbound ticket for the typed vehicle.
    Open,
}

/// The per-app state of the outbound screen.
pub struct OutboundState {
    pub tickets: Rc<Report<Tickets>>,
    pub vehicle: Signal<String>,
    pub post: Signal<OutboundPost>,
}

impl Default for OutboundState {
    fn default() -> Self {
        Self {
            tickets: Rc::new(Report::default()),
            vehicle: Signal::new(String::new()),
            post: Signal::new(OutboundPost::Idle),
        }
    }
}

/// The outbound screen module at `/scrap/outbound`.
pub struct OutboundModule;

impl Module for OutboundModule {
    fn id(&self) -> &'static str {
        "scrap-outbound"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Outbound tickets",
            "/scrap/outbound",
            Access::Roles(SCALE_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/scrap/outbound",
            Access::Roles(SCALE_ROLES),
            move |_: &Params| screen(&outbound_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<OutboundMsg>() else {
            return Update::Ignored;
        };
        let st = outbound_of(state);
        match message {
            OutboundMsg::Load => load(state),
            OutboundMsg::Typed(text) => st.vehicle.set(text.clone()),
            OutboundMsg::Open => send(state, open_request(&st.vehicle.get())),
        }
        Update::Stay
    }
}

/// The outbound screen state of this app.
pub fn outbound_of(state: &AppState) -> Rc<OutboundState> {
    state.module_state::<OutboundState>()
}

fn load(state: &AppState) {
    Report::load(&outbound_of(state).tickets, state, "/scrap/tickets", decode);
}

/// Open the ticket, then reload the list. The reload happens only when the server accepts the ticket.
fn send(state: &AppState, body: String) {
    let st = outbound_of(state);
    st.post.set(OutboundPost::InFlight);
    let post = st.post.clone();
    let vehicle = st.vehicle.clone();
    let reload_state = state.clone();
    call_server(
        state,
        Method::Post,
        "/scrap/tickets".into(),
        Some(body),
        move |result| match result {
            Ok(text) => {
                let id = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|value| value.get("id").cloned())
                    .map(|id| plain(&id))
                    .unwrap_or_default();
                vehicle.set(String::new());
                post.set(OutboundPost::Done(format!(
                    "Opened outbound ticket {id}. Record its weights at the weigh station."
                )));
                load(&reload_state);
            }
            Err(error) => post.set(OutboundPost::Failed(error.user_message())),
        },
    );
}

/// The request to open an outbound ticket: `{direction: "out"}`, with the vehicle when one is typed.
pub fn open_request(vehicle: &str) -> String {
    let vehicle = vehicle.trim();
    let body = if vehicle.is_empty() {
        json!({ "direction": "out" })
    } else {
        json!({ "direction": "out", "vehicle": vehicle })
    };
    body.to_string()
}

/// The outbound tickets of a list, in the server's order.
pub fn outbound(tickets: &[Ticket]) -> Vec<&Ticket> {
    tickets
        .iter()
        .filter(|ticket| plain(&ticket.direction) == "out")
        .collect()
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The outbound screen body: the form to open a ticket, then the outbound tickets.
pub fn screen(st: &OutboundState) -> UITree<Msg> {
    let slot = st.tickets.slot.get();
    let vehicle = st.vehicle.get();
    let post = st.post.get();
    let in_flight = matches!(post, OutboundPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Outbound tickets".to_string());
        c.text(
            "Open a ticket for a vehicle leaving the yard. Weights are recorded on the weigh station."
                .to_string(),
        );
        c.input(vehicle)
            .aria("label", "Vehicle")
            .on_input(|text| msg(OutboundMsg::Typed(text)));
        let open = c
            .button("Open outbound ticket")
            .on_click(msg(OutboundMsg::Open));
        if in_flight {
            open.attr("disabled", "disabled");
        }
        match &post {
            OutboundPost::Done(text) => {
                c.with(ui::live_text(text));
            }
            OutboundPost::Failed(text) => {
                c.with(ui::alert(text));
            }
            OutboundPost::InFlight | OutboundPost::Idle => {}
        }
        c.button("Load tickets").on_click(msg(OutboundMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let mine = outbound(&list.tickets);
                if mine.is_empty() {
                    c.text("No outbound tickets yet.".to_string());
                }
                for ticket in mine {
                    c.text(format!(
                        "Ticket {}, {}, vehicle {}: gross {}, tare {}, net {}.",
                        plain(&ticket.id),
                        plain(&ticket.status),
                        plain(&ticket.vehicle),
                        weight_text(&ticket.gross),
                        weight_text(&ticket.tare),
                        plain(&ticket.net)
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
    })
}

fn msg(message: OutboundMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Tickets, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_opened_with_no_vehicle_sends_only_its_direction() {
        assert_eq!(open_request("   "), r#"{"direction":"out"}"#);
    }

    #[test]
    fn a_typed_vehicle_is_sent_trimmed() {
        let body: Value = serde_json::from_str(&open_request("  AB-123 ")).unwrap();
        assert_eq!(body["direction"], "out");
        assert_eq!(body["vehicle"], "AB-123");
    }

    #[test]
    fn only_the_outbound_tickets_are_listed() {
        let text = r#"{"tickets":[
            {"id":"t1","status":"open","direction":"in","vehicle":"X"},
            {"id":"t2","status":"weighed","direction":"out","vehicle":"AB-123","gross":{"kilograms":"4200"}}
        ]}"#;
        let list = decode(text).expect("the server shape decodes");
        let mine = outbound(&list.tickets);
        assert_eq!(mine.len(), 1);
        assert_eq!(plain(&mine[0].id), "t2");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("nope"), Err(ApiError::Decode(_))));
    }
}
