//! The payment screen (`/ap/payments/new`): pay one approved bill. The bill is chosen from the approved bills on a select
//! (`GET /ap/bills`, kept where `status` is `approved`). The amount is checked as money, the date as `YYYY-MM-DD`, and the
//! method must be filled in, all before anything is sent. The form posts `POST /ap/payments` with one allocation, which
//! the server checks against the bill's balance. A refusal is shown as the server sends it. After an accepted payment the
//! bill list reloads, so the paid bill leaves the choice.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::dates::parse_ymd;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::money::check_amount;
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Treasurers pay bills. Mirrors the server's `TREASURER` roles for `ap`.
pub const TREASURER_ROLES: &[&str] = &["treasurer", "admin"];

/// One bill on the choice list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bill {
    pub id: Value,
    pub vendor_ref: String,
    pub status: String,
    #[serde(default)]
    pub total: Value,
}

/// The bill list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bills {
    pub bills: Vec<Bill>,
}

/// The payment form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaymentDraft {
    pub bill: String,
    pub amount: String,
    pub method: String,
    pub date: String,
}

/// What the last payment said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum PaymentMsg {
    /// Load the approved bills.
    Load,
    /// A form box or select changed. `field` is `bill`, `amount`, `method` or `date`.
    Typed { field: &'static str, text: String },
    /// Send the payment on the form.
    Send,
}

/// The per-app state of the payment screen.
pub struct PaymentState {
    pub bills: Rc<Report<Bills>>,
    pub draft: Signal<PaymentDraft>,
    pub post: Signal<Post>,
}

