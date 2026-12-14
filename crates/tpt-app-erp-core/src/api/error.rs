//! What can go wrong calling the server, and what the user should be shown.

use std::fmt;

use serde::Deserialize;

/// The error model from spec section 5.3. Screens match on these; they never see raw statuses.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApiError {
    /// 401: the token is missing, invalid or expired. Sign out and return to sign-in.
    Unauthorized,
    /// 403: the role does not allow this. Show what role is needed; never retry.
    Forbidden,
    /// 404: the resource does not exist (for example an unknown account).
    NotFound,
    /// 400: the request was malformed. The message is the server's.
    BadRequest(String),
    /// 422: the entry broke a ledger rule. The message names the rule.
    Invalid(String),
    /// 409: the period is closed or locked. The message names the period.
    PeriodClosed(String),
    /// 412: the record changed since the form was opened (kit K7). Reload, then compare the edits.
    VersionChanged,
    /// 500: the server failed. Fixed text only; no backend detail arrives here.
    Internal,
    /// 503: the server is up but this service is not available (for example a plugin is not loaded).
    /// The message is the server's.
    Unavailable(String),
    /// The request never got a response: offline, DNS, server down.
    Network,
    /// The server answered, but the body was not what the client expected.
    Decode(String),
    /// Any other status the client does not handle yet. The code is kept for diagnostics.
    Unexpected(u16),
}

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
}

impl ApiError {
    /// Map an HTTP error response onto the error model. The body is the server's JSON
    /// `{"error": "..."}` when it has one; anything else is ignored.
    pub fn from_response(status: u16, body: &str) -> Self {
        let message = serde_json::from_str::<ErrorBody>(body)
            .map(|b| b.error)
            .unwrap_or_default();
        match status {
            400 => ApiError::BadRequest(message),
            401 => ApiError::Unauthorized,
            403 => ApiError::Forbidden,
            // erp-server answers a missing item with its JSON envelope. Any other 404 comes from
            // the proxy or the static host, which means erp-server was not reached at all.
            404 if serde_json::from_str::<ErrorBody>(body).is_ok() => ApiError::NotFound,
            404 => ApiError::Network,
            409 => ApiError::PeriodClosed(message),
            412 => ApiError::VersionChanged,
            422 => ApiError::Invalid(message),
            500 => ApiError::Internal,
            503 => ApiError::Unavailable(message),
            other => ApiError::Unexpected(other),
        }
    }

    /// Whether the user may retry the same request. Only transient failures qualify, and retries
    /// are always manual (a button), never automatic: no retry storms against a ledger.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            ApiError::Network | ApiError::Internal | ApiError::Unavailable(_)
        )
    }

    /// Whether the session must be cleared and the user sent to sign-in.
    pub fn ends_session(&self) -> bool {
        matches!(self, ApiError::Unauthorized)
    }

    /// Text for the user. Uses the server's message where it has one.
    pub fn user_message(&self) -> String {
        match self {
            ApiError::Unauthorized => "Your session has ended. Sign in again.".into(),
            ApiError::Forbidden => "Your role does not allow this action.".into(),
            ApiError::NotFound => "That item was not found.".into(),
            ApiError::BadRequest(m) | ApiError::Invalid(m) if !m.is_empty() => m.clone(),
            ApiError::BadRequest(_) | ApiError::Invalid(_) => "The request was rejected.".into(),
            ApiError::PeriodClosed(p) if !p.is_empty() => p.clone(),
            ApiError::PeriodClosed(_) => "That period is closed.".into(),
            ApiError::VersionChanged => {
                "This record changed since you opened it. Reload to see the latest version.".into()
            }
            ApiError::Internal => "The server had a problem. Try again.".into(),
            ApiError::Unavailable(m) if !m.is_empty() => m.clone(),
            ApiError::Unavailable(_) => "This service is not available right now.".into(),
            ApiError::Network => "Could not reach the server. Check your connection.".into(),
            ApiError::Decode(_) => "The server sent a response the app could not read.".into(),
            ApiError::Unexpected(code) => format!("Unexpected response from the server ({code})."),
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.user_message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_status_to_its_variant() {
        assert_eq!(ApiError::from_response(401, ""), ApiError::Unauthorized);
        assert_eq!(ApiError::from_response(403, ""), ApiError::Forbidden);
        assert_eq!(
            ApiError::from_response(404, r#"{"error":"no such account"}"#),
            ApiError::NotFound
        );
        assert_eq!(
            ApiError::from_response(500, "secret detail"),
            ApiError::Internal
        );
        assert_eq!(ApiError::from_response(418, ""), ApiError::Unexpected(418));
        let unavailable = ApiError::from_response(503, r#"{"error":"no dispatch plugin loaded"}"#);
        assert_eq!(
            unavailable,
            ApiError::Unavailable("no dispatch plugin loaded".into())
        );
        assert_eq!(unavailable.user_message(), "no dispatch plugin loaded");
        assert!(
            unavailable.is_retryable(),
            "a service that is down may be retried by hand"
        );
    }

    #[test]
    fn carries_the_server_message_for_validation_and_period_errors() {
        let body = r#"{"error":"debits 100.00 do not equal credits 99.00"}"#;
        assert_eq!(
            ApiError::from_response(422, body),
            ApiError::Invalid("debits 100.00 do not equal credits 99.00".into())
        );
        let closed = r#"{"error":"period 2026-11 is closed or locked"}"#;
        assert_eq!(
            ApiError::from_response(409, closed),
            ApiError::PeriodClosed("period 2026-11 is closed or locked".into())
        );
    }

    #[test]
    fn a_404_without_the_server_envelope_means_the_server_was_not_reached() {
        // The static host's page for an unknown path, behind an API base with no server.
        let page = "<html><body>File not found.</body></html>";
        assert_eq!(ApiError::from_response(404, page), ApiError::Network);
        assert_eq!(ApiError::from_response(404, ""), ApiError::Network);
        assert_eq!(
            ApiError::from_response(404, page).user_message(),
            "Could not reach the server. Check your connection."
        );
    }

    #[test]
    fn non_json_error_bodies_still_map() {
        assert_eq!(
            ApiError::from_response(400, "not json"),
            ApiError::BadRequest(String::new())
        );
    }

    #[test]
    fn internal_errors_never_expose_backend_text() {
        let message = ApiError::from_response(500, r#"{"error":"db password=x"}"#).user_message();
        assert!(!message.contains("password"));
    }

    #[test]
    fn only_transient_errors_are_retryable() {
        assert!(ApiError::Network.is_retryable());
        assert!(ApiError::Internal.is_retryable());
        assert!(!ApiError::Forbidden.is_retryable());
        assert!(!ApiError::Invalid("x".into()).is_retryable());
    }

    #[test]
    fn only_unauthorized_ends_the_session() {
        assert!(ApiError::Unauthorized.ends_session());
        assert!(!ApiError::Forbidden.ends_session());
    }
}
