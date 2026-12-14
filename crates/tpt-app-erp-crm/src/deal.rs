//! The deal detail (`/crm/deals/:id`): one deal's stage, amount, probability, close date and owner, and the calls,
//! notes and tasks logged against it. Read only. The server reads `GET /crm/deals/{id}` (404 for an unknown deal, or one
//! the signed-in person may not see) and `GET /crm/activities`, which the screen filters to this deal. Both answers are
//! shown only under the deal in the route.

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
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::board::BOARD_ROLES;

/// The deal as the server sends it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Deal {
    pub id: Value,
    pub name: String,
    pub stage: Value,
    pub amount: Value,
    #[serde(default)]
    pub probability: Value,
    #[serde(default)]
    pub close_date: Value,
    pub owner: String,
}

/// One call, note or task.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Activity {
    pub id: Value,
    pub kind: Value,
    pub subject: String,
    #[serde(default)]
    pub deal: Value,
    #[serde(default)]
    pub due: Value,
    pub done: bool,
    pub owner: String,
}

/// The activity list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Activities {
    pub activities: Vec<Activity>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum DealMsg {
    /// Load this deal and its activities.
    Load(String),
}

/// The per-app state of the deal detail: the deal id asked for, the deal and the activities.
pub struct DealState {
    pub asked: Signal<String>,
    pub deal: Rc<Report<Deal>>,
    pub activities: Rc<Report<Activities>>,
}

impl Default for DealState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            deal: Rc::new(Report::default()),
            activities: Rc::new(Report::default()),
        }
    }
}

/// The deal detail module at `/crm/deals/:id`. Reached from the deal board, so it has no nav link of its own.
pub struct DealModule;

impl Module for DealModule {
    fn id(&self) -> &'static str {
        "crm-deal"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/crm/deals/:id",
            Access::Roles(BOARD_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&deal_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<DealMsg>() else {
            return Update::Ignored;
        };
        match message {
            DealMsg::Load(id) => load(state, id),
        }
        Update::Stay
    }
}

/// The deal detail state of this app.
pub fn deal_of(state: &AppState) -> Rc<DealState> {
    state.module_state::<DealState>()
}

fn load(state: &AppState, id: &str) {
    let st = deal_of(state);
    st.asked.set(id.to_string());
    let path = format!("/crm/deals/{}", percent_encode(id));
    Report::load(&st.deal, state, &path, decode_deal);
    Report::load(&st.activities, state, "/crm/activities", decode_activities);
}

/// The deal detail screen for the deal in the route.
pub fn screen(st: &DealState, id: &str) -> UITree<Msg> {
    let deal = st.deal.slot.get();
    let activities = st.activities.slot.get();
    let asked = st.asked.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Deal".to_string());
        c.button("Load deal")
            .on_click(msg(DealMsg::Load(id.clone())));
        match &deal {
            Slot::Ready(deal) if asked == id && plain(&deal.id) == id => {
                c.heading(3, deal.name.clone());
                c.text(format!(
                    "Stage {}, amount {}, probability {}, owner {}.",
                    plain(&deal.stage),
                    money_text(&deal.amount),
                    plain(&deal.probability),
                    deal.owner
                ));
                c.text(match plain(&deal.close_date).as_str() {
                    "" => "No close date set.".to_string(),
                    date => format!("Close date {date}."),
                });
                match &activities {
                    Slot::Ready(list) => {
                        let mine: Vec<&Activity> = list
                            .activities
                            .iter()
                            .filter(|a| plain(&a.deal) == id)
                            .collect();
                        c.heading(3, "Activity".to_string());
                        if mine.is_empty() {
                            c.text(
                                "No calls, notes or tasks logged against this deal.".to_string(),
                            );
                        }
                        for activity in mine {
                            c.text(format!(
                                "{} {}: {} ({}), owner {}.",
                                plain(&activity.kind),
                                plain(&activity.due),
                                activity.subject,
                                if activity.done { "done" } else { "open" },
                                activity.owner
                            ));
                        }
                    }
                    Slot::Loading(_) => {
                        c.text("Loading activity…".to_string());
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    Slot::Idle => {}
                }
            }
            Slot::Ready(_) => {}
            Slot::Loading(_) => {
                c.text("Loading the deal…".to_string());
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

fn msg(message: DealMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_deal(text: &str) -> Result<Deal, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_activities(text: &str) -> Result<Activities, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deal_decodes_its_money_and_stage() {
        let text = r#"{"id":"d1","account":"a1","name":"Pump order","stage":"Proposal","amount":{"amount":"5000","currency":"USD"},"probability":"0.4","close_date":"2026-12-31","owner":"ana"}"#;
        let deal = decode_deal(text).expect("the server shape decodes");
        assert_eq!(plain(&deal.stage), "Proposal");
        assert_eq!(money_text(&deal.amount), "5,000.00 USD");
    }

    #[test]
    fn a_malformed_deal_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_deal("not json"), Err(ApiError::Decode(_))));
        assert!(matches!(
            decode_activities("not json"),
            Err(ApiError::Decode(_))
        ));
    }
}
