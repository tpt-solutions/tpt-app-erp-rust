//! The lead screen (`/crm/leads`): the leads, each with the moves its state allows, and the convert form for a qualified
//! lead. A move posts `POST /crm/leads/{id}/transition` with `{"to": state}`. A conversion posts
//! `POST /crm/leads/{id}/convert` with the deal's amount, probability and close date, and the server answers 201 with the
//! account, contact and deal it made. The screen checks each number before it is sent. The server refuses a conversion of
//! a lead that is not qualified (409) and the refusal text is shown as sent.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::dates::parse_ymd;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::kit::status::StateMachine;
use tpt_app_erp_core::money::check_amount;
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who works leads. Mirrors the server's `REP_ROLES` for `crm`.
pub const LEAD_ROLES: &[&str] = &["rep", "sales_manager", "admin"];

/// The lead lifecycle (crm.md section 4). Conversion is the only way to `Converted`, and it has its own form.
pub const LEAD_TRANSITIONS: &[(&str, &str)] = &[
    ("New", "Working"),
    ("Working", "Qualified"),
    ("Working", "Disqualified"),
];

/// One lead on the list. Only the fields the screen shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Lead {
    pub id: Value,
    pub name: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub source: String,
    pub status: String,
}

/// The lead list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Leads {
    pub leads: Vec<Lead>,
}

/// The convert form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConvertDraft {
    pub amount: String,
    pub probability: String,
    pub deal_name: String,
    pub close_date: String,
}

/// What the last move or conversion said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum LeadMsg {
    /// Load the leads (`GET /crm/leads`).
    Load,
    /// Move a lead to a state (`POST /crm/leads/{id}/transition`).
    Move { id: String, to: String },
    /// Choose the qualified lead to convert, and clear the form.
    Select(String),
    /// A convert box changed. `field` is `amount`, `probability`, `deal_name` or `close_date`.
    Typed { field: &'static str, text: String },
    /// Convert the selected lead (`POST /crm/leads/{id}/convert`).
    Convert(String),
}

/// The per-app state of the lead screen.
pub struct LeadState {
    pub leads: Rc<Report<Leads>>,
    pub selected: Signal<String>,
    pub draft: Signal<ConvertDraft>,
    pub post: Signal<Post>,
}

