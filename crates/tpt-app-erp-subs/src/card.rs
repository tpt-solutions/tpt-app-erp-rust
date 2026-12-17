//! Card capture for a subscription's payment method: the logic the screen runs, without the screen.
//!
//! The flow (`docs/payment-gateways.md`):
//! 1. `POST /subs/subscriptions/{id}/payment-method/session` with the gateway name. The answer is the
//!    gateway's client secret and customer ([`parse_session`]).
//! 2. The browser shows the gateway's own card form and collects a token with the client secret. The card
//!    never reaches the app's server ([`CardCollector`] is the seam for that step).
//! 3. `PUT /subs/subscriptions/{id}/payment-method` with the gateway, the token and the customer
//!    ([`save_body`]).
//!
//! The browser step is not built here: it needs the gateway's script loaded in the page, which the page's
//! Content Security Policy does not yet allow. Until then a [`CardCollector`] is the only way a token is
//! produced, and tests use a fake.

use serde::Deserialize;
use serde_json::{json, Value};

/// The gateway's answer to a session request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CardSession {
    pub gateway: String,
    /// Given to the browser only. It is not stored by the app.
    pub client_secret: String,
    #[serde(default)]
    pub customer: Option<String>,
}

/// Where a card capture is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureState {
    /// Nothing started.
    Idle,
    /// The session request is in flight for this gateway.
    Starting { gateway: String },
    /// The session is ready and the browser may collect the card.
    Collecting(CardSession),
    /// The browser gave a token, and the app is saving it.
    Saving,
    /// The gateway's token is on the subscription.
    Saved,
    /// The capture failed. The message is the server's or the browser's, for the user.
    Failed(String),
}

impl CaptureState {
    /// Start a capture with `gateway`. Only from `Idle`, `Saved` or `Failed`; a capture already under way is
    /// not restarted.
    pub fn start(&self, gateway: &str) -> Result<CaptureState, String> {
        match self {
            CaptureState::Idle | CaptureState::Saved | CaptureState::Failed(_) => {
                Ok(CaptureState::Starting {
                    gateway: gateway.to_string(),
                })
            }
            _ => Err("a card capture is already under way".into()),
        }
    }

    /// The session answer arrived. It must be for the gateway that was asked for.
    pub fn session_ready(self, session: CardSession) -> CaptureState {
        match self {
            CaptureState::Starting { gateway } if gateway == session.gateway => {
                CaptureState::Collecting(session)
            }
            CaptureState::Starting { gateway } => CaptureState::Failed(format!(
                "the session was for {} but {gateway} was asked for",
                session.gateway
            )),
            other => other,
        }
    }

    /// The browser gave a token. Only a capture being collected can take one.
    pub fn token_given(self) -> CaptureState {
        match self {
            CaptureState::Collecting(_) => CaptureState::Saving,
            other => other,
        }
    }

    /// The save answered. A failure keeps the reason, so the user can try again.
    pub fn saved(self, result: Result<(), String>) -> CaptureState {
        match (self, result) {
            (CaptureState::Saving, Ok(())) => CaptureState::Saved,
            (CaptureState::Saving, Err(reason)) => CaptureState::Failed(reason),
            (other, _) => other,
        }
    }

    /// A failure of any step, with the message to show.
    pub fn failed(self, reason: impl Into<String>) -> CaptureState {
        CaptureState::Failed(reason.into())
    }
}

/// The body of the session request.
pub fn session_body(gateway: &str) -> Value {
    json!({ "gateway": gateway })
}

/// Read the session answer.
pub fn parse_session(body: &str) -> Result<CardSession, String> {
    serde_json::from_str(body).map_err(|e| format!("the session answer is not readable: {e}"))
}

/// The body of `PUT /subs/subscriptions/{id}/payment-method`, with the token the browser gave. The
/// customer is sent when the session named one, so the gateway can save the card to it.
pub fn save_body(session: &CardSession, token: &str) -> Value {
    let mut body = json!({ "gateway": session.gateway, "token": token });
    if let Some(customer) = &session.customer {
        body["customer"] = json!(customer);
    }
    body
}

