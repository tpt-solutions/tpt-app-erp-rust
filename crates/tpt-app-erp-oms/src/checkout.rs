//! The basket and checkout screen (`/oms/checkout`), posted to `POST /oms/checkout`.
//!
//! The server's contract is a bare JSON array body and a `CheckoutOutcome` reply. Every failure
//! comes back as HTTP 500 with a plain-text message (docs/domains/oms.md section 3), so this screen
//! shows that text as it is and does not guess a cause from the status. The server runs the stock
//! reservation, promotion and ledger posting; this screen never computes a total.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{now_unix, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::config;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Any signed-in user may check out (docs/domains/oms.md section 2, F8).
const SIGNED_IN: tpt_app_erp_core::app::Access = tpt_app_erp_core::app::Access::SignedIn;

/// One line of the basket, as typed. Checked by [`check_basket`] before anything is sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub sku: String,
    pub qty: String,
    pub price: String,
}

/// Which basket field a change is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineField {
    Sku,
    Qty,
    Price,
}

/// A change the checkout screen asks for. Sent as [`Msg::Module`] and applied in `update`.
#[derive(Clone, Debug)]
pub enum CheckoutMsg {
    AddLine,
    RemoveLine(usize),
    Field(usize, LineField, String),
    Currency(String),
    Submit,
}

/// The server's answer to a checkout (`CheckoutOutcome`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Outcome {
    pub status: String,
    #[serde(default)]
    pub transaction_id: Option<String>,
    #[serde(default)]
    pub total: Value,
    #[serde(default)]
    pub backorders: Vec<Backorder>,
}

/// A line the server could not reserve, to be filled later.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Backorder {
    pub sku: String,
    pub qty: u32,
}

/// Where the checkout stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(Outcome),
    /// The server's plain-text message, or a transport failure, as shown to the user.
    Failed(String),
}

/// The basket and the last checkout, kept for the session.
pub struct CheckoutState {
    pub lines: Signal<Vec<Line>>,
    pub currency: Signal<String>,
    pub post: Signal<Post>,
    /// Guards against a second submit while one is in flight, which the screen also disables.
    in_flight: RefCell<bool>,
}

impl Default for CheckoutState {
    fn default() -> Self {
        Self {
            lines: Signal::new(vec![Line::default()]),
            currency: Signal::new("USD".to_string()),
            post: Signal::new(Post::Idle),
            in_flight: RefCell::new(false),
        }
    }
}

/// Check the basket. Returns each problem with the index of the line it is about (`None` for the
/// whole basket or the currency). An empty result means the basket can be sent.
pub fn check_basket(lines: &[Line], currency: &str) -> Vec<(Option<usize>, String)> {
    let mut problems = Vec::new();
    if lines.is_empty() {
        problems.push((None, "Add at least one line to the basket.".to_string()));
    }
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        problems.push((
            None,
            "Currency is a three-letter code, such as USD.".to_string(),
        ));
    }
    for (index, line) in lines.iter().enumerate() {
        if line.sku.trim().is_empty() {
            problems.push((Some(index), "Enter the product SKU.".to_string()));
        }
        if parse_qty(&line.qty).is_none() {
            problems.push((
                Some(index),
                "Quantity is a whole number of at least 1.".to_string(),
            ));
        }
        if parse_price(&line.price).is_none() {
            problems.push((
                Some(index),
                "Unit price is a positive amount with at most two decimal places.".to_string(),
            ));
        }
    }
    problems
}

/// A quantity of at least 1, or `None`.
pub fn parse_qty(text: &str) -> Option<u32> {
    text.trim().parse::<u32>().ok().filter(|q| *q >= 1)
}

