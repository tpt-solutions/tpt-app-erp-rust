//! The billing screen (`/subs/billing`): start a billing run, or load a run by its id, and see the invoices it raised
//! and the subscriptions it could not bill with their reasons. The server reads `POST /subs/invoicing-runs` (answers
//! 202 with the run id) and `GET /subs/invoicing-runs/{id}`. Billing admins and admins only.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may run and read billing. Mirrors the server's `INVOICING_ROLES` for `subs`.
pub const INVOICING_ROLES: &[&str] = &["invoicing_admin", "admin"];

/// A subscription the run could not bill.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Failure {
    pub subscription: Value,
    pub reason: String,
}

/// An invoice request the run raised.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Invoice {
    pub subscription: Value,
    pub amount: Value,
    pub period_start: Value,
    pub period_end: Value,
}

/// One billing run's result.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Run {
    pub id: Value,
    pub as_of: Value,
    pub status: String,
    pub invoices_created: u64,
    pub failures: Vec<Failure>,
    pub invoices: Vec<Invoice>,
}

/// What the last start or load said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BillingMsg {
    /// The run id typed in the box.
    Id(String),
    /// Start a billing run as of today, then show its result.
    Start,
    /// Load the run whose id is typed in the box.
    Load,
}

/// The per-app state of the billing screen.
pub struct BillingState {
    pub id: Signal<String>,
    pub run: Rc<Report<Run>>,
    pub post: Signal<Post>,
}

impl Default for BillingState {
    fn default() -> Self {
        Self {
            id: Signal::new(String::new()),
            run: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The billing module at `/subs/billing`.
pub struct BillingModule;

impl Module for BillingModule {
    fn id(&self) -> &'static str {
        "subs-billing"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Billing",
            "/subs/billing",
            Access::Roles(INVOICING_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/subs/billing",
            Access::Roles(INVOICING_ROLES),
            move |_: &Params| screen(&billing_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BillingMsg>() else {
            return Update::Ignored;
        };
        let st = billing_of(state);
        match message {
            BillingMsg::Id(text) => st.id.set(text.clone()),
            BillingMsg::Start => start(state),
            BillingMsg::Load => {
                let id = st.id.get().trim().to_string();
                if id.is_empty() {
                    st.post
                        .set(Post::Failed("Enter the billing run id.".into()));
                } else {
                    st.post.set(Post::Idle);
                    load_run(state, &id);
                }
            }
        }
        Update::Stay
    }
}

/// The billing state of this app.
pub fn billing_of(state: &AppState) -> Rc<BillingState> {
    state.module_state::<BillingState>()
}

fn load_run(state: &AppState, id: &str) {
    Report::load(
        &billing_of(state).run,
        state,
        &format!("/subs/invoicing-runs/{}", percent_encode(id)),
        decode,
    );
}

/// Start a run, then load its result. The result loads only when the server accepts the run and names its id.
fn start(state: &AppState) {
    let st = billing_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let loader = state.clone();
    call_server(
        state,
        Method::Post,
        "/subs/invoicing-runs".into(),
        None,
        move |result| match result {
            Ok(text) => match serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("id").map(plain))
            {
                Some(id) if !id.is_empty() => {
                    post.set(Post::Idle);
                    load_run(&loader, &id);
                }
                _ => post.set(Post::Failed("The server did not name the run.".into())),
            },
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The billing screen body.
pub fn screen(st: &BillingState) -> UITree<Msg> {
    let slot = st.run.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    let typed = st.id.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Billing".to_string());
        c.text("Start a billing run for today, or load an earlier run by its id.".to_string());
        let start = c
            .button("Start billing run")
            .on_click(msg(BillingMsg::Start));
        if in_flight {
            start.attr("disabled", "disabled");
        }
        c.input(typed)
            .aria("label", "Billing run id")
            .on_input(|v| msg(BillingMsg::Id(v)));
        c.button("Load run").on_click(msg(BillingMsg::Load));
        match &slot {
            Slot::Ready(run) => {
                c.text(format!(
                    "Run {} as of {}: {} invoices raised, {} could not be billed ({}).",
                    plain(&run.id),
                    plain(&run.as_of),
                    run.invoices_created,
                    run.failures.len(),
                    run.status
                ));
                if !run.invoices.is_empty() {
                    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                        t.heading(3, "Invoices".to_string());
                        t.data_grid(
                            ["Subscription", "Amount", "Period start", "Period end"],
                            run.invoices.iter().map(|i| {
                                [
                                    plain(&i.subscription),
                                    money_text(&i.amount),
                                    plain(&i.period_start),
                                    plain(&i.period_end),
                                ]
                            }),
                        );
                    }))
                    .class("table-scroll");
                }
                if !run.failures.is_empty() {
                    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                        t.heading(3, "Not billed".to_string());
                        t.data_grid(
                            ["Subscription", "Reason"],
                            run.failures
                                .iter()
                                .map(|f| [plain(&f.subscription), f.reason.clone()]),
                        );
                    }))
                    .class("table-scroll");
                }
            }
            Slot::Loading(_) => {
                c.text("Loading the run…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        if let Post::Failed(text) = post {
            c.with(ui::alert(&text));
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

fn msg(message: BillingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Run, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_decodes_its_invoices_and_failures() {
        let text = r#"{"id":"r1","as_of":"2026-12-15","status":"done","invoices_created":1,
            "failures":[{"subscription":"s2","reason":"no payment method"}],
            "invoices":[{"subscription":"s1","amount":{"amount":"40","currency":"USD"},"period_start":"2026-12-01","period_end":"2026-12-31"}]}"#;
        let run = decode(text).expect("the server shape decodes");
        assert_eq!(run.invoices_created, 1);
        assert_eq!(run.failures[0].reason, "no payment method");
        assert_eq!(money_text(&run.invoices[0].amount), "40.00 USD");
    }

    #[test]
    fn a_malformed_run_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
