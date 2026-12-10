//! The register (`/pos/sale`): ring a sale with lines and tenders, and show the receipt summary.
//!
//! The server's sale request takes whole major units for prices, tax and tender amounts (F9), so a
//! sale cannot carry cents, and this screen accepts only whole numbers. The server applies pricing,
//! tax and promotions and answers with the totals; this screen shows what came back and never sets
//! a total of its own. The estimate it shows before ringing is only a hint, because promotions can
//! lower the total below it.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// The tender kinds the server accepts (`TenderKind`).
pub const TENDER_KINDS: &[&str] = &["Cash", "Card", "GiftCard", "StoreCredit"];

/// One line as typed. Checked by [`check_sale`] before anything is sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub item: String,
    pub name: String,
    pub qty: String,
    pub price: String,
    pub tax: String,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            item: String::new(),
            name: String::new(),
            qty: "1".into(),
            price: String::new(),
            tax: "0".into(),
        }
    }
}

/// One tender as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Tender {
    pub kind: String,
    pub amount: String,
}

/// Which line field a change is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineField {
    Item,
    Name,
    Qty,
    Price,
    Tax,
}

/// A change the register asks for. Sent as [`Msg::Module`] and applied in `update`.
#[derive(Clone, Debug)]
pub enum RegisterMsg {
    AddLine,
    RemoveLine(usize),
    Line(usize, LineField, String),
    AddTender,
    RemoveTender(usize),
    TenderKind(usize, String),
    TenderAmount(usize, String),
    Ring,
}

/// The receipt summary from `SaleOutcome`. Money is shown as the server sent it.
#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    pub txn_id: String,
    pub status: String,
    pub subtotal: String,
    pub tax: String,
    pub discount: String,
    pub total: String,
    pub applied: Vec<String>,
}

#[derive(Deserialize)]
struct Outcome {
    txn_id: String,
    status: String,
    subtotal: Value,
    tax: Value,
    discount: Value,
    total: Value,
    #[serde(default)]
    applied_tenders: Vec<Value>,
}

/// Where a problem is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Line(usize),
    Tender(usize),
    Sale,
}

/// Where the last ring stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(Receipt),
    Failed(String),
}

/// The register's state for the session.
pub struct RegisterState {
    pub lines: Signal<Vec<Line>>,
    pub tenders: Signal<Vec<Tender>>,
    pub post: Signal<Post>,
    in_flight: RefCell<bool>,
}

impl Default for RegisterState {
    fn default() -> Self {
        Self {
            lines: Signal::new(vec![Line::default()]),
            tenders: Signal::new(vec![Tender {
                kind: "Cash".into(),
                amount: String::new(),
            }]),
            post: Signal::new(Post::Idle),
            in_flight: RefCell::new(false),
        }
    }
}

