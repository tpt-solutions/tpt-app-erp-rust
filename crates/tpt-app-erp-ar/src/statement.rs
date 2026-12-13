//! A customer's statement (ar, docs/domains/ar.md section 5): the invoices and credit notes for one
//! customer and what they owe, read from `GET /ar/customers/{id}/statement`. Read only. The server
//! computes every figure and leaves out drafts and cancelled invoices; this module shows them.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::ageing::{money_text, request, AGEING_ROLES};

/// The customer a statement is for (`customer` on the wire).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Party {
    pub id: String,
    pub name: String,
}

/// The statement (`GET /ar/customers/{id}/statement`). Invoices and credit notes stay as the
/// server sends them, and the screen reads the fields it shows.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Statement {
    pub customer: Party,
    pub invoices: Vec<Value>,
    pub credit_notes: Vec<Value>,
    pub balance: Value,
}

/// The state of the statement on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading(u64),
    Ready(Statement),
    Failed(ApiError),
}

/// The per-app state of the statement screen.
pub struct StatementState {
    pub statement: Signal<Slot>,
    generation: Cell<u64>,
}

impl Default for StatementState {
    fn default() -> Self {
        Self {
            statement: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum StatementMsg {
    /// Load the statement of this customer id.
    Load(String),
}

/// The statement module: a read-only screen at `/ar/customers/:id/statement`. It is reached from
/// a customer, so it has no nav link of its own.
pub struct StatementModule;

impl Module for StatementModule {
    fn id(&self) -> &'static str {
        "ar-statement"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/ar/customers/:id/statement",
            Access::Roles(AGEING_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&statement_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<StatementMsg>() else {
            return Update::Ignored;
        };
        match message {
            StatementMsg::Load(id) => load(state, &statement_of(state), id),
        }
        Update::Stay
    }
}

/// The statement state of this app.
pub fn statement_of(state: &AppState) -> Rc<StatementState> {
    state.module_state::<StatementState>()
}

/// Load the statement of one customer. A response that arrives after a newer load started is
/// ignored, so the screen shows the latest request.
pub fn load(state: &AppState, statement: &Rc<StatementState>, id: &str) {
    let generation = statement.generation.get() + 1;
    statement.generation.set(generation);
    statement.statement.set(Slot::Loading(generation));
    let signal = statement.statement.clone();
    let latest = Rc::clone(statement);
    let path = format!("/ar/customers/{id}/statement");
    request(state, Method::Get, path, None, move |result| {
        let outcome = result.and_then(|text| decode(&text));
        if latest.generation.get() != generation {
            return;
        }
        signal.set(match outcome {
            Ok(statement) => Slot::Ready(statement),
            Err(error) => Slot::Failed(error),
        });
    });
}

/// The statement screen body for the customer in the route.
pub fn screen(statement: &StatementState, id: &str) -> UITree<Msg> {
    let slot = statement.statement.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Customer statement".to_string());
        c.button("Load statement").on_click(msg(StatementMsg::Load(id.clone())));
        match &slot {
            // A statement for another customer is not shown under this route.
            Slot::Ready(statement) if statement.customer.id == id => statement_body(c, statement),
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

fn statement_body(c: &mut ContainerBuilder<Msg>, statement: &Statement) {
    c.heading(3, statement.customer.name.clone());
    c.text(format!("Balance owed: {}", money_text(&statement.balance)));
    if statement.invoices.is_empty() {
        c.text("No invoices.".to_string());
    } else {
        let headers = ["Number", "Date", "Due", "Status", "Total", "Balance"];
        c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
            t.data_grid(
                headers,
                statement.invoices.iter().map(invoice_row),
            );
        }))
        .class("table-scroll");
    }
    if !statement.credit_notes.is_empty() {
        let headers = ["Number", "Date", "Total"];
        c.heading(3, "Credit notes".to_string());
        c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
            t.data_grid(
                headers,
                statement.credit_notes.iter().map(credit_note_row),
            );
        }))
        .class("table-scroll");
    }
}

/// One invoice row: number, dates, status, total and balance.
fn invoice_row(invoice: &Value) -> [String; 6] {
    [
        text_field(invoice, "number"),
        text_field(invoice, "date"),
        text_field(invoice, "due"),
        text_field(invoice, "status"),
        money_field(invoice, "total"),
        money_field(invoice, "balance"),
    ]
}

/// One credit note row: number, date and total.
fn credit_note_row(note: &Value) -> [String; 3] {
    [
        text_field(note, "number"),
        text_field(note, "date"),
        money_field(note, "total"),
    ]
}

/// A plain field as text. A missing or null field is empty, so a draft without a number shows a
/// blank cell rather than `null`.
fn text_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// A money field as text; a missing or null field is empty.
fn money_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(amount) => money_text(amount),
    }
}

fn msg(message: StatementMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Statement, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_invoice_row_has_its_number_dates_status_total_and_balance() {
        let invoice = json!({
            "number": "INV-0007",
            "date": "2026-11-01",
            "due": "2026-12-01",
            "status": "issued",
            "total": { "amount": "120", "currency": "USD" },
            "balance": { "amount": "40.5", "currency": "USD" },
        });
        assert_eq!(
            invoice_row(&invoice),
            [
                "INV-0007".to_string(),
                "2026-11-01".to_string(),
                "2026-12-01".to_string(),
                "issued".to_string(),
                "120.00 USD".to_string(),
                "40.50 USD".to_string(),
            ]
        );
    }

    #[test]
    fn a_missing_or_null_field_is_an_empty_cell_not_null() {
        let draft = json!({ "number": null, "status": "draft" });
        let row = invoice_row(&draft);
        assert_eq!(row[0], "");
        assert_eq!(row[3], "draft");
        assert_eq!(row[4], "");
    }

    #[test]
    fn a_statement_decodes_from_the_server_shape() {
        let text = r#"{"customer":{"id":"c1","name":"Ada Ltd"},"invoices":[],"credit_notes":[],"balance":{"amount":"0","currency":"USD"}}"#;
        let statement = decode(text).expect("the server shape decodes");
        assert_eq!(statement.customer.name, "Ada Ltd");
        assert!(statement.invoices.is_empty());
    }

    #[test]
    fn a_malformed_statement_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
