//! The purchase order approval queue (`/proc/order-approvals`): the submitted orders, each with
//! approve. The server reads `GET /proc/orders` and acts with `POST /proc/orders/{id}/approve`. The
//! server decides who may approve what: a buyer approves orders up to the approval limit, an approver
//! or admin approves any, and nobody approves an order they submitted. The refusal text the server
//! sends is shown as it is. Orders have no reject: a submitted order is approved or left waiting.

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

use crate::approvals::{money_text, plain};

/// Who may approve an order. Mirrors the server's `APPROVE_ROLES` for `proc` (orders).
pub const APPROVE_ROLES: &[&str] = &["buyer", "approver", "admin"];

/// One order on the queue. Only the fields the screen shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Order {
    pub id: Value,
    pub status: String,
    #[serde(default)]
    pub supplier: Value,
    #[serde(default)]
    pub total: Value,
    #[serde(default)]
    pub submitted_by: Option<String>,
}

/// The order list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Orders {
    pub orders: Vec<Order>,
}

/// What the last approve said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum OrderApprovalMsg {
    /// Load the orders (`GET /proc/orders`).
    Load,
    /// Approve the order with this id.
    Approve { id: String },
}

/// The per-app state of the order approval queue.
pub struct OrderApprovalState {
    pub list: Rc<Report<Orders>>,
    pub post: Signal<Post>,
}

impl Default for OrderApprovalState {
    fn default() -> Self {
        Self {
            list: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The order approval queue module at `/proc/order-approvals`.
pub struct OrderApprovalModule;

impl Module for OrderApprovalModule {
    fn id(&self) -> &'static str {
        "proc-order-approvals"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Order approvals",
            "/proc/order-approvals",
            Access::Roles(APPROVE_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/proc/order-approvals",
            Access::Roles(APPROVE_ROLES),
            move |_: &Params| {
                let me = screen_state
                    .session
                    .current()
                    .map(|session| session.subject().to_string());
                screen(&order_approvals_of(&screen_state), me.as_deref())
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<OrderApprovalMsg>() else {
            return Update::Ignored;
        };
        match message {
            OrderApprovalMsg::Load => load(state),
            OrderApprovalMsg::Approve { id } => approve(state, id),
        }
        Update::Stay
    }
}

/// The order approval queue state of this app.
pub fn order_approvals_of(state: &AppState) -> Rc<OrderApprovalState> {
    state.module_state::<OrderApprovalState>()
}

fn load(state: &AppState) {
    Report::load(
        &order_approvals_of(state).list,
        state,
        "/proc/orders",
        decode,
    );
}

/// Approve one order, then reload the queue. The reload happens only when the server accepts.
fn approve(state: &AppState, id: &str) {
    let st = order_approvals_of(state);
    st.post.set(Post::InFlight);
    let path = format!("/proc/orders/{}/approve", percent_encode(id));
    let post = st.post.clone();
    let reload_state = state.clone();
    call_server(
        state,
        Method::Post,
        path,
        None,
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done("Approved the order.".into()));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The queue body: the submitted orders, each with approve. `me` is the signed-in subject: the
/// order they submitted is listed, without approve, since the server would refuse it.
pub fn screen(st: &OrderApprovalState, me: Option<&str>) -> UITree<Msg> {
    let slot = st.list.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Purchase order approvals".to_string());
        c.text("Submitted purchase orders waiting for approval.".to_string());
        c.button("Load orders")
            .on_click(msg(OrderApprovalMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let waiting: Vec<&Order> = list
                    .orders
                    .iter()
                    .filter(|order| order.status == "submitted")
                    .collect();
                if waiting.is_empty() {
                    c.text("No purchase orders are waiting for approval.".to_string());
                }
                for order in waiting {
                    let id = plain(&order.id);
                    let who = order
                        .submitted_by
                        .clone()
                        .unwrap_or_else(|| "no submitter".into());
                    c.text(format!(
                        "Order {id} to supplier {}, total {}, submitted by {who}.",
                        plain(&order.supplier),
                        money_text(&order.total)
                    ));
                    let own = me.is_some() && order.submitted_by.as_deref() == me;
                    if own {
                        c.text(
                            "You submitted this order, so another approver must approve it."
                                .to_string(),
                        );
                        continue;
                    }
                    let approve = c
                        .button(format!("Approve order {id}"))
                        .on_click(msg(OrderApprovalMsg::Approve { id: id.clone() }));
                    if in_flight {
                        approve.attr("disabled", "disabled");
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

fn msg(message: OrderApprovalMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Orders, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_list_decodes_and_shows_the_total_as_money() {
        let text = r#"{"orders":[{"id":"o1","supplier":"s1","status":"submitted","total":{"amount":"1250","currency":"USD"},"submitted_by":"ana","approved_by":null}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.orders[0].submitted_by.as_deref(), Some("ana"));
        assert_eq!(money_text(&list.orders[0].total), "1,250.00 USD");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