/// A whole number of units, or `None`. Cents are refused, as the server refuses them.
pub fn whole_units(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Check the sale. Each problem says where it is. An empty result means the sale can be rung.
pub fn check_sale(lines: &[Line], tenders: &[Tender]) -> Vec<(Place, String)> {
    let mut problems = Vec::new();
    if lines.is_empty() {
        problems.push((Place::Sale, "Add at least one line.".to_string()));
    }
    for (index, line) in lines.iter().enumerate() {
        if line.item.trim().is_empty() {
            problems.push((Place::Line(index), "Enter the item id.".to_string()));
        }
        if !matches!(whole_units(&line.qty), Some(q) if q >= 1) {
            problems.push((
                Place::Line(index),
                "Quantity is a whole number of at least 1.".to_string(),
            ));
        }
        if whole_units(&line.price).is_none() {
            problems.push((
                Place::Line(index),
                "Unit price is a whole number of units (no cents).".to_string(),
            ));
        }
        if !line.tax.trim().is_empty() && whole_units(&line.tax).is_none() {
            problems.push((
                Place::Line(index),
                "Tax is a whole number of units (no cents).".to_string(),
            ));
        }
    }
    if tenders.is_empty() {
        problems.push((Place::Sale, "Add at least one tender.".to_string()));
    }
    for (index, tender) in tenders.iter().enumerate() {
        if !TENDER_KINDS.contains(&tender.kind.as_str()) {
            problems.push((
                Place::Tender(index),
                format!("Tender kind is one of {}.", TENDER_KINDS.join(", ")),
            ));
        }
        if !matches!(whole_units(&tender.amount), Some(a) if a >= 1) {
            problems.push((
                Place::Tender(index),
                "Tender amount is a whole number above 0.".to_string(),
            ));
        }
    }
    problems
}

/// The sum of the typed lines (quantity times price, plus tax), in whole units, before promotions.
/// A hint only; the server's total is the one that counts.
pub fn estimate(lines: &[Line]) -> u64 {
    lines
        .iter()
        .map(|line| {
            let qty = whole_units(&line.qty).unwrap_or(0);
            let price = whole_units(&line.price).unwrap_or(0);
            let tax = whole_units(&line.tax).unwrap_or(0);
            qty * price + tax
        })
        .sum()
}

/// The sale request body: lines and tenders with whole-unit amounts.
pub fn sale_body(lines: &[Line], tenders: &[Tender]) -> String {
    let lines: Vec<Value> = lines
        .iter()
        .map(|line| {
            json!({
                "item": line.item.trim(),
                "name": line.name.trim(),
                "qty": whole_units(&line.qty).unwrap_or(1),
                "unit_price": whole_units(&line.price).unwrap_or(0),
                "tax": whole_units(&line.tax).unwrap_or(0),
            })
        })
        .collect();
    let tenders: Vec<Value> = tenders
        .iter()
        .map(|tender| {
            json!({
                "kind": tender.kind,
                "amount": whole_units(&tender.amount).unwrap_or(0),
            })
        })
        .collect();
    json!({ "lines": lines, "tenders": tenders }).to_string()
}

/// A money value as the server sends it: a `{amount, currency}` object or a bare value.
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

fn decode(text: &str) -> Result<Receipt, ApiError> {
    let outcome: Outcome =
        serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))?;
    Ok(Receipt {
        txn_id: outcome.txn_id,
        status: outcome.status,
        subtotal: money_text(&outcome.subtotal),
        tax: money_text(&outcome.tax),
        discount: money_text(&outcome.discount),
        total: money_text(&outcome.total),
        applied: outcome.applied_tenders.iter().map(money_text).collect(),
    })
}