impl Default for LeadState {
    fn default() -> Self {
        Self {
            leads: Rc::new(Report::default()),
            selected: Signal::new(String::new()),
            draft: Signal::new(ConvertDraft::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The lead screen module at `/crm/leads`.
pub struct LeadModule;

impl Module for LeadModule {
    fn id(&self) -> &'static str {
        "crm-leads"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Leads",
            "/crm/leads",
            Access::Roles(LEAD_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/crm/leads",
            Access::Roles(LEAD_ROLES),
            move |_: &Params| screen(&lead_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<LeadMsg>() else {
            return Update::Ignored;
        };
        let st = lead_of(state);
        match message {
            LeadMsg::Load => load(state),
            LeadMsg::Move { id, to } => {
                let body = json!({ "to": to }).to_string();
                let path = format!("/crm/leads/{}/transition", percent_encode(id));
                send(state, path, body, format!("Moved the lead to {to}."), true);
            }
            LeadMsg::Select(id) => {
                st.selected.set(id.clone());
                st.draft.set(ConvertDraft::default());
            }
            LeadMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "amount" => draft.amount = text.clone(),
                    "probability" => draft.probability = text.clone(),
                    "deal_name" => draft.deal_name = text.clone(),
                    _ => draft.close_date = text.clone(),
                }
                st.draft.set(draft);
            }
            LeadMsg::Convert(id) => match convert_request(id, &st.draft.get()) {
                Ok((path, body)) => send(
                    state,
                    path,
                    body,
                    "Converted the lead to an account, a contact and a deal.".into(),
                    true,
                ),
                Err(message) => st.post.set(Post::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The lead screen state of this app.
pub fn lead_of(state: &AppState) -> Rc<LeadState> {
    state.module_state::<LeadState>()
}

fn load(state: &AppState) {
    Report::load(&lead_of(state).leads, state, "/crm/leads", decode);
}

/// Send one lead action. On success the message is shown, and the list reloads when `reload` is set so the screen
/// shows the new states.
fn send(state: &AppState, path: String, body: String, done: String, reload: bool) {
    let st = lead_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    call_server(
        state,
        Method::Post,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(done));
                if reload {
                    load(&reload_state);
                }
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// Check the convert form and build the request. A number that is not one, or a date that is not `YYYY-MM-DD`, is
/// refused here and nothing is sent. The amount is sent as the money object the server reads.
pub fn convert_request(lead: &str, draft: &ConvertDraft) -> Result<(String, String), String> {
    let amount = check_amount(&draft.amount)
        .map_err(|_| "Enter the deal amount as a money figure, for example 5000.00.".to_string())?;
    let probability = draft.probability.trim();
    match probability.parse::<f64>() {
        Ok(p) if (0.0..=1.0).contains(&p) => {}
        _ => return Err("Enter the probability as a number from 0 to 1.".into()),
    }
    let mut body = json!({
        "amount": { "amount": amount.to_string(), "currency": "USD" },
        "probability": probability,
    });
    let name = draft.deal_name.trim();
    if !name.is_empty() {
        body["deal_name"] = json!(name);
    }
    let date = draft.close_date.trim();
    if !date.is_empty() {
        if parse_ymd(date).is_none() {
            return Err("Enter the close date as YYYY-MM-DD.".into());
        }
        body["close_date"] = json!(date);
    }
    Ok((
        format!("/crm/leads/{}/convert", percent_encode(lead)),
        body.to_string(),
    ))
}

/// The moves a lead in this state may make, from the lifecycle table.
pub fn moves_from(status: &str) -> Vec<&'static str> {
    StateMachine::new(LEAD_TRANSITIONS).allowed_from(status)
}

/// The lead screen body.
pub fn screen(st: &LeadState) -> UITree<Msg> {
    let slot = st.leads.slot.get();
    let post = st.post.get();
    let selected = st.selected.get();
    let draft = st.draft.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Leads".to_string());
        c.text("Work each lead through its moves. A qualified lead converts to an account, a contact and a deal.".to_string());
        c.button("Load leads").on_click(msg(LeadMsg::Load));
        match &slot {
            Slot::Ready(list) if list.leads.is_empty() => {
                c.text("No leads yet.".to_string());
            }
            Slot::Ready(list) => {
                for lead in &list.leads {
                    let id = plain(&lead.id);
                    c.heading(3, lead.name.clone());
                    c.text(format!(
                        "{} at {}, from {}, {}.",
                        lead.name, lead.company, lead.source, lead.status
                    ));
                    for to in moves_from(&lead.status) {
                        let button = c
                            .button(format!("Move {} to {to}", lead.name))
                            .on_click(msg(LeadMsg::Move {
                                id: id.clone(),
                                to: to.to_string(),
                            }));
                        if in_flight {
                            button.attr("disabled", "disabled");
                        }
                    }
                    if lead.status == "Qualified" {
                        c.button(format!("Convert {}", lead.name))
                            .on_click(msg(LeadMsg::Select(id.clone())));
                    }
                    if selected == id && lead.status == "Qualified" {
                        convert_form(c, &id, &draft, in_flight);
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

fn convert_form(c: &mut ContainerBuilder<Msg>, id: &str, draft: &ConvertDraft, in_flight: bool) {
    c.heading(4, "Convert to a deal".to_string());
    let fields: [(&'static str, &str, &str); 4] = [
        ("amount", "Deal amount", draft.amount.as_str()),
        (
            "probability",
            "Probability (0 to 1)",
            draft.probability.as_str(),
        ),
        ("deal_name", "Deal name", draft.deal_name.as_str()),
        (
            "close_date",
            "Close date (YYYY-MM-DD)",
            draft.close_date.as_str(),
        ),
    ];
    for (field, label, value) in fields {
        c.input(value.to_string())
            .aria("label", label)
            .on_input(move |text| msg(LeadMsg::Typed { field, text }));
    }
    let convert = c
        .button("Convert lead")
        .on_click(msg(LeadMsg::Convert(id.to_string())));
    if in_flight {
        convert.attr("disabled", "disabled");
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

fn msg(message: LeadMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Leads, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(amount: &str, probability: &str, close: &str) -> ConvertDraft {
        ConvertDraft {
            amount: amount.into(),
            probability: probability.into(),
            deal_name: "Pump order".into(),
            close_date: close.into(),
        }
    }

    #[test]
    fn the_lead_list_decodes_each_lead() {
        let text = r#"{"leads":[{"id":"l1","name":"Ana","company":"Acme","source":"web","status":"Qualified","owner":"ben"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.leads[0].status, "Qualified");
        assert_eq!(moves_from(&list.leads[0].status), Vec::<&str>::new());
    }

    #[test]
    fn a_new_lead_moves_to_working_and_a_working_one_to_qualified_or_disqualified() {
        assert_eq!(moves_from("New"), vec!["Working"]);
        assert_eq!(moves_from("Working"), vec!["Qualified", "Disqualified"]);
        assert!(moves_from("Converted").is_empty());
    }

    #[test]
    fn a_conversion_sends_the_amount_as_money_and_the_optional_fields_when_given() {
        let (path, body) =
            convert_request("l1", &draft("5000", "0.4", "2027-01-31")).expect("sent");
        assert_eq!(path, "/crm/leads/l1/convert");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            body["amount"],
            json!({ "amount": "5000", "currency": "USD" })
        );
        assert_eq!(body["probability"], json!("0.4"));
        assert_eq!(body["deal_name"], json!("Pump order"));
        assert_eq!(body["close_date"], json!("2027-01-31"));
    }

    #[test]
    fn a_bad_amount_probability_or_date_sends_nothing() {
        assert!(convert_request("l1", &draft("lots", "0.4", "")).is_err());
        assert!(convert_request("l1", &draft("5000", "1.5", "")).is_err());
        assert!(convert_request("l1", &draft("5000", "0.4", "2027-02-30")).is_err());
    }

    #[test]
    fn an_empty_optional_field_is_left_out_of_the_body() {
        let plain_draft = ConvertDraft {
            amount: "10".into(),
            probability: "0".into(),
            ..ConvertDraft::default()
        };
        let (_, body) = convert_request("l2", &plain_draft).expect("sent");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert!(body.get("deal_name").is_none());
        assert!(body.get("close_date").is_none());
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