/// The browser step. An implementation shows the gateway's card form with the session's client secret and
/// returns the token the gateway gives for the card. A cancelled or refused entry is an error with the
/// message to show.
pub trait CardCollector {
    fn collect(&self, session: &CardSession) -> Result<String, String>;
}

/// Run the browser step and return the token, or the reason it failed. The state moves on accordingly.
pub fn collect_token(
    state: CaptureState,
    collector: &impl CardCollector,
) -> (CaptureState, Option<String>) {
    let CaptureState::Collecting(session) = &state else {
        return (state, None);
    };
    match collector.collect(session) {
        Ok(token) if !token.trim().is_empty() => (state.token_given(), Some(token)),
        Ok(_) => (
            CaptureState::Failed("the gateway gave no card token".into()),
            None,
        ),
        Err(reason) => (CaptureState::Failed(reason), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(gateway: &str) -> CardSession {
        CardSession {
            gateway: gateway.into(),
            client_secret: "seti_1_secret".into(),
            customer: Some("cus_9".into()),
        }
    }

    struct Fake(Result<String, String>);

    impl CardCollector for Fake {
        fn collect(&self, _: &CardSession) -> Result<String, String> {
            self.0.clone()
        }
    }

    #[test]
    fn a_capture_runs_from_session_to_saved() {
        let state = CaptureState::Idle.start("stripe").unwrap();
        let state = state.session_ready(session("stripe"));
        assert!(matches!(state, CaptureState::Collecting(_)));
        let (state, token) = collect_token(state, &Fake(Ok("pm_1".into())));
        assert_eq!(token.as_deref(), Some("pm_1"));
        assert_eq!(state, CaptureState::Saving);
        assert_eq!(state.saved(Ok(())), CaptureState::Saved);
    }

    #[test]
    fn a_capture_cannot_start_twice_and_can_restart_after_a_failure() {
        let starting = CaptureState::Idle.start("stripe").unwrap();
        assert!(starting.start("stripe").is_err());
        let failed = starting.failed("no answer");
        assert!(failed.start("stripe").is_ok());
    }

    #[test]
    fn a_session_for_another_gateway_is_a_failure_not_a_capture() {
        let state = CaptureState::Idle
            .start("stripe")
            .unwrap()
            .session_ready(session("adyen"));
        assert!(matches!(state, CaptureState::Failed(_)));
    }

    #[test]
    fn a_refused_or_cancelled_card_entry_is_a_failure_with_its_message() {
        let state = CaptureState::Idle
            .start("stripe")
            .unwrap()
            .session_ready(session("stripe"));
        let (state, token) = collect_token(state, &Fake(Err("the card was declined".into())));
        assert_eq!(token, None);
        assert_eq!(state, CaptureState::Failed("the card was declined".into()));
    }

    #[test]
    fn an_empty_token_is_not_saved() {
        let state = CaptureState::Idle
            .start("stripe")
            .unwrap()
            .session_ready(session("stripe"));
        let (state, token) = collect_token(state, &Fake(Ok("  ".into())));
        assert_eq!(token, None);
        assert!(matches!(state, CaptureState::Failed(_)));
    }

    #[test]
    fn a_failed_save_keeps_the_reason() {
        let state = CaptureState::Saving.saved(Err("the gateway refused the token".into()));
        assert_eq!(
            state,
            CaptureState::Failed("the gateway refused the token".into())
        );
    }

    #[test]
    fn the_save_body_carries_the_token_and_the_customer_only() {
        let body = save_body(&session("stripe"), "pm_1");
        assert_eq!(body["gateway"], "stripe");
        assert_eq!(body["token"], "pm_1");
        assert_eq!(body["customer"], "cus_9");
        assert!(
            body.get("client_secret").is_none(),
            "the secret is not saved"
        );
    }

    #[test]
    fn the_session_answer_is_read_with_its_secret_and_optional_customer() {
        let parsed =
            parse_session(r#"{"gateway":"stripe","client_secret":"seti_1_secret"}"#).unwrap();
        assert_eq!(parsed.customer, None);
        assert_eq!(parsed.client_secret, "seti_1_secret");
        assert!(parse_session("not json").is_err());
    }
}