impl Default for PaymentState {
    fn default() -> Self {
        Self {
            bills: Rc::new(Report::default()),
            draft: Signal::new(PaymentDraft::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The payment module at `/ap/payments/new`.
pub struct PaymentModule;

impl Module for PaymentModule {
    fn id(&self) -> &'static str {
        "ap-payments"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/ap/payments/new",
            Access::Roles(TREASURER_ROLES),
            move |_: &Params| screen(&payment_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<PaymentMsg>() else {
            return Update::Ignored;
        };
        let st = payment_of(state);
        match message {
            PaymentMsg::Load => load(state),
            PaymentMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "bill" => draft.bill = text.clone(),
                    "amount" => draft.amount = text.clone(),
                    "method" => draft.method = text.clone(),
                    _ => draft.date = text.clone(),
                }
                st.draft.set(draft);
            }
            PaymentMsg::Send => match payment_request(&st.draft.get()) {
                Ok(body) => send(state, body),
                Err(message) => st.post.set(Post::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The payment state of this app.
pub fn payment_of(state: &AppState) -> Rc<PaymentState> {
    state.module_state::<PaymentState>()
}

fn load(state: &AppState) {
    Report::load(&payment_of(state).bills, state, "/ap/bills", decode);
}

/// Post the payment, then reload the bills so the paid one leaves the choice.
fn send(state: &AppState, body: String) {
    let st = payment_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let done = "Recorded the payment.".to_string();
    call_server(
        state,
        Method::Post,
        "/ap/payments".to_string(),
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(done));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The approved bills a payment may be made against.
pub fn payable(bills: &Bills) -> Vec<&Bill> {
    bills
        .bills
        .iter()
        .filter(|b| b.status == "approved")
        .collect()
}

/// Check the payment form and build the body. The bill must be chosen, the amount a positive money figure, the date a
/// real `YYYY-MM-DD` day, and the method filled in. The amount goes as the money object the server reads.
pub fn payment_request(draft: &PaymentDraft) -> Result<String, String> {
    let bill = draft.bill.trim();
    if bill.is_empty() {
        return Err("Choose the bill to pay.".into());
    }
    let amount = check_amount(&draft.amount).map_err(|_| {
        "Enter the amount to pay as a money figure, for example 480.00.".to_string()
    })?;
    if amount.is_zero() || amount.is_sign_negative() {
        return Err("The amount to pay must be more than zero.".into());
    }
    let method = draft.method.trim();
    if method.is_empty() {
        return Err("Enter the payment method, as the server names it.".into());
    }
    let date = draft.date.trim();
    if parse_ymd(date).is_none() {
        return Err("Enter the payment date as YYYY-MM-DD.".into());
    }
    Ok(json!({
        "allocations": [{
            "bill": bill,
            "amount": { "amount": amount.to_string(), "currency": "USD" },
        }],
        "method": method,
        "date": date,
    })
    .to_string())
}

/// The payment screen body: the bill choice, the amount, the method and the date.
pub fn screen(st: &PaymentState) -> UITree<Msg> {
    let bills = st.bills.slot.get();
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Pay a bill".to_string());
        c.button("Load approved bills")
            .on_click(msg(PaymentMsg::Load));
        match &bills {
            Slot::Ready(list) => {
                let choices = payable(list);
                if choices.is_empty() {
                    c.text("No approved bills are waiting to be paid.".to_string());
                } else {
                    let options = std::iter::once(("".to_string(), "Choose a bill".to_string()))
                        .chain(choices.iter().map(|b| {
                            (
                                plain(&b.id),
                                format!("{} ({})", b.vendor_ref, crate::bill::total_text(&b.total)),
                            )
                        }));
                    c.select(options, draft.bill.clone())
                        .aria("label", "Bill to pay")
                        .on_input(|text| {
                            msg(PaymentMsg::Typed {
                                field: "bill",
                                text,
                            })
                        });
                }
            }
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        let fields: [(&'static str, &str, &str); 3] = [
            ("amount", "Amount to pay", draft.amount.as_str()),
            (
                "method",
                "Method (as the server names it)",
                draft.method.as_str(),
            ),
            ("date", "Payment date (YYYY-MM-DD)", draft.date.as_str()),
        ];
        for (field, label, value) in fields {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(PaymentMsg::Typed { field, text }));
        }
        let pay = c.button("Record payment").on_click(msg(PaymentMsg::Send));
        if in_flight {
            pay.attr("disabled", "disabled");
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(text) => {
                c.with(ui::live_text(&text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: PaymentMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Bills, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(bill: &str, amount: &str, method: &str, date: &str) -> PaymentDraft {
        PaymentDraft {
            bill: bill.into(),
            amount: amount.into(),
            method: method.into(),
            date: date.into(),
        }
    }

    #[test]
    fn a_payment_sends_one_allocation_with_the_amount_as_money() {
        let body: Value = serde_json::from_str(
            &payment_request(&draft("b1", "480.00", "bank_transfer", "2026-12-15")).expect("sent"),
        )
        .unwrap();
        assert_eq!(body["allocations"][0]["bill"], json!("b1"));
        assert_eq!(
            body["allocations"][0]["amount"],
            json!({ "amount": "480.00", "currency": "USD" })
        );
        assert_eq!(body["method"], json!("bank_transfer"));
        assert_eq!(body["date"], json!("2026-12-15"));
    }

    #[test]
    fn a_payment_without_a_bill_an_amount_a_method_or_a_real_date_sends_nothing() {
        assert!(payment_request(&draft("", "10", "cash", "2026-12-15")).is_err());
        assert!(payment_request(&draft("b1", "lots", "cash", "2026-12-15")).is_err());
        assert!(payment_request(&draft("b1", "0", "cash", "2026-12-15")).is_err());
        assert!(payment_request(&draft("b1", "10", " ", "2026-12-15")).is_err());
        assert!(payment_request(&draft("b1", "10", "cash", "2026-02-30")).is_err());
    }

    #[test]
    fn only_approved_bills_are_offered_for_payment() {
        let text = r#"{"bills":[
            {"id":"b1","vendor":"v1","vendor_ref":"INV-1","status":"approved","total":{"amount":"10","currency":"USD"}},
            {"id":"b2","vendor":"v1","vendor_ref":"INV-2","status":"pending_approval","total":{"amount":"20","currency":"USD"}},
            {"id":"b3","vendor":"v2","vendor_ref":"INV-3","status":"paid","total":{"amount":"30","currency":"USD"}}
        ]}"#;
        let list = decode(text).expect("the server shape decodes");
        let offered: Vec<&str> = payable(&list)
            .iter()
            .map(|b| b.vendor_ref.as_str())
            .collect();
        assert_eq!(offered, vec!["INV-1"]);
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
