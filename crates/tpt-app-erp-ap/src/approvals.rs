//! The bill approval queue (`/ap/approvals`): the bills pending approval, each with approve and reject. The server
//! reads `GET /ap/bills` (every bill, for a reader) and acts with `POST /ap/bills/{id}/approve` or `/reject`. The
//! queue shows the bills whose status is `pending_approval`. Bank changes are approved elsewhere and are not here.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may approve. Mirrors the server's `APPROVER_ROLES` for `ap`.
pub const APPROVER_ROLES: &[&str] = &["approver", "admin"];

/// One bill on the queue. Only the fields the screen shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bill {
    pub id: Value,
    pub vendor: Value,
    pub vendor_ref: String,
    pub status: String,
    #[serde(default)]
    pub due: Value,
    #[serde(default)]
    pub total: Value,
}

/// The bill list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bills {
    pub bills: Vec<Bill>,
}

/// What the last approve or reject said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ApprovalMsg {
    /// Load the bills (`GET /ap/bills`).
    Load,
    /// Approve (true) or reject (false) the bill with this id.
    Decide { id: String, approve: bool },
}

/// The per-app state of the bill approval queue.
pub struct ApprovalState {
    pub list: Rc<Report<Bills>>,
    pub post: Signal<Post>,
}

impl Default for ApprovalState {
    fn default() -> Self {
        Self {
            list: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The bill approval queue module at `/ap/approvals`.
pub struct ApprovalModule;

impl Module for ApprovalModule {
    fn id(&self) -> &'static str {
        "ap-approvals"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Approvals",
            "/ap/approvals",
            Access::Roles(APPROVER_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/ap/approvals",
            Access::Roles(APPROVER_ROLES),
            move |_: &Params| screen(&approvals_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ApprovalMsg>() else {
            return Update::Ignored;
        };
        match message {
            ApprovalMsg::Load => load(state),
            ApprovalMsg::Decide { id, approve } => decide(state, id, *approve),
        }
        Update::Stay
    }
}

/// The approval queue state of this app.
pub fn approvals_of(state: &AppState) -> Rc<ApprovalState> {
    state.module_state::<ApprovalState>()
}

fn load(state: &AppState) {
    Report::load(&approvals_of(state).list, state, "/ap/bills", decode);
}

/// Approve or reject one bill, then reload the queue. The reload happens only when the server accepts.
fn decide(state: &AppState, id: &str, approve: bool) {
    let st = approvals_of(state);
    st.post.set(Post::InFlight);
    let verb = if approve { "approve" } else { "reject" };
    let path = format!("/ap/bills/{}/{verb}", percent_encode(id));
    let post = st.post.clone();
    let reload_state = state.clone();
    call_server(
        state,
        Method::Post,
        path,
        None,
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(
                    if approve {
                        "Approved the bill."
                    } else {
                        "Rejected the bill."
                    }
                    .into(),
                ));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The approval queue body: the bills pending approval, each with approve and reject.
pub fn screen(st: &ApprovalState) -> UITree<Msg> {
    let slot = st.list.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Bill approvals".to_string());
        c.text("Bills waiting for approval. Approve or reject each one.".to_string());
        c.button("Load bills").on_click(msg(ApprovalMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let waiting: Vec<&Bill> = list
                    .bills
                    .iter()
                    .filter(|b| b.status == "pending_approval")
                    .collect();
                if waiting.is_empty() {
                    c.text("No bills are waiting for approval.".to_string());
                }
                for bill in waiting {
                    let id = plain(&bill.id);
                    c.text(format!(
                        "Bill {} from vendor {}, due {}, total {}.",
                        bill.vendor_ref,
                        plain(&bill.vendor),
                        plain(&bill.due),
                        money_text(&bill.total)
                    ));
                    let approve = c
                        .button(format!("Approve bill {}", bill.vendor_ref))
                        .on_click(msg(ApprovalMsg::Decide {
                            id: id.clone(),
                            approve: true,
                        }));
                    if in_flight {
                        approve.attr("disabled", "disabled");
                    }
                    let reject = c
                        .button(format!("Reject bill {}", bill.vendor_ref))
                        .on_click(msg(ApprovalMsg::Decide { id, approve: false }));
                    if in_flight {
                        reject.attr("disabled", "disabled");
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

fn msg(message: ApprovalMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Bills, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bill_list_decodes_each_bill() {
        let text = r#"{"bills":[{"id":"b1","vendor":"v1","vendor_ref":"INV-9","status":"pending_approval","due":"2026-12-30","total":{"amount":"480","currency":"USD"}}]}"#;
        let bills = decode(text).expect("the server shape decodes");
        assert_eq!(bills.bills[0].vendor_ref, "INV-9");
        assert_eq!(money_text(&bills.bills[0].total), "480.00 USD");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
