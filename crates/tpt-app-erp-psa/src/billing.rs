//! The ready-to-bill screen (`/psa/billing`): each project that could be billed now, with its amount, and each project a
//! missing rate blocks, with the reason. The server reads `GET /psa/billing/ready` and raises a bill with
//! `POST /psa/projects/{id}/bill`, which takes no body for these projects. A milestone project is not listed, since its
//! amount is chosen when it is billed; the project's own screen does that.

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

use crate::budget::money_text;
use crate::timesheet::plain;

/// Who may read the ready list and raise a bill. Mirrors the server's `FINANCE_ROLES` for `psa`.
pub const FINANCE_ROLES: &[&str] = &["finance", "admin"];

/// A project that could be billed now.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ReadyProject {
    pub project: Value,
    pub name: String,
    #[serde(default)]
    pub billing: Value,
    pub amount: Value,
    #[serde(default)]
    pub entries: u64,
    #[serde(default)]
    pub expenses: u64,
}

/// A project a missing rate stops from being billed, with the reason the server gives.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BlockedProject {
    pub project: Value,
    pub name: String,
    pub reason: String,
}

/// The ready-to-bill answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ReadyList {
    pub ready: Vec<ReadyProject>,
    pub blocked: Vec<BlockedProject>,
}

/// What the last bill said.
#[derive(Clone, Debug, PartialEq)]
pub enum BillPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BillingMsg {
    /// Load the ready list (`GET /psa/billing/ready`).
    Load,
    /// Raise a bill for the project with this id, then reload the list.
    Bill { id: String, name: String },
}

/// The per-app state of the billing screen.
pub struct BillingState {
    pub list: Rc<Report<ReadyList>>,
    pub post: Signal<BillPost>,
}

impl Default for BillingState {
    fn default() -> Self {
        Self {
            list: Rc::new(Report::default()),
            post: Signal::new(BillPost::Idle),
        }
    }
}

/// The billing module: the ready list at `/psa/billing`.
pub struct BillingModule;

impl Module for BillingModule {
    fn id(&self) -> &'static str {
        "psa-billing"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Ready to bill",
            "/psa/billing",
            Access::Roles(FINANCE_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/psa/billing",
            Access::Roles(FINANCE_ROLES),
            move |_: &Params| screen(&billing_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BillingMsg>() else {
            return Update::Ignored;
        };
        match message {
            BillingMsg::Load => load(state),
            BillingMsg::Bill { id, name } => bill(state, id, name),
        }
        Update::Stay
    }
}

/// The billing state of this app.
pub fn billing_of(state: &AppState) -> Rc<BillingState> {
    state.module_state::<BillingState>()
}

fn load(state: &AppState) {
    Report::load(&billing_of(state).list, state, "/psa/billing/ready", decode);
}

/// Raise a bill for one project. The list is reloaded only when the server accepts the bill.
fn bill(state: &AppState, id: &str, name: &str) {
    let st = billing_of(state);
    st.post.set(BillPost::InFlight);
    let path = format!("/psa/projects/{}/bill", percent_encode(id));
    let post = st.post.clone();
    let reload_state = state.clone();
    let name = name.to_string();
    call_server(
        state,
        Method::Post,
        path,
        None,
        move |result| match result {
            Ok(_) => {
                post.set(BillPost::Done(format!("Raised the bill for {name}.")));
                load(&reload_state);
            }
            Err(error) => post.set(BillPost::Failed(error.user_message())),
        },
    );
}

/// One ready project as its row text: the name, the amount and what the bill takes.
pub fn ready_line(project: &ReadyProject) -> String {
    format!(
        "{}: {} for {} time entries and {} expenses.",
        project.name,
        money_text(&project.amount),
        project.entries,
        project.expenses
    )
}

/// The billing screen body.
pub fn screen(st: &BillingState) -> UITree<Msg> {
    let slot = st.list.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, BillPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Ready to bill".to_string());
        c.text("Projects that could be billed now. Raise a bill to take each one's time and expenses, or its budget.".to_string());
        c.button("Load ready projects")
            .on_click(msg(BillingMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                if list.ready.is_empty() {
                    c.text("No project is ready to bill.".to_string());
                }
                for project in &list.ready {
                    c.text(ready_line(project));
                    let id = plain(&project.project);
                    let bill = c.button(format!("Bill {}", project.name)).on_click(msg(
                        BillingMsg::Bill {
                            id,
                            name: project.name.clone(),
                        },
                    ));
                    if in_flight {
                        bill.attr("disabled", "disabled");
                    }
                }
                if !list.blocked.is_empty() {
                    c.heading(3, "Blocked".to_string());
                }
                for project in &list.blocked {
                    c.text(format!("{}: {}", project.name, project.reason));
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
            BillPost::Idle | BillPost::InFlight => {}
            BillPost::Done(text) => {
                c.with(ui::live_text(&text));
            }
            BillPost::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

fn msg(message: BillingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<ReadyList, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"ready":[{"project":"p1","name":"Refit","billing":"TimeAndMaterials","amount":{"amount":"480.00","currency":"USD"},"entries":3,"expenses":1},{"project":"p2","name":"Survey","billing":"Fixed","amount":{"amount":"10000.00","currency":"USD"},"entries":0,"expenses":0}],"blocked":[{"project":"p3","name":"Dock","reason":"ben has no rate on this project"}]}"#;

    #[test]
    fn the_ready_list_decodes_each_project_and_each_blocked_one() {
        let list = decode(ANSWER).expect("the server shape decodes");
        assert_eq!(list.ready.len(), 2);
        assert_eq!(list.ready[0].name, "Refit");
        assert_eq!(list.blocked[0].reason, "ben has no rate on this project");
    }

    #[test]
    fn a_ready_row_says_what_the_bill_takes() {
        let list = decode(ANSWER).unwrap();
        assert_eq!(
            ready_line(&list.ready[0]),
            "Refit: 480.00 USD for 3 time entries and 1 expenses."
        );
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
