//! The technician's list (`/cmms/my-work`): the work orders assigned to the person signed in, in a handheld layout, each with
//! a link to its own record. The server reads `GET /cmms/work-orders`, and it already shows a technician only the orders
//! assigned to them, so this screen shows what the server returns and adds nothing. Read only; time and parts are recorded
//! on the work order itself.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::links::{link_to, mounted_routes};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// Who sees the technician's list. Mirrors the server's `TECHNICIAN_ROLES` for `cmms`.
pub const MY_WORK_ROLES: &[&str] = &["technician", "planner", "admin"];

/// One work order on the list. Only the fields the list shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct WorkOrder {
    pub id: Value,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub priority: Value,
    pub status: Value,
    #[serde(default)]
    pub asset: Value,
}

/// The work order list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct WorkOrders {
    pub work_orders: Vec<WorkOrder>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum MyWorkMsg {
    /// Load the work orders (`GET /cmms/work-orders`).
    Load,
}

/// The per-app state of the technician's list.
pub type MyWorkState = Report<WorkOrders>;

/// The technician's list module at `/cmms/my-work`.
pub struct MyWorkModule;

impl Module for MyWorkModule {
    fn id(&self) -> &'static str {
        "cmms-my-work"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "My work",
            "/cmms/my-work",
            Access::Roles(MY_WORK_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/cmms/my-work",
            Access::Roles(MY_WORK_ROLES),
            move |_: &Params| {
                let mounted = mounted_routes(&screen_state);
                screen(&my_work_of(&screen_state), &mounted)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<MyWorkMsg>() else {
            return Update::Ignored;
        };
        match message {
            MyWorkMsg::Load => {
                Report::load(&my_work_of(state), state, "/cmms/work-orders", decode);
            }
        }
        Update::Stay
    }
}

/// The technician's list state of this app.
pub fn my_work_of(state: &AppState) -> Rc<MyWorkState> {
    state.module_state::<MyWorkState>()
}

/// Whether a work order is still to be done: not completed, closed or rejected.
pub fn is_open(status: &Value) -> bool {
    !matches!(plain(status).as_str(), "Completed" | "Closed" | "Rejected")
}

/// The technician's list body: the orders with their status, each with a link to its record.
pub fn screen(state: &MyWorkState, mounted: &[&str]) -> UITree<Msg> {
    let slot = state.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "My work".to_string());
        c.text("The work orders assigned to you. Record time and parts on each order.".to_string());
        c.button("Load my work").on_click(msg(MyWorkMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let open = list
                    .work_orders
                    .iter()
                    .filter(|wo| is_open(&wo.status))
                    .count();
                c.text(format!("{} open, {} in all.", open, list.work_orders.len()));
                if list.work_orders.is_empty() {
                    c.text("No work orders are assigned to you.".to_string());
                }
                for order in &list.work_orders {
                    let id = plain(&order.id);
                    c.heading(3, format!("Work order {id}"));
                    c.text(format!(
                        "{}. {} priority, {}, on {}.",
                        order.description,
                        plain(&order.priority),
                        plain(&order.status),
                        plain(&order.asset)
                    ));
                    if let Some(href) = link_to(
                        mounted,
                        "/cmms/work-orders/:id",
                        &[("id", percent_encode(&id).as_str())],
                    ) {
                        c.button(format!("Open work order {id}"))
                            .on_click(Msg::Navigate(href));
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

fn msg(message: MyWorkMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<WorkOrders, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_order_is_not_open() {
        assert!(is_open(&Value::String("InProgress".into())));
        assert!(!is_open(&Value::String("Completed".into())));
        assert!(!is_open(&Value::String("Rejected".into())));
    }

    #[test]
    fn the_assigned_list_decodes_each_order() {
        let text = r#"{"work_orders":[{"id":"w1","description":"Replace belt","priority":"high","status":"Scheduled","asset":"a1"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.work_orders[0].description, "Replace belt");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("nope"), Err(ApiError::Decode(_))));
    }
}
