//! The subscriptions by status (`/subs/status`): every subscription from `GET /subs/subscriptions`, with a
//! count for each status and a choice that shows only the subscriptions in one status. The server has no status filter on
//! the list, so the screen filters the rows it has read; nothing is sent for the filter. A subscription's own record,
//! with its actions, is on the generic subscription screens.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::INVOICING_ADMIN;

/// The statuses a subscription can be in, as the server spells them.
pub const STATUSES: &[&str] = &["Trial", "Active", "Paused", "PastDue", "Cancelled"];

/// One subscription row. Only the fields the table shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Row {
    pub id: Value,
    pub customer: String,
    pub plan: Value,
    pub status: Value,
    #[serde(default)]
    pub next_bill: Value,
}

/// The list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Subscriptions {
    pub subscriptions: Vec<Row>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum StatusMsg {
    /// Load the subscriptions.
    Load,
    /// The status choice changed: an empty string shows every status.
    Pick(String),
}

/// The per-app state: the loaded list and the chosen status.
pub struct StatusState {
    pub list: Rc<Report<Subscriptions>>,
    pub pick: Signal<String>,
}

impl Default for StatusState {
    fn default() -> Self {
        Self {
            list: Rc::new(Report::default()),
            pick: Signal::new(String::new()),
        }
    }
}

/// The subscriptions-by-status module at `/subs/status`.
pub struct StatusModule;

impl Module for StatusModule {
    fn id(&self) -> &'static str {
        "subs-status"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Subscriptions by status",
            "/subs/status",
            Access::Roles(INVOICING_ADMIN),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/subs/status",
            Access::Roles(INVOICING_ADMIN),
            move |_: &Params| screen(&status_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<StatusMsg>() else {
            return Update::Ignored;
        };
        let st = status_of(state);
        match message {
            StatusMsg::Load => Report::load(&st.list, state, "/subs/subscriptions", decode),
            StatusMsg::Pick(status) => st.pick.set(status.clone()),
        }
        Update::Stay
    }
}

/// The by-status state of this app.
pub fn status_of(state: &AppState) -> Rc<StatusState> {
    state.module_state::<StatusState>()
}

/// How many rows are in each status, in the order of [`STATUSES`].
pub fn counts(rows: &[Row]) -> Vec<(&'static str, usize)> {
    STATUSES
        .iter()
        .map(|status| {
            (
                *status,
                rows.iter().filter(|r| plain(&r.status) == *status).count(),
            )
        })
        .collect()
}

/// The rows in the chosen status. An empty choice keeps every row.
pub fn filtered<'a>(rows: &'a [Row], pick: &str) -> Vec<&'a Row> {
    rows.iter()
        .filter(|r| pick.is_empty() || plain(&r.status) == pick)
        .collect()
}

/// The by-status screen body: the choice, the count per status, and the rows in the chosen status.
pub fn screen(st: &StatusState) -> UITree<Msg> {
    let slot = st.list.slot.get();
    let pick = st.pick.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Subscriptions by status".to_string());
        c.button("Load subscriptions")
            .on_click(msg(StatusMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let summary: Vec<String> = counts(&list.subscriptions)
                    .into_iter()
                    .map(|(status, n)| format!("{status} {n}"))
                    .collect();
                c.text(format!("Counts: {}.", summary.join(", ")));
                let options: Vec<(String, String)> =
                    std::iter::once((String::new(), "All statuses".to_string()))
                        .chain(STATUSES.iter().map(|s| (s.to_string(), s.to_string())))
                        .collect();
                c.select(options, pick.clone())
                    .aria("label", "Status")
                    .on_input(|text| msg(StatusMsg::Pick(text)));
                let rows = filtered(&list.subscriptions, &pick);
                if rows.is_empty() {
                    c.text("No subscriptions in this status.".to_string());
                }
                for row in rows {
                    c.text(format!(
                        "Subscription {}, customer {}, plan {}, {}, next bill {}.",
                        plain(&row.id),
                        row.customer,
                        plain(&row.plan),
                        plain(&row.status),
                        plain(&row.next_bill)
                    ));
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

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: StatusMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Subscriptions, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        serde_json::from_str::<Subscriptions>(
            r#"{"subscriptions":[
              {"id":"s1","customer":"acme","plan":"p1","status":"Active","next_bill":"2027-01-01"},
              {"id":"s2","customer":"beta","plan":"p1","status":"Paused"},
              {"id":"s3","customer":"gamma","plan":"p2","status":"Active"}]}"#,
        )
        .unwrap()
        .subscriptions
    }

    #[test]
    fn each_status_is_counted_and_an_empty_choice_keeps_every_row() {
        let list = rows();
        assert_eq!(counts(&list)[1], ("Active", 2));
        assert_eq!(counts(&list)[2], ("Paused", 1));
        assert_eq!(filtered(&list, "").len(), 3);
    }

    #[test]
    fn a_choice_shows_only_the_subscriptions_in_that_status() {
        let list = rows();
        let active = filtered(&list, "Active");
        assert_eq!(active.len(), 2);
        assert!(active.iter().all(|r| plain(&r.status) == "Active"));
        assert!(filtered(&list, "Cancelled").is_empty());
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
