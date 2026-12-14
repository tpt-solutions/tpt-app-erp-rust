//! The maintenance backlog (cmms, docs/domains/cmms.md section 5): the open work orders (not closed or
//! rejected), counted by priority, read from `GET /cmms/backlog`. Read only. The server computes the
//! counts; this module shows them.

use std::any::Any;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::Deserialize;
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{
    now_unix, Access, AppState, Module, Msg, NavLink, Params, Screen, Update,
};
use tpt_app_erp_core::config;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read the backlog. Mirrors the server's `PLANNER_ROLES` for `cmms`.
pub const BACKLOG_ROLES: &[&str] = &["planner", "admin"];

/// The backlog (`GET /cmms/backlog`): the open work order count, the count by priority (the priority
/// names are the server's, lower case), and the ids of the open orders.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Backlog {
    pub total: u64,
    pub by_priority: BTreeMap<String, u64>,
    pub work_orders: Vec<String>,
}

/// The state of the backlog on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading(u64),
    Ready(Backlog),
    Failed(ApiError),
}

/// The per-app state of the backlog screen.
pub struct BacklogState {
    pub report: Signal<Slot>,
    generation: Cell<u64>,
}

impl Default for BacklogState {
    fn default() -> Self {
        Self {
            report: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BacklogMsg {
    /// Load the backlog (`GET /cmms/backlog`).
    Load,
}

/// The backlog module: a read-only summary at `/cmms/backlog`.
pub struct BacklogModule;

impl Module for BacklogModule {
    fn id(&self) -> &'static str {
        "cmms-backlog"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Backlog",
            "/cmms/backlog",
            Access::Roles(BACKLOG_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/cmms/backlog",
            Access::Roles(BACKLOG_ROLES),
            move |_: &Params| screen(&backlog_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BacklogMsg>() else {
            return Update::Ignored;
        };
        match message {
            BacklogMsg::Load => load(state, &backlog_of(state)),
        }
        Update::Stay
    }
}

/// The backlog state of this app.
pub fn backlog_of(state: &AppState) -> Rc<BacklogState> {
    state.module_state::<BacklogState>()
}

/// Load the backlog. A response that arrives after a newer load started is ignored.
pub fn load(state: &AppState, backlog: &Rc<BacklogState>) {
    let generation = backlog.generation.get() + 1;
    backlog.generation.set(generation);
    backlog.report.set(Slot::Loading(generation));
    let report = backlog.report.clone();
    let latest = Rc::clone(backlog);
    request(
        state,
        Method::Get,
        "/cmms/backlog".into(),
        None,
        move |result| {
            let outcome = result.and_then(|text| decode(&text));
            if latest.generation.get() != generation {
                return;
            }
            report.set(match outcome {
                Ok(backlog) => Slot::Ready(backlog),
                Err(error) => Slot::Failed(error),
            });
        },
    );
}

/// The backlog screen body.
pub fn screen(backlog: &BacklogState) -> UITree<Msg> {
    let slot = backlog.report.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Backlog".to_string());
        c.text("Open work orders: not closed and not rejected.".to_string());
        c.button("Load backlog").on_click(msg(BacklogMsg::Load));
        match &slot {
            Slot::Ready(backlog) if backlog.total == 0 => {
                c.text("No open work orders.".to_string());
            }
            Slot::Ready(backlog) => {
                c.text(format!("{} open work orders.", backlog.total));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Priority", "Open"],
                        backlog
                            .by_priority
                            .iter()
                            .map(|(priority, count)| [priority.clone(), count.to_string()]),
                    );
                }))
                .class("table-scroll");
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Work order"],
                        backlog.work_orders.iter().map(|id| [id.clone()]),
                    );
                }))
                .class("table-scroll");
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

fn msg(message: BacklogMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Backlog, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn request(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    done: impl FnOnce(Result<String, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api.call_session(&session, now, method, &path, body).await;
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backlog_decodes_its_counts_and_ids() {
        let text =
            r#"{"total":3,"by_priority":{"high":1,"normal":2},"work_orders":["w1","w2","w3"]}"#;
        let backlog = decode(text).expect("the server shape decodes");
        assert_eq!(backlog.total, 3);
        assert_eq!(backlog.by_priority.get("normal"), Some(&2));
        assert_eq!(backlog.work_orders.len(), 3);
    }

    #[test]
    fn a_malformed_backlog_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
