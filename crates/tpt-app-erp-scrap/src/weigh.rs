//! The weigh station (`/scrap/weigh`): the open tickets with their gross and tare, and a form to record a weight on one.
//! The server reads `GET /scrap/tickets` (`{"tickets": [...]}`) and records a weight with
//! `POST /scrap/tickets/{id}/weigh` with `{kind, kilograms, source, reason}`. The live scale feed is not wired in this
//! build (`GET /scrap/scale/readings` answers 503), so every weight is entered by hand and needs a reason, which the
//! screen asks for before it sends anything. The server's refusals (a net that is not positive, a ticket already
//! weighed) are shown as sent. After an accepted weight the ticket list reloads.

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

/// Who may weigh tickets. Mirrors the server's `SCALE_ROLES` for `scrap`.
pub const SCALE_ROLES: &[&str] = &["scale_operator", "buyer", "admin"];

/// One ticket on the station. Only the fields the station shows are read; the weights stay as the server sends them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Ticket {
    pub id: Value,
    pub status: Value,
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

/// The weighing form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeighDraft {
    pub ticket: String,
    pub kilograms: String,
    pub reason: String,
}

/// What the last weighing said.
#[derive(Clone, Debug, PartialEq)]
pub enum WeighPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum WeighMsg {
    /// Load the tickets (`GET /scrap/tickets`).
    Load,
    /// A form box changed. `field` is `ticket`, `kilograms` or `reason`.
    Typed { field: &'static str, text: String },
    /// Record a gross (`"gross"`) or tare (`"tare"`) on the form's ticket.
    Send { kind: &'static str },
}

/// The per-app state of the weigh station.
pub struct WeighState {
    pub tickets: Rc<Report<Tickets>>,
    pub draft: Signal<WeighDraft>,
    pub post: Signal<WeighPost>,
}

impl Default for WeighState {
    fn default() -> Self {
        Self {
            tickets: Rc::new(Report::default()),
            draft: Signal::new(WeighDraft::default()),
            post: Signal::new(WeighPost::Idle),
        }
    }
}

/// The weigh station module at `/scrap/weigh`.
pub struct WeighModule;

impl Module for WeighModule {
    fn id(&self) -> &'static str {
        "scrap-weigh"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Weigh station",
            "/scrap/weigh",
            Access::Roles(SCALE_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/scrap/weigh",
            Access::Roles(SCALE_ROLES),
            move |_: &Params| screen(&weigh_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<WeighMsg>() else {
            return Update::Ignored;
        };
        let st = weigh_of(state);
        match message {
            WeighMsg::Load => load(state),
            WeighMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "ticket" => draft.ticket = text.clone(),
                    "kilograms" => draft.kilograms = text.clone(),
                    _ => draft.reason = text.clone(),
                }
                st.draft.set(draft);
            }
            WeighMsg::Send { kind } => match weigh_request(kind, &st.draft.get()) {
                Ok((id, body)) => send(state, &id, body),
                Err(message) => st.post.set(WeighPost::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The weigh station state of this app.
pub fn weigh_of(state: &AppState) -> Rc<WeighState> {
    state.module_state::<WeighState>()
}

fn load(state: &AppState) {
    Report::load(&weigh_of(state).tickets, state, "/scrap/tickets", decode);
}

/// Record the weight, then reload the tickets. The reload happens only when the server accepts it.
fn send(state: &AppState, id: &str, body: String) {
    let st = weigh_of(state);
    st.post.set(WeighPost::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let path = format!("/scrap/tickets/{}/weigh", percent_encode(id));
    call_server(
        state,
        Method::Post,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(WeighPost::Done("Recorded the weight.".into()));
                load(&reload_state);
            }
            Err(error) => post.set(WeighPost::Failed(error.user_message())),
        },
    );
}

/// Check the weighing form and build the request: the ticket id, and the body `{kind, kilograms, source, reason}`. The
/// weight is a positive number and the reason is not blank, since every weight on this station is entered by hand.
pub fn weigh_request(kind: &str, draft: &WeighDraft) -> Result<(String, String), String> {
    let id = draft.ticket.trim();
    if id.is_empty() {
        return Err("Enter the ticket id.".into());
    }
    let kilograms = draft.kilograms.trim();
    match kilograms.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => {}
        _ => return Err("Enter the weight in kilograms as a positive number.".into()),
    }
    let reason = draft.reason.trim();
    if reason.is_empty() {
        return Err("A manual weight needs a reason, such as the scale being down.".into());
    }
    let body = json!({
        "kind": kind,
        "kilograms": kilograms,
        "source": "manual",
        "reason": reason,
    });
    Ok((id.to_string(), body.to_string()))
}

/// A ticket's weight as the station shows it: its kilograms, or "not yet" when the server has none.
pub fn weight_text(weight: &Value) -> String {
    match weight.get("kilograms") {
        Some(Value::String(text)) => format!("{text} kg"),
        Some(Value::Number(number)) => format!("{number} kg"),
        _ => "not yet".to_string(),
    }
}

/// The weigh station body: the open tickets, then the form.
pub fn screen(st: &WeighState) -> UITree<Msg> {
    let slot = st.tickets.slot.get();
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, WeighPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Weigh station".to_string());
        c.text(
            "The scale feed is not connected, so every weight is entered by hand with a reason."
                .to_string(),
        );
        c.button("Load tickets").on_click(msg(WeighMsg::Load));
        match &slot {
            Slot::Ready(list) if list.tickets.is_empty() => {
                c.text("No tickets yet.".to_string());
            }
            Slot::Ready(list) => {
                for ticket in &list.tickets {
                    c.text(format!(
                        "Ticket {}, {}: gross {}, tare {}, net {}.",
                        plain(&ticket.id),
                        plain(&ticket.status),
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
        c.heading(3, "Record a weight".to_string());
        let fields: [(&'static str, &str, &str); 3] = [
            ("ticket", "Ticket id", draft.ticket.as_str()),
            ("kilograms", "Weight (kg)", draft.kilograms.as_str()),
            (
                "reason",
                "Reason for a manual weight",
                draft.reason.as_str(),
            ),
        ];
        for (field, label, value) in fields {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(WeighMsg::Typed { field, text }));
        }
        for kind in ["gross", "tare"] {
            let button = c
                .button(format!("Record {kind}"))
                .on_click(msg(WeighMsg::Send { kind }));
            if in_flight {
                button.attr("disabled", "disabled");
            }
        }
        match post {
            WeighPost::Idle | WeighPost::InFlight => {}
            WeighPost::Done(text) => {
                c.with(ui::live_text(&text));
            }
            WeighPost::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: WeighMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Tickets, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(ticket: &str, kilograms: &str, reason: &str) -> WeighDraft {
        WeighDraft {
            ticket: ticket.into(),
            kilograms: kilograms.into(),
            reason: reason.into(),
        }
    }

    #[test]
    fn a_weight_is_sent_as_a_manual_entry_with_its_reason() {
        let (id, body) = weigh_request("gross", &draft("t1", "1250.5", "scale down")).unwrap();
        assert_eq!(id, "t1");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["kind"], "gross");
        assert_eq!(body["kilograms"], "1250.5");
        assert_eq!(body["source"], "manual");
        assert_eq!(body["reason"], "scale down");
    }

    #[test]
    fn a_weight_needs_a_ticket_a_positive_figure_and_a_reason() {
        assert!(weigh_request("tare", &draft("", "10", "x"))
            .unwrap_err()
            .contains("ticket"));
        assert!(weigh_request("tare", &draft("t1", "0", "x"))
            .unwrap_err()
            .contains("positive"));
        assert!(weigh_request("tare", &draft("t1", "abc", "x"))
            .unwrap_err()
            .contains("positive"));
        assert!(weigh_request("tare", &draft("t1", "10", "  "))
            .unwrap_err()
            .contains("reason"));
    }

    #[test]
    fn a_missing_weight_reads_as_not_yet() {
        assert_eq!(weight_text(&Value::Null), "not yet");
        assert_eq!(
            weight_text(&json!({"kilograms": "1250.5", "source": "manual"})),
            "1250.5 kg"
        );
    }

    #[test]
    fn the_ticket_list_decodes_and_a_bad_list_is_a_decode_error() {
        let text = r#"{"tickets":[{"id":"t1","status":"Weighed","gross":{"kilograms":"1250.5","source":"manual"},"tare":null,"net":null,"lines":[]}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(plain(&list.tickets[0].status), "Weighed");
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
