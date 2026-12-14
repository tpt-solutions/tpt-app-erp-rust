//! The arrears report (re, docs/domains/re.md section 5): the leases whose charges exceed their payments,
//! with the balance owed, read from `GET /re/arrears`. Read only. The server computes every balance; this
//! module shows them.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{
    now_unix, Access, AppState, Module, Msg, NavLink, Params, Screen, Update,
};
use tpt_app_erp_core::config;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read the arrears. Mirrors the server's `PORTFOLIO_ROLES` for `property`.
pub const ARREARS_ROLES: &[&str] = &["viewer", "property_manager", "bookkeeper", "admin"];

/// One lease in arrears (`arrears[]` on the wire).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Arrear {
    pub lease: String,
    pub balance: Value,
}

#[derive(Deserialize)]
struct ArrearsBody {
    arrears: Vec<Arrear>,
}

/// The state of the report on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading(u64),
    Ready(Vec<Arrear>),
    Failed(ApiError),
}

/// The per-app state of the arrears screen.
pub struct ArrearsState {
    pub report: Signal<Slot>,
    generation: Cell<u64>,
}

impl Default for ArrearsState {
    fn default() -> Self {
        Self {
            report: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ArrearsMsg {
    /// Load the arrears (`GET /re/arrears`).
    Load,
}

/// The arrears module: a read-only report at `/re/arrears`.
pub struct ArrearsModule;

impl Module for ArrearsModule {
    fn id(&self) -> &'static str {
        "re-arrears"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Arrears",
            "/re/arrears",
            Access::Roles(ARREARS_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/re/arrears",
            Access::Roles(ARREARS_ROLES),
            move |_: &Params| screen(&arrears_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ArrearsMsg>() else {
            return Update::Ignored;
        };
        match message {
            ArrearsMsg::Load => load(state, &arrears_of(state)),
        }
        Update::Stay
    }
}

/// The arrears state of this app.
pub fn arrears_of(state: &AppState) -> Rc<ArrearsState> {
    state.module_state::<ArrearsState>()
}

/// Load the arrears. A response that arrives after a newer load started is ignored.
pub fn load(state: &AppState, arrears: &Rc<ArrearsState>) {
    let generation = arrears.generation.get() + 1;
    arrears.generation.set(generation);
    arrears.report.set(Slot::Loading(generation));
    let report = arrears.report.clone();
    let latest = Rc::clone(arrears);
    request(
        state,
        Method::Get,
        "/re/arrears".into(),
        None,
        move |result| {
            let outcome = result.and_then(|text| decode(&text));
            if latest.generation.get() != generation {
                return;
            }
            report.set(match outcome {
                Ok(rows) => Slot::Ready(rows),
                Err(error) => Slot::Failed(error),
            });
        },
    );
}

/// The arrears screen body.
pub fn screen(arrears: &ArrearsState) -> UITree<Msg> {
    let slot = arrears.report.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Arrears".to_string());
        c.text("Leases whose charges exceed their payments, with the balance owed.".to_string());
        c.button("Load arrears").on_click(msg(ArrearsMsg::Load));
        match &slot {
            Slot::Ready(rows) if rows.is_empty() => {
                c.text("No leases are in arrears.".to_string());
            }
            Slot::Ready(rows) => {
                c.text(format!("{} leases are in arrears.", rows.len()));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Lease", "Balance owed"],
                        rows.iter()
                            .map(|r| [r.lease.clone(), money_text(&r.balance)]),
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

/// A money value from the server as display text, or its raw text if it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => value.to_string(),
    }
}

fn msg(message: ArrearsMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Vec<Arrear>, ApiError> {
    serde_json::from_str::<ArrearsBody>(text)
        .map(|body| body.arrears)
        .map_err(|e| ApiError::Decode(e.to_string()))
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
    fn the_arrears_decode_from_the_server_shape() {
        let text = r#"{"arrears":[{"lease":"l1","balance":{"amount":"120","currency":"USD"}}]}"#;
        let rows = decode(text).expect("the server shape decodes");
        assert_eq!(rows[0].lease, "l1");
        assert_eq!(money_text(&rows[0].balance), "120.00 USD");
    }

    #[test]
    fn an_empty_arrears_list_decodes() {
        assert!(decode(r#"{"arrears":[]}"#).expect("decodes").is_empty());
    }

    #[test]
    fn a_malformed_arrears_body_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
