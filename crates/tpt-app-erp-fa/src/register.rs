//! The asset register (fa, docs/domains/fa.md section 5): the assets in service, and the fully depreciated
//! ones, totalled by category, read from `GET /fa/register`. Read only; the server computes every figure.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// Who may read the register. Mirrors the server's `VIEW_ROLES` for `fa`.
pub const REGISTER_ROLES: &[&str] = &["viewer", "accountant", "admin"];

/// One category's line in the register.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Category {
    pub name: String,
    pub count: u64,
    pub cost: Value,
    pub accumulated: Value,
    pub net: Value,
}

/// The totals across every category.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Totals {
    pub cost: Value,
    pub accumulated: Value,
    pub net: Value,
}

/// The register (`GET /fa/register`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Register {
    pub categories: Vec<Category>,
    pub totals: Totals,
}

/// The per-app state of the register screen.
pub type RegisterState = Report<Register>;

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum RegisterMsg {
    /// Load the register (`GET /fa/register`).
    Load,
}

/// The register module: a read-only summary at `/fa/register`.
pub struct RegisterModule;

impl Module for RegisterModule {
    fn id(&self) -> &'static str {
        "fa-register"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Register",
            "/fa/register",
            Access::Roles(REGISTER_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fa/register",
            Access::Roles(REGISTER_ROLES),
            move |_: &Params| screen(&register_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<RegisterMsg>() else {
            return Update::Ignored;
        };
        match message {
            RegisterMsg::Load => {
                Report::load(&register_of(state), state, "/fa/register", decode);
            }
        }
        Update::Stay
    }
}

/// The register state of this app.
pub fn register_of(state: &AppState) -> Rc<RegisterState> {
    state.module_state::<RegisterState>()
}

/// The register screen body.
pub fn screen(register: &RegisterState) -> UITree<Msg> {
    let slot = register.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Asset register".to_string());
        c.text("Assets in service and fully depreciated, by category. The server computes every figure.".to_string());
        c.button("Load register").on_click(msg(RegisterMsg::Load));
        match &slot {
            Slot::Ready(register) if register.categories.is_empty() => {
                c.text("No categories yet.".to_string());
            }
            Slot::Ready(register) => {
                c.text(format!(
                    "Cost {}, accumulated depreciation {}, net book value {}.",
                    money_text(&register.totals.cost),
                    money_text(&register.totals.accumulated),
                    money_text(&register.totals.net)
                ));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Category", "Assets", "Cost", "Accumulated", "Net"],
                        register.categories.iter().map(|cat| {
                            [
                                cat.name.clone(),
                                cat.count.to_string(),
                                money_text(&cat.cost),
                                money_text(&cat.accumulated),
                                money_text(&cat.net),
                            ]
                        }),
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

fn msg(message: RegisterMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Register, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_register_decodes_its_categories_and_totals() {
        let text = r#"{"categories":[{"category":"c1","name":"Vehicles","count":2,
            "cost":{"amount":"1000","currency":"USD"},"accumulated":{"amount":"200","currency":"USD"},
            "net":{"amount":"800","currency":"USD"}}],
            "totals":{"cost":{"amount":"1000","currency":"USD"},"accumulated":{"amount":"200","currency":"USD"},"net":{"amount":"800","currency":"USD"}}}"#;
        let register = decode(text).expect("the server shape decodes");
        assert_eq!(register.categories[0].name, "Vehicles");
        assert_eq!(register.categories[0].count, 2);
        assert_eq!(money_text(&register.totals.net), "800.00 USD");
    }

    #[test]
    fn a_malformed_register_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
