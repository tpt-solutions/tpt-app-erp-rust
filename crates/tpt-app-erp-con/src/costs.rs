//! The daily cost entry for a foreman (`/con/costs/new`): one cost against a cost code on a job, in a single column
//! for a handheld. The amount is checked as money and the date as `YYYY-MM-DD` before anything is sent. The form posts
//! `POST /con/costs`; the server answers with `over_budget` for the job, and the screen says so next to the saved
//! cost. A refusal is shown as the server sends it.

use std::any::Any;
use std::rc::Rc;

use serde_json::{json, Value};
use tpt_app_erp_core::api::Method;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::dates::parse_ymd;
use tpt_app_erp_core::money::check_amount;
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::FOREMAN;

/// The cost form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostDraft {
    pub job: String,
    pub cost_code: String,
    pub amount: String,
    pub date: String,
    pub description: String,
}

/// What the last cost said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum CostMsg {
    /// A form box changed. `field` is `job`, `cost_code`, `amount`, `date` or `description`.
    Typed { field: &'static str, text: String },
    /// Record the cost on the form.
    Send,
}

/// The per-app state of the cost entry screen.
pub struct CostState {
    pub draft: Signal<CostDraft>,
    pub post: Signal<Post>,
}

impl Default for CostState {
    fn default() -> Self {
        Self {
            draft: Signal::new(CostDraft::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The cost entry module at `/con/costs/new`.
pub struct CostEntryModule;

impl Module for CostEntryModule {
    fn id(&self) -> &'static str {
        "con-costs"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/con/costs/new",
            Access::Roles(FOREMAN),
            move |_: &Params| screen(&cost_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<CostMsg>() else {
            return Update::Ignored;
        };
        let st = cost_of(state);
        match message {
            CostMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "job" => draft.job = text.clone(),
                    "cost_code" => draft.cost_code = text.clone(),
                    "amount" => draft.amount = text.clone(),
                    "date" => draft.date = text.clone(),
                    _ => draft.description = text.clone(),
                }
                st.draft.set(draft);
            }
            CostMsg::Send => match cost_request(&st.draft.get()) {
                Ok(body) => send(state, body),
                Err(message) => st.post.set(Post::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The cost entry state of this app.
pub fn cost_of(state: &AppState) -> Rc<CostState> {
    state.module_state::<CostState>()
}

fn send(state: &AppState, body: String) {
    let st = cost_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let draft = st.draft.clone();
    call_server(
        state,
        Method::Post,
        "/con/costs".to_string(),
        Some(body),
        move |result| match result {
            Ok(text) => {
                post.set(Post::Done(saved_text(&text)));
                // Keep the job and the date for the next cost on the same day; clear the rest.
                let mut next = draft.get();
                next.cost_code.clear();
                next.amount.clear();
                next.description.clear();
                draft.set(next);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The message after an accepted cost. The server's `over_budget` is for the whole job, not the cost code.
pub fn saved_text(body: &str) -> String {
    let over = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| value.get("over_budget").and_then(Value::as_bool))
        .unwrap_or(false);
    if over {
        "Recorded the cost. This job is now over its budget.".to_string()
    } else {
        "Recorded the cost.".to_string()
    }
}

/// Check the cost form and build the body. The job and cost code must be filled in, the amount a positive money
/// figure, and the date a real `YYYY-MM-DD` day. The amount goes as the money object the server reads.
pub fn cost_request(draft: &CostDraft) -> Result<String, String> {
    let job = draft.job.trim();
    if job.is_empty() {
        return Err("Enter the job id.".into());
    }
    let cost_code = draft.cost_code.trim();
    if cost_code.is_empty() {
        return Err("Enter the cost code id.".into());
    }
    let amount = check_amount(&draft.amount)
        .map_err(|_| "Enter the amount as a money figure, for example 45.50.".to_string())?;
    if amount.is_zero() || amount.is_sign_negative() {
        return Err("The amount must be more than zero.".into());
    }
    let date = draft.date.trim();
    if parse_ymd(date).is_none() {
        return Err("Enter the date as YYYY-MM-DD.".into());
    }
    Ok(json!({
        "job": job,
        "cost_code": cost_code,
        "amount": { "amount": amount.to_string(), "currency": "USD" },
        "date": date,
        "description": draft.description.trim(),
    })
    .to_string())
}

/// The cost entry screen: one column of fields and a record button, large enough for a handheld.
pub fn screen(st: &CostState) -> UITree<Msg> {
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Record a cost".to_string());
        let fields: [(&'static str, &str, &str); 5] = [
            ("job", "Job id", draft.job.as_str()),
            ("cost_code", "Cost code id", draft.cost_code.as_str()),
            ("amount", "Amount", draft.amount.as_str()),
            ("date", "Date (YYYY-MM-DD)", draft.date.as_str()),
            ("description", "Description", draft.description.as_str()),
        ];
        for (field, label, value) in fields {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(CostMsg::Typed { field, text }));
        }
        let record = c.button("Record cost").on_click(msg(CostMsg::Send));
        if in_flight {
            record.attr("disabled", "disabled");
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

fn msg(message: CostMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(job: &str, code: &str, amount: &str, date: &str) -> CostDraft {
        CostDraft {
            job: job.into(),
            cost_code: code.into(),
            amount: amount.into(),
            date: date.into(),
            description: " pipe fittings ".into(),
        }
    }

    #[test]
    fn a_cost_sends_the_job_code_amount_and_date_with_the_amount_as_money() {
        let body: Value = serde_json::from_str(
            &cost_request(&draft("j1", "c1", "45.50", "2026-12-15")).expect("sent"),
        )
        .unwrap();
        assert_eq!(body["job"], json!("j1"));
        assert_eq!(body["cost_code"], json!("c1"));
        assert_eq!(
            body["amount"],
            json!({ "amount": "45.50", "currency": "USD" })
        );
        assert_eq!(body["date"], json!("2026-12-15"));
        assert_eq!(body["description"], json!("pipe fittings"));
    }

    #[test]
    fn a_cost_without_a_job_a_code_an_amount_or_a_real_date_sends_nothing() {
        assert!(cost_request(&draft("", "c1", "10", "2026-12-15")).is_err());
        assert!(cost_request(&draft("j1", " ", "10", "2026-12-15")).is_err());
        assert!(cost_request(&draft("j1", "c1", "lots", "2026-12-15")).is_err());
        assert!(cost_request(&draft("j1", "c1", "0", "2026-12-15")).is_err());
        assert!(cost_request(&draft("j1", "c1", "10", "2026-02-30")).is_err());
    }

    #[test]
    fn the_saved_message_warns_only_when_the_server_says_the_job_is_over_budget() {
        assert_eq!(
            saved_text(r#"{"cost":{},"over_budget":true}"#),
            "Recorded the cost. This job is now over its budget."
        );
        assert_eq!(
            saved_text(r#"{"cost":{},"over_budget":false}"#),
            "Recorded the cost."
        );
        assert_eq!(saved_text("not json"), "Recorded the cost.");
    }
}
