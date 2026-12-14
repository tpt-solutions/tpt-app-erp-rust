//! The project budget (`/psa/projects/:id/budget`): the budget, the amount used so far, and what remains. Read only;
//! the server reads `GET /psa/projects/{id}/budget`. The actual counts approved and billed time and the project's
//! expenses. The answer does not name its project, so the screen remembers which project it asked for and shows the
//! figures only under that route.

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

/// Who may read a project's budget. Mirrors the server's `VIEW_ROLES` for `psa`.
pub const BUDGET_ROLES: &[&str] = &[
    "viewer",
    "consultant",
    "finance",
    "project_manager",
    "admin",
];

/// A project's budget figures, as money on the wire.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Budget {
    pub budget: Value,
    pub actual: Value,
    pub remaining: Value,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BudgetMsg {
    /// Load the budget of this project id.
    Load(String),
}

/// The per-app state: the project last asked for, and the answer.
pub struct BudgetState {
    pub project: Signal<String>,
    pub report: Rc<Report<Budget>>,
}

impl Default for BudgetState {
    fn default() -> Self {
        Self {
            project: Signal::new(String::new()),
            report: Rc::new(Report::default()),
        }
    }
}

/// The budget module at `/psa/projects/:id/budget`. Reached from a project, so it has no nav link of its own.
pub struct BudgetModule;

impl Module for BudgetModule {
    fn id(&self) -> &'static str {
        "psa-budget"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/psa/projects/:id/budget",
            Access::Roles(BUDGET_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&budget_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BudgetMsg>() else {
            return Update::Ignored;
        };
        match message {
            BudgetMsg::Load(id) => {
                let st = budget_of(state);
                st.project.set(id.clone());
                Report::load(
                    &st.report,
                    state,
                    &format!("/psa/projects/{}/budget", percent_encode(id)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The budget state of this app.
pub fn budget_of(state: &AppState) -> Rc<BudgetState> {
    state.module_state::<BudgetState>()
}

/// The budget screen for the project in the route.
pub fn screen(st: &BudgetState, id: &str) -> UITree<Msg> {
    let slot = st.report.slot.get();
    let asked = st.project.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Project budget".to_string());
        c.button("Load budget")
            .on_click(msg(BudgetMsg::Load(id.clone())));
        match &slot {
            Slot::Ready(budget) if asked == id => {
                c.text(format!("Budget {}.", money_text(&budget.budget)));
                c.text(format!("Used so far {}.", money_text(&budget.actual)));
                c.text(format!("Remaining {}.", money_text(&budget.remaining)));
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

fn msg(message: BudgetMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Budget, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_decodes_its_money() {
        let text = r#"{"budget":{"amount":"10000","currency":"USD"},"actual":{"amount":"2500","currency":"USD"},"remaining":{"amount":"7500","currency":"USD"}}"#;
        let budget = decode(text).expect("the server shape decodes");
        assert_eq!(money_text(&budget.budget), "10,000.00 USD");
        assert_eq!(money_text(&budget.remaining), "7,500.00 USD");
    }

    #[test]
    fn a_malformed_budget_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
