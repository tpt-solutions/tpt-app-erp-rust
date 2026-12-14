//! The bill match panel (`/ap/bills/:id`): one bill, and whether the server could match it to its purchase order and
//! receipt. The server reads `GET /ap/bills/{id}` and `GET /ap/bills/{id}/match`. The match answer says `matched`, the
//! reason when it is not, and the variances it found. The bill's editor, with its lines and its submit, approve and
//! reject actions, is at `/ap/bills/:id/edit`; the screen links to it through the mounted route only.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::links::{link_to, mounted_routes};
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// One bill, as the screen shows it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bill {
    pub id: Value,
    pub vendor: Value,
    pub vendor_ref: String,
    pub status: Value,
    #[serde(default)]
    pub total: Value,
}

/// The match answer. The server may report no purchase order or receipt to match against.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Match {
    pub bill: Value,
    #[serde(default)]
    pub po: Value,
    #[serde(default)]
    pub receipt: Value,
    #[serde(default)]
    pub variances: Vec<Value>,
    pub matched: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BillMsg {
    /// Load the bill and its match for the bill with this id.
    Load(String),
}

/// The per-app state: the bill last asked for, its record and its match.
pub struct BillState {
    pub asked: Signal<String>,
    pub bill: Rc<Report<Bill>>,
    pub matched: Rc<Report<Match>>,
}

impl Default for BillState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            bill: Rc::new(Report::default()),
            matched: Rc::new(Report::default()),
        }
    }
}

/// The match panel module at `/ap/bills/:id`. Reached from the bill list, so it has no nav link of its own.
pub struct BillModule;

impl Module for BillModule {
    fn id(&self) -> &'static str {
        "ap-bill"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/ap/bills/:id",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                let mounted = mounted_routes(&screen_state);
                screen(&bill_of(&screen_state), &id, &mounted)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BillMsg>() else {
            return Update::Ignored;
        };
        match message {
            BillMsg::Load(id) => {
                let st = bill_of(state);
                st.asked.set(id.clone());
                let base = format!("/ap/bills/{}", percent_encode(id));
                Report::load(&st.bill, state, &base, decode_bill);
                Report::load(&st.matched, state, &format!("{base}/match"), decode_match);
            }
        }
        Update::Stay
    }
}

/// The match panel state of this app.
pub fn bill_of(state: &AppState) -> Rc<BillState> {
    state.module_state::<BillState>()
}

/// The panel's line about the match: that it matched, or the reason it did not.
pub fn match_line(answer: &Match) -> String {
    if answer.matched {
        return "Matched to the purchase order and the receipt.".to_string();
    }
    match answer.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        Some(reason) => format!("Not matched: {reason}."),
        None => "Not matched.".to_string(),
    }
}

/// The bill's total as money, or its raw text when it is not money.
pub fn total_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => plain(value),
    }
}

/// The match panel screen for the bill in the route. Nothing is shown under a route for a different bill.
pub fn screen(st: &BillState, id: &str, mounted: &[&str]) -> UITree<Msg> {
    let bill = st.bill.slot.get();
    let matched = st.matched.slot.get();
    let asked = st.asked.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Bill and match".to_string());
        c.button("Load bill")
            .on_click(msg(BillMsg::Load(id.clone())));
        match &bill {
            Slot::Ready(record) if asked == id && plain(&record.id) == id => {
                c.heading(3, format!("Bill {}", record.vendor_ref));
                c.text(format!(
                    "Vendor {}, total {}, status {}.",
                    plain(&record.vendor),
                    total_text(&record.total),
                    plain(&record.status)
                ));
                if let Some(href) = link_to(mounted, "/ap/bills/:id/edit", &[("id", id.as_str())]) {
                    c.button("Open the bill editor")
                        .on_click(Msg::Navigate(href));
                }
                c.heading(3, "Match".to_string());
                match &matched {
                    Slot::Ready(answer) => {
                        c.text(match_line(answer));
                        if answer.variances.is_empty() {
                            c.text("No variances found.".to_string());
                        }
                        for variance in &answer.variances {
                            c.text(format!("Variance: {}.", plain(variance)));
                        }
                    }
                    Slot::Loading(_) => {
                        c.text("Loading match…".to_string());
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    Slot::Idle => {}
                }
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

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: BillMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_bill(text: &str) -> Result<Bill, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_match(text: &str) -> Result<Match, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_says_when_a_bill_has_nothing_to_match_against() {
        let text = r#"{"bill":"b1","po":null,"receipt":null,"variances":[],"matched":false,"reason":"no purchase order or receipt is available to match against yet"}"#;
        let answer: Match = decode_match(text).expect("the server shape decodes");
        assert!(!answer.matched);
        assert_eq!(
            match_line(&answer),
            "Not matched: no purchase order or receipt is available to match against yet."
        );
    }

    #[test]
    fn a_matched_bill_says_so_without_a_reason() {
        let text = r#"{"bill":"b1","po":"po1","receipt":"r1","variances":[],"matched":true}"#;
        let answer = decode_match(text).expect("the server shape decodes");
        assert_eq!(
            match_line(&answer),
            "Matched to the purchase order and the receipt."
        );
    }

    #[test]
    fn a_bill_total_is_shown_as_money() {
        let text = r#"{"id":"b1","vendor":"v1","vendor_ref":"INV-9","status":"approved","total":{"amount":"480","currency":"USD"}}"#;
        let bill = decode_bill(text).expect("the server shape decodes");
        assert_eq!(total_text(&bill.total), "480.00 USD");
    }

    #[test]
    fn a_malformed_bill_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_bill("not json"), Err(ApiError::Decode(_))));
    }
}
