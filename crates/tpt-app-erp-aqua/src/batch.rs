//! The batch detail (`/aqua/batches/:id`): the batch's stock and weight, and the server-computed performance ratios.
//! The server reads `GET /aqua/batches/{id}` and `GET /aqua/batches/{id}/performance`. A ratio the server cannot yet
//! compute comes back as `null` and is shown as "not yet", with the reason, never as zero. The batch's own edit form is
//! at `/aqua/batches/:id/edit`. The server sends no growth or feed series for a batch, so no chart is drawn here;
//! readings charts are on the unit board.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// One batch, as the server returns it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batch {
    pub id: Value,
    pub species: String,
    #[serde(default)]
    pub stocked_on: Value,
    #[serde(default)]
    pub unit: Value,
    #[serde(default)]
    pub initial_count: Value,
    #[serde(default)]
    pub count: Value,
    #[serde(default)]
    pub mean_weight_g: Value,
    #[serde(default)]
    pub status: Value,
}

/// The performance ratios. Each is `null` until the server can compute it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Performance {
    pub survival: Value,
    pub biomass_kg: Value,
    pub feed_kg: Value,
    pub feed_conversion: Value,
    pub specific_growth_pct_per_day: Value,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BatchMsg {
    /// Load the batch and its performance.
    Load(String),
}

/// The per-app state: the batch last asked for, its record and its performance.
pub struct BatchState {
    pub asked: Signal<String>,
    pub batch: Rc<Report<Batch>>,
    pub performance: Rc<Report<Performance>>,
}

impl Default for BatchState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            batch: Rc::new(Report::default()),
            performance: Rc::new(Report::default()),
        }
    }
}

/// The batch detail module at `/aqua/batches/:id`. Reached from the batch list, so it has no nav link of its own.
pub struct BatchModule;

impl Module for BatchModule {
    fn id(&self) -> &'static str {
        "aqua-batch"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/aqua/batches/:id",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&batch_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BatchMsg>() else {
            return Update::Ignored;
        };
        match message {
            BatchMsg::Load(id) => {
                let st = batch_of(state);
                st.asked.set(id.clone());
                let base = format!("/aqua/batches/{}", percent_encode(id));
                Report::load(&st.batch, state, &base, decode_batch);
                Report::load(&st.performance, state, &format!("{base}/performance"), decode_performance);
            }
        }
        Update::Stay
    }
}

/// The batch detail state of this app.
pub fn batch_of(state: &AppState) -> Rc<BatchState> {
    state.module_state::<BatchState>()
}

/// A ratio as text. `null`, or a value the server did not send, is "not yet" with the reason it is not computed.
pub fn ratio_text(value: &Value, unit: &str, reason: &str) -> String {
    match value {
        Value::Null => format!("not yet ({reason})"),
        other => format!("{}{unit}", plain(other)),
    }
}

/// The batch detail screen for the batch in the route. Nothing is shown under a route for a different batch.
pub fn screen(st: &BatchState, id: &str) -> UITree<Msg> {
    let batch = st.batch.slot.get();
    let performance = st.performance.slot.get();
    let asked = st.asked.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Batch".to_string());
        c.button("Load batch").on_click(msg(BatchMsg::Load(id.clone())));
        match &batch {
            Slot::Ready(record) if asked == id && plain(&record.id) == id => {
                c.heading(3, format!("{}, batch {id}", record.species));
                c.text(format!(
                    "Stocked on {} into unit {}, status {}.",
                    plain(&record.stocked_on),
                    plain(&record.unit),
                    plain(&record.status)
                ));
                c.text(format!(
                    "{} fish alive of {} stocked. Mean weight {} g.",
                    plain(&record.count),
                    plain(&record.initial_count),
                    plain(&record.mean_weight_g)
                ));
                c.heading(3, "Performance".to_string());
                match &performance {
                    Slot::Ready(p) => {
                        c.text(format!("Survival {}.", ratio_text(&p.survival, "", "no stocked count")));
                        c.text(format!("Biomass {}.", ratio_text(&p.biomass_kg, " kg", "no weight yet")));
                        c.text(format!("Feed given {} kg.", plain(&p.feed_kg)));
                        c.text(format!(
                            "Feed conversion {}.",
                            ratio_text(&p.feed_conversion, "", "no weight gain yet")
                        ));
                        c.text(format!(
                            "Specific growth {}.",
                            ratio_text(&p.specific_growth_pct_per_day, " percent a day", "needs a day and a weight gain")
                        ));
                    }
                    Slot::Loading(_) => {
                        c.text("Loading performance…".to_string());
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    Slot::Idle => {}
                }
            }
            Slot::Ready(_) => {}
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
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

fn msg(message: BatchMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_batch(text: &str) -> Result<Batch, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_performance(text: &str) -> Result<Performance, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_ratio_says_it_is_not_yet_with_the_reason() {
        assert_eq!(ratio_text(&Value::Null, "", "no weight gain yet"), "not yet (no weight gain yet)");
        assert_eq!(ratio_text(&serde_json::json!(1.25), " kg", "x"), "1.25 kg");
    }

    #[test]
    fn the_performance_answer_decodes_its_nulls() {
        let text = r#"{"survival":"0.98","biomass_kg":"1500.00","feed_kg":"120","feed_conversion":null,"specific_growth_pct_per_day":null}"#;
        let p = decode_performance(text).expect("the server shape decodes");
        assert_eq!(p.feed_conversion, Value::Null);
        assert_eq!(plain(&p.survival), "0.98");
    }

    #[test]
    fn a_malformed_batch_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_batch("not json"), Err(ApiError::Decode(_))));
    }
}
