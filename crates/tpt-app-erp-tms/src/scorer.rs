//! The stop scorer (tms, docs/domains/tms.md section 5): a form that scores one stop with the dispatch
//! plugin, by posting `{stop, weight}` to `POST /tms/dispatch/score`. The server computes the score; this
//! module checks that the two fields are filled in and shows the reply.

use std::any::Any;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{
    now_unix, Access, AppState, Module, Msg, NavLink, Params, Screen, Update,
};
use tpt_app_erp_core::config;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may score a stop. Mirrors the server's `require_principal` on `/tms/dispatch/score`.
pub const SCORE_ROLES: &[&str] = &["dispatcher", "admin"];

/// The server's reply to a score (`{stop, score, plugin_loaded}`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Score {
    pub stop: String,
    pub score: i64,
    pub plugin_loaded: bool,
}

/// The body the form sends.
#[derive(Serialize)]
struct ScoreBody<'a> {
    stop: &'a str,
    weight: i64,
}

/// The state of the scorer form.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Scoring,
    Ready(Score),
    Failed(ApiError),
}

/// The per-app state of the scorer.
pub struct ScorerState {
    pub stop: Signal<String>,
    pub weight: Signal<String>,
    pub result: Signal<Slot>,
}

impl Default for ScorerState {
    fn default() -> Self {
        Self {
            stop: Signal::new(String::new()),
            weight: Signal::new(String::new()),
            result: Signal::new(Slot::Idle),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ScorerMsg {
    Stop(String),
    Weight(String),
    /// Check the fields and score the stop.
    Submit,
}

/// The stop scorer: a form at `/tms/score`.
pub struct ScorerModule;

impl Module for ScorerModule {
    fn id(&self) -> &'static str {
        "tms-scorer"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Stop scorer",
            "/tms/score",
            Access::Roles(SCORE_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/tms/score",
            Access::Roles(SCORE_ROLES),
            move |_: &Params| screen(&scorer_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ScorerMsg>() else {
            return Update::Ignored;
        };
        let scorer = scorer_of(state);
        match message {
            ScorerMsg::Stop(value) => scorer.stop.set(value.clone()),
            ScorerMsg::Weight(value) => scorer.weight.set(value.clone()),
            ScorerMsg::Submit => submit(state, &scorer),
        }
        Update::Stay
    }
}

/// The scorer state of this app.
pub fn scorer_of(state: &AppState) -> Rc<ScorerState> {
    state.module_state::<ScorerState>()
}

/// Check the two fields, then post them. A field that is not filled in is refused here, without a
/// request; the server checks the same things again.
pub fn submit(state: &AppState, scorer: &Rc<ScorerState>) {
    let stop = scorer.stop.get().trim().to_string();
    if stop.is_empty() {
        scorer.result.set(Slot::Failed(ApiError::BadRequest(
            "Enter a stop id.".into(),
        )));
        return;
    }
    let Ok(weight) = scorer.weight.get().trim().parse::<i64>() else {
        scorer.result.set(Slot::Failed(ApiError::BadRequest(
            "Weight must be a whole number.".into(),
        )));
        return;
    };
    scorer.result.set(Slot::Scoring);
    let body = serde_json::to_string(&ScoreBody {
        stop: &stop,
        weight,
    })
    .unwrap_or_default();
    let result = scorer.result.clone();
    request(
        state,
        Method::Post,
        "/tms/dispatch/score".into(),
        Some(body),
        move |outcome| {
            result.set(match outcome.and_then(|text| decode(&text)) {
                Ok(score) => Slot::Ready(score),
                Err(error) => Slot::Failed(error),
            });
        },
    );
}

/// The scorer screen: a stop id, a weight, the submit button, and the reply.
pub fn screen(scorer: &ScorerState) -> UITree<Msg> {
    let slot = scorer.result.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Stop scorer".to_string());
        c.text("Stop id".to_string());
        c.input(scorer.stop.get())
            .aria("label", "Stop id")
            .on_input(|v| msg(ScorerMsg::Stop(v)));
        c.text("Weight (whole number, for example metres)".to_string());
        c.input(scorer.weight.get())
            .aria("label", "Weight")
            .on_input(|v| msg(ScorerMsg::Weight(v)));
        c.button("Score stop").on_click(msg(ScorerMsg::Submit));
        match &slot {
            Slot::Idle => {}
            Slot::Scoring => {
                c.text("Scoring…".to_string());
            }
            Slot::Ready(score) => {
                c.text(format!("Stop {} scores {}.", score.stop, score.score));
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

fn msg(message: ScorerMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Score, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn request(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    done: impl FnOnce(Result<String, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api.call_session(&session, now, method, &path, body).await;
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_score_decodes_the_server_shape() {
        let score = decode(r#"{"stop":"s1","score":42,"plugin_loaded":true}"#).expect("decodes");
        assert_eq!(score.score, 42);
        assert!(score.plugin_loaded);
    }

    #[test]
    fn a_malformed_score_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