/// Wrap a register message for the shell.
fn msg(message: RegisterMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// Ring the sale (`POST /pos/sale`). Ignored while one is in flight or while the sale fails its checks.
pub fn ring(state: &AppState, register: &Rc<RegisterState>) {
    if *register.in_flight.borrow() {
        return;
    }
    let lines = register.lines.get();
    let tenders = register.tenders.get();
    if !check_sale(&lines, &tenders).is_empty() {
        return;
    }
    *register.in_flight.borrow_mut() = true;
    register.post.set(Post::InFlight);
    let body = sale_body(&lines, &tenders);
    let guard = register.clone();
    let post = register.post.clone();
    call_server(
        state,
        Method::Post,
        "/pos/sale".into(),
        Some(body),
        move |result| {
            *guard.in_flight.borrow_mut() = false;
            post.set(match result.and_then(|text| decode(&text)) {
                Ok(receipt) => Post::Done(receipt),
                Err(error) => Post::Failed(error.user_message()),
            });
        },
    );
}

/// The register screen.
pub fn screen(register: &RegisterState) -> UITree<Msg> {
    let lines = register.lines.get();
    let tenders = register.tenders.get();
    let post = register.post.get();
    let problems = check_sale(&lines, &tenders);
    let in_flight = matches!(post, Post::InFlight);
    let estimated = estimate(&lines);
    let tendered: u64 = tenders
        .iter()
        .map(|t| whole_units(&t.amount).unwrap_or(0))
        .sum();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Register".to_string());
        c.text(
            "Enter the lines and the tenders, then ring the sale. Whole units only. The server sets the total."
                .to_string(),
        );
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            c.text(format!("Line {number}"));
            let field =
                |c: &mut ContainerBuilder<Msg>, label: &str, value: &str, which: LineField| {
                    c.input(value.to_string())
                        .aria("label", format!("Line {number} {label}"))
                        .on_input(move |v| msg(RegisterMsg::Line(index, which, v)));
                };
            field(c, "item id", &line.item, LineField::Item);
            field(c, "name", &line.name, LineField::Name);
            field(c, "quantity", &line.qty, LineField::Qty);
            field(c, "unit price", &line.price, LineField::Price);
            field(c, "tax", &line.tax, LineField::Tax);
            for (place, text) in &problems {
                if *place == Place::Line(index) {
                    c.with(ui::field_error(&format!("register-line-{index}"), text));
                }
            }
            c.button(format!("Remove line {number}"))
                .on_click(msg(RegisterMsg::RemoveLine(index)));
        }
        c.button("Add line").on_click(msg(RegisterMsg::AddLine));
        for (index, tender) in tenders.iter().enumerate() {
            let number = index + 1;
            c.text(format!("Tender {number}"));
            c.input(tender.kind.clone())
                .aria("label", format!("Tender {number} kind"))
                .on_input(move |v| msg(RegisterMsg::TenderKind(index, v)));
            c.input(tender.amount.clone())
                .aria("label", format!("Tender {number} amount"))
                .on_input(move |v| msg(RegisterMsg::TenderAmount(index, v)));
            for (place, text) in &problems {
                if *place == Place::Tender(index) {
                    c.with(ui::field_error(&format!("register-tender-{index}"), text));
                }
            }
            c.button(format!("Remove tender {number}"))
                .on_click(msg(RegisterMsg::RemoveTender(index)));
        }
        c.button("Add tender").on_click(msg(RegisterMsg::AddTender));
        c.text(format!(
            "Estimated {estimated} before promotions. Tendered {tendered}."
        ));
        if tendered < estimated && !tenders.is_empty() {
            c.text(
                "The tenders are below the estimate. The server decides the final total."
                    .to_string(),
            );
        }
        for (place, text) in &problems {
            if *place == Place::Sale {
                c.text(text.clone());
            }
        }
        let ring_button = c.button("Ring sale").on_click(msg(RegisterMsg::Ring));
        if !problems.is_empty() || in_flight {
            ring_button.attr("disabled", "disabled");
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(receipt) => {
                let mut summary = format!(
                    "Sale {}. Total {}. Transaction {}.",
                    receipt.status, receipt.total, receipt.txn_id
                );
                if !receipt.applied.is_empty() {
                    summary.push_str(&format!(" Tendered {}.", receipt.applied.join(", ")));
                }
                c.with(ui::live_text(&summary));
                c.text(format!(
                    "Subtotal {}, tax {}, discount {}.",
                    receipt.subtotal, receipt.tax, receipt.discount
                ));
            }
            Post::Failed(message) => {
                c.with(ui::alert(&message));
            }
        }
    })
}

/// The register part of the point-of-sale module. Its screen is `/pos/sale`.
pub struct RegisterModule;

fn register_of(state: &AppState) -> Rc<RegisterState> {
    state.module_state::<RegisterState>()
}