/// A positive amount with at most two decimal places, written out to two places (`"10"` becomes
/// `"10.00"`), or `None`. Money stays a decimal string on the wire, so no float is involved.
pub fn parse_price(text: &str) -> Option<String> {
    let text = text.trim();
    let (whole, cents) = match text.split_once('.') {
        Some((whole, cents)) => (whole, cents),
        None => (text, ""),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || cents.len() > 2 || (!cents.is_empty() && !digits(cents)) {
        return None;
    }
    if whole.bytes().all(|b| b == b'0') && cents.bytes().all(|b| b == b'0') {
        return None;
    }
    Some(format!("{whole}.{cents:0<2}"))
}

/// The body `POST /oms/checkout` expects: a bare JSON array of lines. Call only on a basket that
/// [`check_basket`] accepted.
pub fn checkout_body(lines: &[Line], currency: &str) -> String {
    let rows: Vec<Value> = lines
        .iter()
        .map(|line| {
            json!({
                "sku": line.sku.trim(),
                "qty": parse_qty(&line.qty).unwrap_or(1),
                "unit_price": {
                    "amount": parse_price(&line.price).unwrap_or_default(),
                    "currency": currency,
                },
            })
        })
        .collect();
    Value::Array(rows).to_string()
}

/// A money value as the server sends it: a `{amount, currency}` object or a bare decimal string.
pub fn money_text(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let amount = map.get("amount").and_then(Value::as_str).unwrap_or("");
            let currency = map.get("currency").and_then(Value::as_str).unwrap_or("");
            format!("{amount} {currency}").trim().to_string()
        }
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Wrap a checkout message for the shell.
fn msg(message: CheckoutMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// Submit the basket. Ignored while one is in flight or while the basket fails its checks.
pub fn submit(state: &AppState, checkout: &Rc<CheckoutState>) {
    if *checkout.in_flight.borrow() {
        return;
    }
    let lines = checkout.lines.get();
    let currency = checkout.currency.get();
    if !check_basket(&lines, &currency).is_empty() {
        return;
    }
    *checkout.in_flight.borrow_mut() = true;
    checkout.post.set(Post::InFlight);
    let body = checkout_body(&lines, &currency);
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    let post = checkout.post.clone();
    let guard = checkout.clone();
    spawn(async move {
        let result = api
            .call_session(&session, now, Method::Post, "/oms/checkout", Some(body))
            .await;
        if let Err(error) = &result {
            tpt_app_erp_core::api::diagnostics::record_failure(&diagnostics, now, error);
        }
        *guard.in_flight.borrow_mut() = false;
        post.set(match result.and_then(|text| decode(&text)) {
            Ok(outcome) => Post::Done(outcome),
            Err(error) => Post::Failed(failure_text(&error)),
        });
    });
}

fn decode(text: &str) -> Result<Outcome, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// The text shown for a failed checkout. Core keeps the body of a 500 out of the error on purpose
/// (`ApiError::Internal` is fixed text), so every failure here shows core's wording. Until the
/// server's short-stock message can be shown, a short-stock failure reads as a server failure.
fn failure_text(error: &ApiError) -> String {
    error.user_message()
}

/// The checkout screen.
pub fn screen(checkout: &CheckoutState) -> UITree<Msg> {
    let lines = checkout.lines.get();
    let currency = checkout.currency.get();
    let post = checkout.post.get();
    let problems = check_basket(&lines, &currency);
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Checkout".to_string());
        c.text(
            "Add the products and quantities, then place the order. The server reserves stock and posts the sale."
                .to_string(),
        );
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            c.text(format!("Line {number}"));
            c.input(line.sku.clone())
                .aria("label", format!("Line {number} SKU"))
                .on_input(move |v| msg(CheckoutMsg::Field(index, LineField::Sku, v)));
            c.input(line.qty.clone())
                .aria("label", format!("Line {number} quantity"))
                .on_input(move |v| msg(CheckoutMsg::Field(index, LineField::Qty, v)));
            c.input(line.price.clone())
                .aria("label", format!("Line {number} unit price"))
                .on_input(move |v| msg(CheckoutMsg::Field(index, LineField::Price, v)));
            c.button(format!("Remove line {number}"))
                .on_click(msg(CheckoutMsg::RemoveLine(index)));
        }
        c.button("Add line").on_click(msg(CheckoutMsg::AddLine));
        c.input(currency.clone())
            .aria("label", "Currency")
            .on_input(|v| msg(CheckoutMsg::Currency(v)));
        for (line, text) in &problems {
            match line {
                Some(index) => {
                    c.with(ui::field_error(&format!("checkout-line-{index}"), text));
                }
                None => {
                    c.text(text.clone());
                }
            }
        }
        let submit_button = c.button("Place order").on_click(msg(CheckoutMsg::Submit));
        if !problems.is_empty() || in_flight {
            submit_button.attr("disabled", "disabled");
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(outcome) => {
                let mut summary = format!(
                    "Order {}. Total {}.",
                    outcome.status,
                    money_text(&outcome.total)
                );
                if let Some(id) = &outcome.transaction_id {
                    summary.push_str(&format!(" Transaction {id}."));
                }
                c.with(ui::live_text(&summary));
                for backorder in &outcome.backorders {
                    c.text(format!(
                        "Backordered: {} x {}",
                        backorder.sku, backorder.qty
                    ));
                }
            }
            Post::Failed(message) => {
                c.with(ui::alert(&message));
            }
        }
    })
}

/// The checkout part of the orders module. Its screen is `/oms/checkout`.
pub struct CheckoutModule;

