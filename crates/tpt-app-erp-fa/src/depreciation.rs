//! The depreciation run screen (`/fa/depreciation`): run one period's depreciation for every asset in service.
//! The server takes `POST /fa/depreciation-runs` with `{period}` (`YYYY-MM`), depreciates each due asset and posts the
//! journal. One run per period: a second for the same period is refused with 409, and that text is shown as sent.
//! The screen checks the period is a real month before it sends anything. The server has no list of runs, so the
//! screen shows only the last answer.

use std::any::Any;
use std::rc::Rc;

use serde_json::json;
use tpt_app_erp_core::api::Method;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may run depreciation. Mirrors the server's `ACCOUNTANT_ROLES` for `fa`.
pub const ACCOUNTANT_ROLES: &[&str] = &["accountant", "admin"];

/// What the last run said.
#[derive(Clone, Debug, PartialEq)]
pub enum RunPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum DepreciationMsg {
    /// The period box changed.
    Typed(String),
    /// Run the depreciation for the period in the box.
    Run,
}

/// The per-app state of the run screen.
pub struct DepreciationState {
    pub period: Signal<String>,
    pub post: Signal<RunPost>,
}

impl Default for DepreciationState {
    fn default() -> Self {
        Self {
            period: Signal::new(String::new()),
            post: Signal::new(RunPost::Idle),
        }
    }
}

/// The depreciation run module at `/fa/depreciation`.
pub struct DepreciationModule;

impl Module for DepreciationModule {
    fn id(&self) -> &'static str {
        "fa-depreciation"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fa/depreciation",
            Access::Roles(ACCOUNTANT_ROLES),
            move |_: &Params| screen(&depreciation_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<DepreciationMsg>() else {
            return Update::Ignored;
        };
        let st = depreciation_of(state);
        match message {
            DepreciationMsg::Typed(text) => st.period.set(text.clone()),
            DepreciationMsg::Run => match run_request(&st.period.get()) {
                Ok(body) => run(state, body),
                Err(message) => st.post.set(RunPost::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The depreciation state of this app.
pub fn depreciation_of(state: &AppState) -> Rc<DepreciationState> {
    state.module_state::<DepreciationState>()
}

fn run(state: &AppState, body: String) {
    let st = depreciation_of(state);
    st.post.set(RunPost::InFlight);
    let post = st.post.clone();
    let period = st.period.get().trim().to_string();
    call_server(
        state,
        Method::Post,
        "/fa/depreciation-runs".to_string(),
        Some(body),
        move |result| match result {
            Ok(_) => post.set(RunPost::Done(format!("Ran depreciation for {period}."))),
            Err(error) => post.set(RunPost::Failed(error.user_message())),
        },
    );
}

/// Check the period is `YYYY-MM` for a real month and build the body. The check is the server's: a year in four digits
/// and a month from 01 to 12.
pub fn run_request(period: &str) -> Result<String, String> {
    let period = period.trim();
    let bytes = period.as_bytes();
    let shaped = bytes.len() == 7
        && bytes[4] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..].iter().all(u8::is_ascii_digit);
    let month: u32 = if shaped {
        period[5..].parse().unwrap_or(0)
    } else {
        0
    };
    if !shaped || !(1..=12).contains(&month) {
        return Err("Enter the period as YYYY-MM, for example 2026-12.".into());
    }
    Ok(json!({ "period": period }).to_string())
}

/// The run screen body: the period box, the run button and the last answer.
pub fn screen(st: &DepreciationState) -> UITree<Msg> {
    let period = st.period.get();
    let post = st.post.get();
    let in_flight = matches!(post, RunPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Depreciation run".to_string());
        c.text("Depreciate every asset in service for one month. A month can be run once; a second run for it is refused.".to_string());
        c.input(period)
            .aria("label", "Period (YYYY-MM)")
            .on_input(|text| msg(DepreciationMsg::Typed(text)));
        let run = c
            .button("Run depreciation")
            .on_click(msg(DepreciationMsg::Run));
        if in_flight {
            run.attr("disabled", "disabled");
        }
        match post {
            RunPost::Idle | RunPost::InFlight => {}
            RunPost::Done(text) => {
                c.with(ui::live_text(&text));
            }
            RunPost::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

fn msg(message: DepreciationMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_is_a_year_and_a_month_and_nothing_else() {
        assert_eq!(run_request("2026-12").unwrap(), r#"{"period":"2026-12"}"#);
        assert_eq!(run_request(" 2026-01 ").unwrap(), r#"{"period":"2026-01"}"#);
        for bad in [
            "2026-13",
            "2026-00",
            "2026-1",
            "26-12",
            "2026/12",
            "",
            "2026-12-01",
        ] {
            assert!(run_request(bad).is_err(), "{bad} should be refused");
        }
    }
}
