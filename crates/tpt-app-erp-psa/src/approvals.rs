//! The timesheet approvals screen (`/psa/approvals`): the submitted timesheets, each with approve and reject.
//! The server reads `GET /psa/timesheets` (an approver sees every consultant's) and acts with
//! `POST /psa/timesheets/{id}/approve` or `/reject`. The server refuses a consultant approving their own sheet;
//! the refusal text is shown as the server sends it where it has text.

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

/// Who may approve. Mirrors the server's `APPROVER_ROLES` for `psa`.
pub const APPROVER_ROLES: &[&str] = &["project_manager", "admin"];

/// One timesheet on the list. Only the fields the screen shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Timesheet {
    pub id: Value,
    pub consultant: String,
    pub week: Value,
    pub status: String,
}

/// The timesheet list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Timesheets {
    pub timesheets: Vec<Timesheet>,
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
    /// Load the timesheets (`GET /psa/timesheets`).
    Load,
    /// Approve (true) or reject (false) the timesheet with this id.
    Decide { id: String, approve: bool },
}

/// The per-app state of the approvals screen.
pub struct ApprovalState {
    pub list: Rc<Report<Timesheets>>,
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

/// The approvals module: a list with approve and reject at `/psa/approvals`.
pub struct ApprovalModule;

impl Module for ApprovalModule {
    fn id(&self) -> &'static str {
        "psa-approvals"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Approvals",
            "/psa/approvals",
            Access::Roles(APPROVER_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/psa/approvals",
            Access::Roles(APPROVER_ROLES),
            move |_: &Params| screen(&approvals_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ApprovalMsg>() else {
            return Update::Ignored;
        };
        match message {
            ApprovalMsg::Load => {
                Report::load(&approvals_of(state).list, state, "/psa/timesheets", decode);
            }
            ApprovalMsg::Decide { id, approve } => decide(state, id, *approve),
        }
        Update::Stay
    }
}

/// The approvals state of this app.
pub fn approvals_of(state: &AppState) -> Rc<ApprovalState> {
    state.module_state::<ApprovalState>()
}

/// Approve or reject one timesheet, then reload the list. The reload happens only when the server accepts.
fn decide(state: &AppState, id: &str, approve: bool) {
    let st = approvals_of(state);
    st.post.set(Post::InFlight);
    let verb = if approve { "approve" } else { "reject" };
    let path = format!("/psa/timesheets/{}/{verb}", percent_encode(id));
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
                        "Approved the timesheet."
                    } else {
                        "Rejected the timesheet."
                    }
                    .into(),
                ));
                Report::load(
                    &approvals_of(&reload_state).list,
                    &reload_state,
                    "/psa/timesheets",
                    decode,
                );
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The approvals screen body.
pub fn screen(st: &ApprovalState) -> UITree<Msg> {
    let slot = st.list.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Timesheet approvals".to_string());
        c.text(
            "Submitted timesheets, by consultant and week. Approve or reject each one.".to_string(),
        );
        c.button("Load timesheets").on_click(msg(ApprovalMsg::Load));
        match &slot {
            Slot::Ready(sheets) => {
                let submitted: Vec<&Timesheet> = sheets
                    .timesheets
                    .iter()
                    .filter(|t| t.status == "submitted")
                    .collect();
                if submitted.is_empty() {
                    c.text("No timesheets are waiting for approval.".to_string());
                }
                for sheet in submitted {
                    let id = plain(&sheet.id);
                    let who = format!("{} week of {}", sheet.consultant, plain(&sheet.week));
                    c.text(who.clone());
                    let approve =
                        c.button(format!("Approve {who}"))
                            .on_click(msg(ApprovalMsg::Decide {
                                id: id.clone(),
                                approve: true,
                            }));
                    if in_flight {
                        approve.attr("disabled", "disabled");
                    }
                    let reject = c
                        .button(format!("Reject {who}"))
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

fn decode(text: &str) -> Result<Timesheets, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timesheet_list_decodes_each_sheet() {
        let text = r#"{"timesheets":[{"id":"t1","consultant":"ana","week":"2026-12-07","status":"submitted","reviewer":null}]}"#;
        let sheets = decode(text).expect("the server shape decodes");
        assert_eq!(sheets.timesheets[0].consultant, "ana");
        assert_eq!(plain(&sheets.timesheets[0].week), "2026-12-07");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
