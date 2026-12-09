//! K6: a status badge and the actions the user may take next (shared-kit.md).
//!
//! The next states come from the server when it sends them. Until then the module's copy of the
//! transition table is used, and it is advisory: the server returns 409 on an illegal jump. The
//! badge names the state in text, so colour is never the only signal (spec 8.3).

/// A state machine as a transition table: `(from, to)` pairs the module knows about.
#[derive(Debug, Clone, Copy)]
pub struct StateMachine {
    pub transitions: &'static [(&'static str, &'static str)],
}

impl StateMachine {
    pub const fn new(transitions: &'static [(&'static str, &'static str)]) -> Self {
        Self { transitions }
    }

    /// The states the table allows next from `from`, in table order.
    pub fn allowed_from(&self, from: &str) -> Vec<&'static str> {
        self.transitions
            .iter()
            .filter(|(f, _)| *f == from)
            .map(|(_, to)| *to)
            .collect()
    }

    /// The next states to offer: the server's list when it sent one (an empty list is a real
    /// answer: nothing is allowed), otherwise the module's table.
    pub fn next_states(&self, from: &str, server: Option<&[String]>) -> Vec<String> {
        match server {
            Some(states) => states.to_vec(),
            None => self
                .allowed_from(from)
                .into_iter()
                .map(str::to_string)
                .collect(),
        }
    }
}

/// The badge text for a state: `Status: posted`. The state is written out, not shown as a colour.
pub fn badge_text(state: &str) -> String {
    format!("Status: {state}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDER: StateMachine = StateMachine::new(&[
        ("draft", "submitted"),
        ("submitted", "approved"),
        ("submitted", "rejected"),
    ]);

    #[test]
    fn the_table_gives_the_next_states_in_order() {
        assert_eq!(
            ORDER.allowed_from("submitted"),
            vec!["approved", "rejected"]
        );
        assert!(ORDER.allowed_from("approved").is_empty());
    }

    #[test]
    fn the_server_list_wins_over_the_table_and_may_be_empty() {
        let server = vec!["approved".to_string()];
        assert_eq!(
            ORDER.next_states("submitted", Some(&server)),
            vec!["approved"]
        );
        assert!(ORDER.next_states("submitted", Some(&[])).is_empty());
        assert_eq!(
            ORDER.next_states("draft", None),
            vec!["submitted".to_string()]
        );
    }

    #[test]
    fn the_badge_names_the_state_in_text() {
        assert_eq!(badge_text("posted"), "Status: posted");
    }
}
