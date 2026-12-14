//! The approval queue (`/proc/approvals`): the submitted requisitions, each with approve and reject. The server
//! reads `GET /proc/requisitions` (an approver sees every requester's) and acts with
//! `POST /proc/requisitions/{id}/approve` or `/reject`. The server refuses an approver approving their own
//! requisition; the refusal text is shown as the server sends it where it has text. Purchase orders awaiting
//! approval are not in this queue yet.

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

/// Who may approve. Mirrors the server's `APPROVER_ROLES` for `proc`.
pub const APPROVER_ROLES: &[&str] = &["approver", "admin"];

/// One requisition on the queue. Only the fields the screen shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Requisition {
    pub id: Value,
    #[serde(default)]
    pub requester: Option<String>,
    pub status: String,
    #[serde(default)]
    pub needed_by: Value,
    #[serde(default)]
    pub estimate: Value,
}

/// The requisition list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Requisitions {
    pub requisitions: Vec<Requisition>,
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
    /// Load the requisitions (`GET /proc/requisitions`).
    Load,
    /// Approve (true) or reject (false) the requisition with this id.
    Decide { id: String, approve: bool },
}

/// The per-app state of the approval queue.
pub struct ApprovalState {
    pub list: Rc<Report<Requisitions>>,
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

/// The approval queue module at `/proc/approvals`.
pub struct ApprovalModule;

impl Module for ApprovalModule {
    fn id(&self) -> &'static str {
        "proc-approvals"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Approvals",
            "/proc/approvals",
            Access::Roles(APPROVER_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/proc/approvals",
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
    Report::load(
        &approvals_of(state).list,
        state,
        "/proc/requisitions",
        decode,
    );
}

/// Approve or reject one requisition, then reload the queue. The reload happens only when the server accepts.
fn decide(state: &AppState, id: &str, approve: bool) {
    let st = approvals_of(state);
    st.post.set(Post::InFlight);
    let verb = if approve { "approve" } else { "reject" };
    let path = format!("/proc/requisitions/{}/{verb}", percent_encode(id));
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
                        "Approved the requisition."
                    } else {
                        "Rejected the requisition."
                    }
                    .into(),
                ));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The approval queue body: the submitted requisitions, each with approve and reject.
pub fn screen(st: &ApprovalState) -> UITree<Msg> {
    let slot = st.list.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Approval queue".to_string());
        c.text("Submitted requisitions waiting for approval.".to_string());
        c.button("Load queue").on_click(msg(ApprovalMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let waiting: Vec<&Requisition> = list
                    .requisitions
                    .iter()
                    .filter(|r| r.status == "submitted")
                    .collect();
                if waiting.is_empty() {
                    c.text("No requisitions are waiting for approval.".to_string());
                }
                for req in waiting {
                    let id = plain(&req.id);
                    let who = req
                        .requester
                        .clone()
                        .unwrap_or_else(|| "no requester".into());
                    c.text(format!(
                        "Requisition {id} from {who}, needed by {}, estimate {}.",
                        plain(&req.needed_by),
                        money_text(&req.estimate)
                    ));
                    let approve = c.button(format!("Approve requisition {id}")).on_click(msg(
                        ApprovalMsg::Decide {
                            id: id.clone(),
                            approve: true,
                        },
                    ));
                    if in_flight {
                        approve.attr("disabled", "disabled");
                    }
                    let reject = c
                        .button(format!("Reject requisition {id}"))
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

fn decode(text: &str) -> Result<Requisitions, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_requisition_list_decodes_each_requisition() {
        let text = r#"{"requisitions":[{"id":"r1","requester":"ana","status":"submitted","needed_by":"2026-12-20","lines":[],"estimate":{"amount":"250","currency":"USD"},"approved_by":null,"order":null,"created_at":"2026-12-10T09:00:00Z"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.requisitions[0].requester.as_deref(), Some("ana"));
        assert_eq!(money_text(&list.requisitions[0].estimate), "250.00 USD");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
