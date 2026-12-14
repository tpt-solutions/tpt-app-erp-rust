//! The bank-change queue (`/ap/bank-changes`): the vendor bank-account changes waiting for a second person, with approve on
//! each, and the approved changes for audit. The server reads `GET /ap/bank-changes` (`{"pending": [...], "history": [...]}`)
//! and approves with `POST /ap/vendors/{id}/bank-change/approve`. Accounts show as their last four characters only, as the
//! server sends them. The server refuses an approval by the person who asked for the change (403) and answers 409 when none
//! is pending; the refusal is shown as sent.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::approvals::APPROVER_ROLES;

/// One change waiting for approval.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pending {
    pub id: Value,
    pub vendor: Value,
    pub bank_last4: String,
    #[serde(default)]
    pub requested_by: Value,
    #[serde(default)]
    pub requested_at: Value,
}

/// One approved change, for audit.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Decided {
    pub vendor: Value,
    pub bank_last4: String,
    #[serde(default)]
    pub requested_by: Value,
    #[serde(default)]
    pub approved_by: Value,
    #[serde(default)]
    pub approved_at: Value,
}

/// The bank-change answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BankChanges {
    pub pending: Vec<Pending>,
    pub history: Vec<Decided>,
}

/// What the last approval said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BankMsg {
    /// Load the queue and the audit history.
    Load,
    /// Approve the pending change for this vendor.
    Approve(String),
}

/// The per-app state of the bank-change queue.
pub struct BankState {
    pub changes: Rc<Report<BankChanges>>,
    pub post: Signal<Post>,
}

impl Default for BankState {
    fn default() -> Self {
        Self {
            changes: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The bank-change queue module at `/ap/bank-changes`.
pub struct BankChangesModule;

impl Module for BankChangesModule {
    fn id(&self) -> &'static str {
        "ap-bank-changes"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Bank changes",
            "/ap/bank-changes",
            Access::Roles(APPROVER_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/ap/bank-changes",
            Access::Roles(APPROVER_ROLES),
            move |_: &Params| screen(&bank_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BankMsg>() else {
            return Update::Ignored;
        };
        match message {
            BankMsg::Load => load(state),
            BankMsg::Approve(vendor) => approve(state, vendor),
        }
        Update::Stay
    }
}

/// The bank-change queue state of this app.
pub fn bank_of(state: &AppState) -> Rc<BankState> {
    state.module_state::<BankState>()
}

fn load(state: &AppState) {
    Report::load(&bank_of(state).changes, state, "/ap/bank-changes", decode);
}

fn approve(state: &AppState, vendor: &str) {
    let st = bank_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let path = format!("/ap/vendors/{}/bank-change/approve", percent_encode(vendor));
    call_server(
        state,
        Method::Post,
        path,
        None,
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done("Approved the bank change.".into()));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The text of a pending change: its vendor, the last four characters, and who asked.
pub fn pending_text(change: &Pending) -> String {
    format!(
        "Vendor {}: account ending {}, asked for by {}.",
        plain(&change.vendor),
        change.bank_last4,
        plain(&change.requested_by)
    )
}

/// The text of an approved change for the audit list.
pub fn decided_text(change: &Decided) -> String {
    format!(
        "Vendor {}: account ending {}, asked for by {}, approved by {} at {}.",
        plain(&change.vendor),
        change.bank_last4,
        plain(&change.requested_by),
        plain(&change.approved_by),
        plain(&change.approved_at)
    )
}

/// The queue body: the pending changes, each with approve, then the approved changes.
pub fn screen(st: &BankState) -> UITree<Msg> {
    let slot = st.changes.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Bank changes".to_string());
        c.text(
            "A vendor's bank account changes only when a second person approves it. The account is shown as its last four characters."
                .to_string(),
        );
        c.button("Load bank changes").on_click(msg(BankMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                c.heading(3, "Waiting for approval".to_string());
                if list.pending.is_empty() {
                    c.text("No bank change is waiting.".to_string());
                }
                for change in &list.pending {
                    let vendor = plain(&change.vendor);
                    c.text(pending_text(change));
                    let approve = c
                        .button(format!("Approve bank change for vendor {vendor}"))
                        .on_click(msg(BankMsg::Approve(vendor.clone())));
                    if in_flight {
                        approve.attr("disabled", "disabled");
                    }
                }
                c.heading(3, "Approved changes".to_string());
                if list.history.is_empty() {
                    c.text("No approved changes yet.".to_string());
                }
                for change in &list.history {
                    c.text(decided_text(change));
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
            Post::Done(text) => {
                c.with(ui::live_text(text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(text));
            }
            Post::Idle | Post::InFlight => {}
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

fn msg(message: BankMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<BankChanges, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_decodes_the_pending_and_approved_changes() {
        let text = r#"{"pending":[{"id":"c1","vendor":"v1","bank_last4":"6819","requested_by":"pat","requested_at":"2026-12-15T09:00:00Z"}],
            "history":[{"vendor":"v2","bank_last4":"1234","requested_by":"pat","approved_by":"sam","approved_at":"2026-12-14T10:00:00Z"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(
            pending_text(&list.pending[0]),
            "Vendor v1: account ending 6819, asked for by pat."
        );
        assert_eq!(
            decided_text(&list.history[0]),
            "Vendor v2: account ending 1234, asked for by pat, approved by sam at 2026-12-14T10:00:00Z."
        );
    }

    #[test]
    fn a_malformed_queue_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("nope"), Err(ApiError::Decode(_))));
    }
}
