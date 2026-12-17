//! The subscriptions metrics (subs, docs/domains/subs.md section 5): monthly recurring revenue, churn
//! and the active count, read from `GET /subs/metrics`. Read only. The server computes every figure;
//! this module shows them.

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

/// Who may read the metrics. Mirrors the server's `VIEW_ROLES` for `subs`.
pub const METRICS_ROLES: &[&str] = &["viewer", "support", "invoicing_admin", "admin"];

/// The metrics (`GET /subs/metrics`). `mrr` is a money value; `churn` is the cancelled share of all
/// subscriptions as a fraction, sent as the server sends it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Metrics {
    pub mrr: Value,
    pub churn: Value,
    pub active: u64,
}

/// The state of the metrics on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading(u64),
    Ready(Metrics),
    Failed(ApiError),
}

/// The per-app state of the metrics screen.
pub struct MetricsState {
    pub report: Signal<Slot>,
    generation: Cell<u64>,
}

impl Default for MetricsState {
    fn default() -> Self {
        Self {
            report: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum MetricsMsg {
    /// Load the metrics (`GET /subs/metrics`).
    Load,
}

/// The metrics module: a read-only summary at `/subs/metrics`.
pub struct MetricsModule;

impl Module for MetricsModule {
    fn id(&self) -> &'static str {
        "subs-metrics"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Metrics",
            "/subs/metrics",
            Access::Roles(METRICS_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/subs/metrics",
            Access::Roles(METRICS_ROLES),
            move |_: &Params| screen(&metrics_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<MetricsMsg>() else {
            return Update::Ignored;
        };
        match message {
            MetricsMsg::Load => load(state, &metrics_of(state)),
        }
        Update::Stay
    }
}

/// The metrics state of this app.
pub fn metrics_of(state: &AppState) -> Rc<MetricsState> {
    state.module_state::<MetricsState>()
}

/// Load the metrics. A response that arrives after a newer load started is ignored.
pub fn load(state: &AppState, metrics: &Rc<MetricsState>) {
    let generation = metrics.generation.get() + 1;
    metrics.generation.set(generation);
    metrics.report.set(Slot::Loading(generation));
    let report = metrics.report.clone();
    let latest = Rc::clone(metrics);
    request(
        state,
        Method::Get,
        "/subs/metrics".into(),
        None,
        move |result| {
            let outcome = result.and_then(|text| decode(&text));
            if latest.generation.get() != generation {
                return;
            }
            report.set(match outcome {
                Ok(metrics) => Slot::Ready(metrics),
                Err(error) => Slot::Failed(error),
            });
        },
    );
}

/// The metrics screen body.
pub fn screen(metrics: &MetricsState) -> UITree<Msg> {
    let slot = metrics.report.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Subscription metrics".to_string());
        c.text(
            "Monthly recurring revenue, churn and active subscriptions. The server computes every figure."
                .to_string(),
        );
        c.button("Load metrics").on_click(msg(MetricsMsg::Load));
        match &slot {
            Slot::Ready(metrics) => {
                c.text(format!(
                    "Monthly recurring revenue: {}",
                    money_text(&metrics.mrr)
                ));
                c.text(format!("Active subscriptions: {}", metrics.active));
                c.text(format!(
                    "Churn: {} of subscriptions cancelled.",
                    churn_text(&metrics.churn)
                ));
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

/// The churn fraction as a percentage with one decimal place. A value that is not a number is shown
/// as the server sent it.
pub fn churn_text(value: &Value) -> String {
    let fraction = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    match fraction {
        Some(f) => format!("{:.1}%", f * 100.0),
        None => value.to_string(),
    }
}

fn msg(message: MetricsMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Metrics, ApiError> {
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
    use serde_json::json;

    #[test]
    fn churn_is_shown_as_a_percentage_with_one_decimal() {
        assert_eq!(churn_text(&json!("0.25")), "25.0%");
        assert_eq!(churn_text(&json!(0.5)), "50.0%");
        assert_eq!(churn_text(&json!("0")), "0.0%");
    }

    #[test]
    fn churn_that_is_not_a_number_is_shown_as_sent() {
        assert_eq!(churn_text(&json!("n/a")), "\"n/a\"");
    }

    #[test]
    fn metrics_decode_from_the_server_shape() {
        let text = r#"{"mrr":{"amount":"120","currency":"USD"},"churn":"0.25","active":4}"#;
        let metrics = decode(text).expect("the server shape decodes");
        assert_eq!(metrics.active, 4);
        assert_eq!(money_text(&metrics.mrr), "120.00 USD");
    }

    #[test]
    fn malformed_metrics_are_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
