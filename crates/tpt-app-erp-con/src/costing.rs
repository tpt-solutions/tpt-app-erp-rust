//! The job costing screen (`/con/jobs/:id/costing`): the budget against the actual, the committed subcontract
//! value and the forecast, read only. The server reads `GET /con/jobs/{id}/costing` and sets the figures; this screen
//! shows them, and says so in words when the forecast is above the budget. The answer does not name its job, so the
//! screen remembers which job it asked for and shows the figures only under that route.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::VIEW_ROLES;

/// A job's costing figures, as money on the wire.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Costing {
    pub budget: Value,
    pub committed: Value,
    pub actual: Value,
    pub forecast: Value,
    pub variance: Value,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum CostingMsg {
    /// Load the costing of this job id.
    Load(String),
}

/// The per-app state: the job last asked for, and the answer.
pub struct CostingState {
    pub job: Signal<String>,
    pub report: Rc<Report<Costing>>,
}

impl Default for CostingState {
    fn default() -> Self {
        Self {
            job: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// The costing module at `/con/jobs/:id/costing`. Reached from a job, so it has no nav link of its own.
pub struct CostingModule;

impl Module for CostingModule {
    fn id(&self) -> &'static str {
        "con-costing"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/con/jobs/:id/costing",
            Access::Roles(VIEW_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&costing_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<CostingMsg>() else {
            return Update::Ignored;
        };
        match message {
            CostingMsg::Load(id) => {
                let st = costing_of(state);
                st.job.set(id.clone());
                Report::load(
                    &st.report,
                    state,
                    &format!("/con/jobs/{}/costing", percent_encode(id)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The costing state of this app.
pub fn costing_of(state: &AppState) -> Rc<CostingState> {
    state.module_state::<CostingState>()
}

/// The costing screen for the job in the route.
pub fn screen(st: &CostingState, id: &str) -> UITree<Msg> {
    let slot = st.report.slot.get();
    let asked = st.job.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Job costing".to_string());
        c.button("Load costing")
            .on_click(msg(CostingMsg::Load(id.clone())));
        match &slot {
            Slot::Ready(costing) if asked == id => {
                for line in lines(costing) {
                    c.text(line);
                }
                if is_over_budget(costing) {
                    c.with(ui::alert(&format!(
                        "This job is over budget: the forecast {} is above the budget {}.",
                        money_text(&costing.forecast),
                        money_text(&costing.budget)
                    )));
                }
            }
            Slot::Ready(_) => {}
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

/// The figures as the lines the screen shows, in the order the server sends them.
pub fn lines(costing: &Costing) -> Vec<String> {
    vec![
        format!("Budget {}.", money_text(&costing.budget)),
        format!(
            "Committed in subcontracts {}.",
            money_text(&costing.committed)
        ),
        format!("Actual cost {}.", money_text(&costing.actual)),
        format!("Forecast {}.", money_text(&costing.forecast)),
        format!("Variance {}.", money_text(&costing.variance)),
    ]
}

/// Whether the server's variance is below zero, which is how it reports an overrun. A figure that is not money is
/// not an overrun.
pub fn is_over_budget(costing: &Costing) -> bool {
    parse_wire_money(&costing.variance)
        .map(|money| money.amount().is_sign_negative() && !money.amount().is_zero())
        .unwrap_or(false)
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

fn msg(message: CostingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Costing, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNDER: &str = r#"{"budget":{"amount":"10000","currency":"USD"},"committed":{"amount":"2000","currency":"USD"},"actual":{"amount":"4000","currency":"USD"},"forecast":{"amount":"10000","currency":"USD"},"variance":{"amount":"0","currency":"USD"}}"#;
    const OVER: &str = r#"{"budget":{"amount":"10000","currency":"USD"},"committed":{"amount":"0","currency":"USD"},"actual":{"amount":"12500","currency":"USD"},"forecast":{"amount":"12500","currency":"USD"},"variance":{"amount":"-2500","currency":"USD"}}"#;

    #[test]
    fn the_costing_decodes_and_shows_each_figure_as_money() {
        let costing = decode(UNDER).expect("the server shape decodes");
        assert_eq!(
            lines(&costing),
            vec![
                "Budget 10,000.00 USD.",
                "Committed in subcontracts 2,000.00 USD.",
                "Actual cost 4,000.00 USD.",
                "Forecast 10,000.00 USD.",
                "Variance 0.00 USD.",
            ]
        );
    }

    #[test]
    fn a_job_with_a_negative_variance_is_over_budget_and_one_at_zero_is_not() {
        assert!(!is_over_budget(&decode(UNDER).unwrap()));
        assert!(is_over_budget(&decode(OVER).unwrap()));
    }

    #[test]
    fn a_malformed_costing_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