impl Module for RegisterModule {
    fn id(&self) -> &'static str {
        "pos-register"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new("Register", "/pos/sale", Access::SignedIn)]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let register_state = state.clone();
        vec![Screen::new(
            "/pos/sale",
            Access::SignedIn,
            move |_: &Params| screen(&register_of(&register_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<RegisterMsg>() else {
            return Update::Ignored;
        };
        let register = register_of(state);
        match message.clone() {
            RegisterMsg::AddLine => {
                let mut lines = register.lines.get();
                lines.push(Line::default());
                register.lines.set(lines);
            }
            RegisterMsg::RemoveLine(index) => {
                let mut lines = register.lines.get();
                if index < lines.len() {
                    lines.remove(index);
                }
                register.lines.set(lines);
            }
            RegisterMsg::Line(index, field, value) => {
                let mut lines = register.lines.get();
                if let Some(line) = lines.get_mut(index) {
                    match field {
                        LineField::Item => line.item = value,
                        LineField::Name => line.name = value,
                        LineField::Qty => line.qty = value,
                        LineField::Price => line.price = value,
                        LineField::Tax => line.tax = value,
                    }
                }
                register.lines.set(lines);
            }
            RegisterMsg::AddTender => {
                let mut tenders = register.tenders.get();
                tenders.push(Tender {
                    kind: "Cash".into(),
                    amount: String::new(),
                });
                register.tenders.set(tenders);
            }
            RegisterMsg::RemoveTender(index) => {
                let mut tenders = register.tenders.get();
                if index < tenders.len() {
                    tenders.remove(index);
                }
                register.tenders.set(tenders);
            }
            RegisterMsg::TenderKind(index, value) => {
                let mut tenders = register.tenders.get();
                if let Some(tender) = tenders.get_mut(index) {
                    tender.kind = value.trim().to_string();
                }
                register.tenders.set(tenders);
            }
            RegisterMsg::TenderAmount(index, value) => {
                let mut tenders = register.tenders.get();
                if let Some(tender) = tenders.get_mut(index) {
                    tender.amount = value;
                }
                register.tenders.set(tenders);
            }
            RegisterMsg::Ring => ring(state, &register),
        }
        Update::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(item: &str, qty: &str, price: &str, tax: &str) -> Line {
        Line {
            item: item.into(),
            name: String::new(),
            qty: qty.into(),
            price: price.into(),
            tax: tax.into(),
        }
    }

    fn tender(kind: &str, amount: &str) -> Tender {
        Tender {
            kind: kind.into(),
            amount: amount.into(),
        }
    }

    #[test]
    fn a_whole_unit_sale_has_no_problems() {
        let problems = check_sale(&[line("ITEM-1", "2", "5", "0")], &[tender("Cash", "10")]);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn cents_are_refused() {
        assert!(whole_units("5.50").is_none());
        let problems = check_sale(&[line("ITEM-1", "1", "5.50", "0")], &[tender("Cash", "6")]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].0, Place::Line(0));
    }

    #[test]
    fn a_sale_needs_a_line_and_a_tender() {
        let problems = check_sale(&[], &[]);
        assert_eq!(problems.len(), 2);
        assert!(problems.iter().all(|(place, _)| *place == Place::Sale));
    }

    #[test]
    fn an_unknown_tender_kind_is_refused_on_its_tender() {
        let problems = check_sale(&[line("ITEM-1", "1", "5", "0")], &[tender("Cheque", "5")]);
        assert_eq!(
            problems,
            vec![(
                Place::Tender(0),
                "Tender kind is one of Cash, Card, GiftCard, StoreCredit.".to_string()
            )]
        );
    }

    #[test]
    fn the_estimate_is_quantity_times_price_plus_tax() {
        let lines = [line("A", "2", "5", "1"), line("B", "1", "10", "0")];
        assert_eq!(estimate(&lines), 21);
    }

    #[test]
    fn the_body_carries_whole_units() {
        let body = sale_body(&[line(" ITEM-1 ", "2", "5", "")], &[tender("Card", "10")]);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["lines"][0]["item"], "ITEM-1");
        assert_eq!(value["lines"][0]["unit_price"], 5);
        assert_eq!(value["lines"][0]["tax"], 0);
        assert_eq!(value["tenders"][0], json!({"kind": "Card", "amount": 10}));
    }

    #[test]
    fn a_receipt_decodes_from_the_server_shape() {
        let text = r#"{"txn_id":"t1","subtotal":{"amount":"5","currency":"USD"},"tax":{"amount":"0","currency":"USD"},"discount":{"amount":"0","currency":"USD"},"total":{"amount":"5","currency":"USD"},"status":"Captured","applied_tenders":[{"amount":"5","currency":"USD"}],"pricing_applied":false,"promotion":null}"#;
        let receipt = decode(text).unwrap();
        assert_eq!(receipt.status, "Captured");
        assert_eq!(receipt.total, "5 USD");
        assert_eq!(receipt.applied, vec!["5 USD".to_string()]);
    }

    #[test]
    fn the_register_renders_accessibly_and_disables_ringing_while_incomplete() {
        use tpt_appfront::test::{assert_accessible, text_of, walk};
        let ui = screen(&RegisterState::default());
        assert_accessible(&ui);
        let texts: Vec<String> = walk(&ui)
            .into_iter()
            .filter_map(text_of)
            .map(str::to_string)
            .collect();
        assert!(texts.iter().any(|t| t == "Register"));
        assert!(texts.iter().any(|t| t == "Line 1"));
    }
}
