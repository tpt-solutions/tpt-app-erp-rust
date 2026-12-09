//! K3: the form submit guard and how server errors reach a form (shared-kit.md).
//!
//! A submit is ignored while another is in flight, so a double click sends one request. The
//! submit is also disabled when the form is not valid. The server's 400, 409 and 422 messages
//! are shown next to the form with the values kept, never by clearing the form.

use crate::api::ApiError;

/// Tracks whether a submit is in flight. Hold one per form.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SubmitGuard {
    in_flight: bool,
}

impl SubmitGuard {
    /// Try to start a submit. Returns `false`, and does nothing, if the form is invalid or a
    /// submit is already in flight.
    pub fn begin(&mut self, valid: bool) -> bool {
        if !valid || self.in_flight {
            return false;
        }
        self.in_flight = true;
        true
    }

    /// The request has resolved, whatever the outcome.
    pub fn finish(&mut self) {
        self.in_flight = false;
    }

    pub fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// Whether the submit control should be disabled.
    pub fn disabled(&self, valid: bool) -> bool {
        self.in_flight || !valid
    }
}

/// The message to show next to a form for a server error, or `None` when the error belongs at
/// page level (for example sign-in or a network failure). The text is the server's where it
/// gives one, so the user sees the same rule the server applied.
pub fn form_message(error: &ApiError) -> Option<String> {
    match error {
        ApiError::BadRequest(_) | ApiError::Invalid(_) | ApiError::PeriodClosed(_) => {
            Some(error.user_message())
        }
        ApiError::VersionChanged => Some(error.user_message()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_submit_is_ignored_while_one_is_in_flight() {
        let mut guard = SubmitGuard::default();
        assert!(guard.begin(true));
        assert!(!guard.begin(true), "double click sends one request");
        assert!(guard.disabled(true));
        guard.finish();
        assert!(guard.begin(true));
    }

    #[test]
    fn an_invalid_form_does_not_start_a_submit() {
        let mut guard = SubmitGuard::default();
        assert!(!guard.begin(false));
        assert!(!guard.in_flight());
        assert!(guard.disabled(false));
    }

    #[test]
    fn server_form_errors_reach_the_form_and_page_errors_do_not() {
        assert_eq!(
            form_message(&ApiError::Invalid("debits do not equal credits".into())).as_deref(),
            Some("debits do not equal credits")
        );
        assert!(form_message(&ApiError::PeriodClosed("period 2026-11 is closed".into())).is_some());
        assert!(form_message(&ApiError::VersionChanged).is_some());
        assert!(form_message(&ApiError::Unauthorized).is_none());
        assert!(form_message(&ApiError::Network).is_none());
    }
}