impl Module for CheckoutModule {
    fn id(&self) -> &'static str {
        "oms-checkout"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new("Checkout", "/oms/checkout", SIGNED_IN)]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let checkout_state = state.clone();
        vec![Screen::new(
            "/oms/checkout",
            SIGNED_IN,
            move |_: &Params| screen(&checkout_of(&checkout_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<CheckoutMsg>() else {
            return Update::Ignored;
        };
        let checkout = checkout_of(state);
        match message.clone() {
            CheckoutMsg::AddLine => {
                let mut lines = checkout.lines.get();
                lines.push(Line::default());
                checkout.lines.set(lines);
            }
            CheckoutMsg::RemoveLine(index) => {
                let mut lines = checkout.lines.get();
                if index < lines.len() {
                    lines.remove(index);
                }
                checkout.lines.set(lines);
            }
            CheckoutMsg::Field(index, field, value) => {
                let mut lines = checkout.lines.get();
                if let Some(line) = lines.get_mut(index) {
                    match field {
                        LineField::Sku => line.sku = value,
                        LineField::Qty => line.qty = value,
                        LineField::Price => line.price = value,
                    }
                }
                checkout.lines.set(lines);
            }
            CheckoutMsg::Currency(value) => checkout.currency.set(value.trim().to_uppercase()),
            CheckoutMsg::Submit => submit(state, &checkout),
        }
        Update::Stay
    }
}

/// The checkout state for this session.
pub fn checkout_of(state: &AppState) -> Rc<CheckoutState> {
    state.module_state::<CheckoutState>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(sku: &str, qty: &str, price: &str) -> Line {
        Line {
            sku: sku.into(),
            qty: qty.into(),
            price: price.into(),
        }
    }

    #[test]
    fn a_good_basket_has_no_problems() {
        assert!(check_basket(&[line("SKU-1", "2", "10.5")], "USD").is_empty());
    }

    #[test]
    fn an_empty_basket_is_refused() {
        let problems = check_basket(&[], "USD");
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].0, None);
    }

    #[test]
    fn each_line_problem_names_its_line() {
        let problems = check_basket(&[line("", "0", "abc")], "USD");
        assert_eq!(problems.len(), 3);
        assert!(problems.iter().all(|(line, _)| *line == Some(0)));
    }

    #[test]
    fn a_bad_currency_is_refused() {
        assert_eq!(check_basket(&[line("A", "1", "1")], "usd").len(), 1);
        assert_eq!(check_basket(&[line("A", "1", "1")], "DOLLARS").len(), 1);
    }

    #[test]
    fn quantities_must_be_whole_and_at_least_one() {
        assert_eq!(parse_qty("1"), Some(1));
        assert_eq!(parse_qty(" 12 "), Some(12));
        assert_eq!(parse_qty("0"), None);
        assert_eq!(parse_qty("1.5"), None);
        assert_eq!(parse_qty("-2"), None);
        assert_eq!(parse_qty(""), None);
    }

    #[test]
    fn prices_are_written_to_two_places() {
        assert_eq!(parse_price("10"), Some("10.00".into()));
        assert_eq!(parse_price("10.5"), Some("10.50".into()));
        assert_eq!(parse_price("10.25"), Some("10.25".into()));
        assert_eq!(parse_price("10.255"), None);
        assert_eq!(parse_price("0"), None);
        assert_eq!(parse_price("0.00"), None);
        assert_eq!(parse_price("-1"), None);
        assert_eq!(parse_price("1e3"), None);
        assert_eq!(parse_price(""), None);
    }

    #[test]
    fn the_body_is_a_bare_array_of_lines() {
        let body = checkout_body(&[line(" SKU-1 ", "2", "10")], "USD");
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            value,
            json!([{"sku": "SKU-1", "qty": 2, "unit_price": {"amount": "10.00", "currency": "USD"}}])
        );
    }

    #[test]
    fn an_outcome_decodes_with_its_backorders() {
        let text = r#"{"status":"Backordered","transaction_id":"tx-1","subtotal":{"amount":"20.00","currency":"USD"},"discount":{"amount":"0.00","currency":"USD"},"total":{"amount":"20.00","currency":"USD"},"promo_applied":null,"backorders":[{"sku":"SKU-1","qty":1}]}"#;
        let outcome = decode(text).unwrap();
        assert_eq!(outcome.status, "Backordered");
        assert_eq!(
            outcome.backorders,
            vec![Backorder {
                sku: "SKU-1".into(),
                qty: 1
            }]
        );
        assert_eq!(money_text(&outcome.total), "20.00 USD");
    }

    #[test]
    fn money_is_shown_from_either_wire_shape() {
        assert_eq!(money_text(&json!("12.00")), "12.00");
        assert_eq!(
            money_text(&json!({"amount": "3.10", "currency": "EUR"})),
            "3.10 EUR"
        );
        assert_eq!(money_text(&Value::Null), "");
    }

    #[test]
    fn a_failed_checkout_shows_the_clients_fixed_wording() {
        assert_eq!(
            failure_text(&ApiError::Internal),
            ApiError::Internal.user_message()
        );
    }

    #[test]
    fn the_checkout_screen_renders_accessibly_and_shows_the_first_line() {
        use tpt_appfront::test::{assert_accessible, text_of, walk};
        let ui = screen(&CheckoutState::default());
        assert_accessible(&ui);
        let texts: Vec<String> = walk(&ui)
            .into_iter()
            .filter_map(text_of)
            .map(str::to_string)
            .collect();
        assert!(texts.iter().any(|t| t == "Checkout"), "heading shown");
        assert!(texts.iter().any(|t| t == "Line 1"), "first line shown");
    }
}
