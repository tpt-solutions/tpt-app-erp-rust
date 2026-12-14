//! The stock view (`/scrap/stock`): what the yards hold, by material, with the weight and the cost. Read only;
//! the server reads `GET /scrap/stock` and answers `{"stock": [...]}`. The server's row has no bay, so the view
//! lists by material.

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

/// Who may read the stock. Mirrors the server's `VIEW_ROLES` for `scrap`.
pub const STOCK_ROLES: &[&str] = &["viewer", "scale_operator", "buyer", "dispatcher", "admin"];

/// One material's stock.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Line {
    pub material: Value,
    pub kilograms: Value,
    pub cost: Value,
}

/// The stock answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stock {
    pub stock: Vec<Line>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum StockMsg {
    /// Load the stock (`GET /scrap/stock`).
    Load,
}

/// The per-app state of the stock screen.
pub type StockState = Report<Stock>;

/// The stock module: a read-only view at `/scrap/stock`.
pub struct StockModule;

impl Module for StockModule {
    fn id(&self) -> &'static str {
        "scrap-stock"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Stock",
            "/scrap/stock",
            Access::Roles(STOCK_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/scrap/stock",
            Access::Roles(STOCK_ROLES),
            move |_: &Params| screen(&stock_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<StockMsg>() else {
            return Update::Ignored;
        };
        match message {
            StockMsg::Load => {
                Report::load(&stock_of(state), state, "/scrap/stock", decode);
            }
        }
        Update::Stay
    }
}

/// The stock state of this app.
pub fn stock_of(state: &AppState) -> Rc<StockState> {
    state.module_state::<StockState>()
}

/// The stock screen body.
pub fn screen(stock: &StockState) -> UITree<Msg> {
    let slot = stock.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Stock".to_string());
        c.text("What the yards hold, by material. The server computes every figure.".to_string());
        c.button("Load stock").on_click(msg(StockMsg::Load));
        match &slot {
            Slot::Ready(stock) if stock.stock.is_empty() => {
                c.text("No stock held.".to_string());
            }
            Slot::Ready(stock) => {
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Material", "Kilograms", "Cost"],
                        stock.stock.iter().map(|line| {
                            [
                                plain(&line.material),
                                plain(&line.kilograms),
                                money_text(&line.cost),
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

fn msg(message: StockMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Stock, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stock_answer_decodes_each_material() {
        let text = r#"{"stock":[{"material":"m1","kilograms":"120.5","cost":{"amount":"300","currency":"USD"}}]}"#;
        let stock = decode(text).expect("the server shape decodes");
        assert_eq!(plain(&stock.stock[0].kilograms), "120.5");
        assert_eq!(money_text(&stock.stock[0].cost), "300.00 USD");
    }

    #[test]
    fn a_malformed_answer_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
