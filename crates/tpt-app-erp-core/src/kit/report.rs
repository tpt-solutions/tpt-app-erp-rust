//! A read-only report: one `GET` whose answer is shown as it arrived, with a load that a newer load can
//! overtake. The report modules (ageing, metrics, arrears, backlog and the rest) each hold one of these,
//! so the request, the staleness check and the states live in one place.
//!
//! The answer is decoded by the module that owns the report. This type only carries the state.

use std::cell::Cell;
use std::rc::Rc;

use crate::api::diagnostics::record_failure;
use crate::api::{spawn, ApiClient, ApiError, Method};
use crate::app::{now_unix, AppState};
use crate::config;
use tpt_appfront::prelude::Signal;

/// The state of one report on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot<T> {
    Idle,
    Loading(u64),
    Ready(T),
    Failed(ApiError),
}

/// One report. Holds what is on screen and the generation of the latest load.
pub struct Report<T> {
    pub slot: Signal<Slot<T>>,
    generation: Cell<u64>,
}

impl<T: Clone + 'static> Default for Report<T> {
    fn default() -> Self {
        Self {
            slot: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

impl<T: Clone + 'static> Report<T> {
    /// Load the report from `path` and decode the answer with `decode`. A load that finishes after a
    /// newer load has started is dropped, so the screen shows the latest request.
    pub fn load(
        this: &Rc<Self>,
        state: &AppState,
        path: &str,
        decode: fn(&str) -> Result<T, ApiError>,
    ) {
        let generation = this.generation.get() + 1;
        this.generation.set(generation);
        this.slot.set(Slot::Loading(generation));
        let held = Rc::clone(this);
        request(state, path.to_string(), move |result| {
            let outcome = result.and_then(|text| decode(&text));
            if held.generation.get() != generation {
                return;
            }
            held.slot.set(match outcome {
                Ok(value) => Slot::Ready(value),
                Err(error) => Slot::Failed(error),
            });
        });
    }

    /// Show a failure without a request, for a load that was refused before it was sent (a bad input).
    /// Like a load, it overtakes any load still in flight.
    pub fn fail(&self, error: ApiError) {
        self.generation.set(self.generation.get() + 1);
        self.slot.set(Slot::Failed(error));
    }

    /// The value on screen, or `None` while loading, after a failure, or before any load.
    pub fn ready(&self) -> Option<T> {
        match self.slot.get() {
            Slot::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// Send one `GET` as the signed-in session and pass the answer text to `done`.
fn request(state: &AppState, path: String, done: impl FnOnce(Result<String, ApiError>) + 'static) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api
            .call_session(&session, now, Method::Get, &path, None)
            .await;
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
    fn a_new_report_is_idle_and_has_no_value() {
        let report: Report<u32> = Report::default();
        assert_eq!(report.slot.get(), Slot::Idle);
        assert_eq!(report.ready(), None);
    }
}
