//! The batch readings chart (`/brew/batches/:id/chart`): gravity, pH and temperature of one batch over its readings.
//!
//! Read only. The server reads `GET /brew/batches/{id}`, whose readings carry no timestamp, so each chart runs along the
//! readings in the order they were taken: the first reading is 1 and the next is 2. A reading missing a value is left out
//! of that chart only. Each chart is drawn with its table of values in the widget's summary.

use std::any::Any;
use std::rc::Rc;

use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_widgets::series::{self, Point, Series};
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::board::decimal_of;
use crate::trace::{plain, TRACE_ROLES};

/// The charts on the screen: the reading's field, and the label the chart shows.
pub const CHARTS: &[(&str, &str)] = &[
    ("gravity", "Gravity"),
    ("ph", "pH"),
    ("temperature", "Temperature"),
];

/// One reading, as the server sends it. Each value is read as the server writes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Reading {
    #[serde(default)]
    pub gravity: Value,
    #[serde(default)]
    pub ph: Value,
    #[serde(default)]
    pub temperature: Value,
}

/// The batch, as the chart needs it: its id and its readings.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batch {
    pub id: Value,
    #[serde(default)]
    pub readings: Vec<Reading>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BatchChartMsg {
    /// Load the batch of this id.
    Load(String),
}

/// The per-app state of the batch chart screen.
pub type BatchChartState = Report<Batch>;

/// The batch readings chart module at `/brew/batches/:id/chart`. Reached from a batch, so it has no nav link of its own.
pub struct BatchChartModule;

impl Module for BatchChartModule {
    fn id(&self) -> &'static str {
        "brew-batch-chart"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/brew/batches/:id/chart",
            Access::Roles(TRACE_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&batch_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BatchChartMsg>() else {
            return Update::Ignored;
        };
        match message {
            BatchChartMsg::Load(id) => {
                Report::load(
                    &batch_of(state),
                    state,
                    &format!("/brew/batches/{}", percent_encode(id)),
                    decode,
                );
            }
        }
        Update::Stay
    }
}

/// The batch chart state of this app.
pub fn batch_of(state: &AppState) -> Rc<BatchChartState> {
    state.module_state::<BatchChartState>()
}

/// The points of one field, in reading order. A reading with no readable value is left out.
pub fn points_of(readings: &[Reading], field: &str) -> Vec<Point> {
    readings
        .iter()
        .enumerate()
        .filter_map(|(index, reading)| {
            let value: Option<Decimal> = match field {
                "ph" => decimal_of(&reading.ph),
                "temperature" => decimal_of(&reading.temperature),
                _ => decimal_of(&reading.gravity),
            };
            Some(Point {
                x: index as i64 + 1,
                y: value?,
            })
        })
        .collect()
}

/// The series of one field, or the reason there is none to draw.
pub fn series_for(readings: &[Reading], field: &str, label: &str) -> Result<Series, String> {
    let points = points_of(readings, field);
    if points.is_empty() {
        return Err(format!("No {label} readings to chart for this batch."));
    }
    Series::new(label, points)
}

/// The batch chart screen for the batch in the route. The chart is shown only when the loaded batch is the one in the
/// route, so a late answer for another batch is not shown here.
pub fn screen(state: &BatchChartState, id: &str) -> UITree<Msg> {
    let slot = state.slot.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Batch readings".to_string());
        c.text("Each reading in the order it was taken.".to_string());
        c.button("Load readings")
            .on_click(msg(BatchChartMsg::Load(id.clone())));
        match &slot {
            Slot::Ready(batch) if plain(&batch.id) == id => {
                if batch.readings.is_empty() {
                    c.text("No readings yet.".to_string());
                }
                for (field, label) in CHARTS {
                    c.heading(3, label.to_string());
                    match series_for(&batch.readings, field, label) {
                        Ok(series) => {
                            c.with(series::chart::<Msg>(&series, 480, 200));
                        }
                        Err(message) => {
                            c.text(message);
                        }
                    }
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

fn msg(message: BatchChartMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Batch, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(gravity: &str, ph: &str, temperature: &str) -> Reading {
        Reading {
            gravity: Value::String(gravity.into()),
            ph: Value::String(ph.into()),
            temperature: Value::String(temperature.into()),
        }
    }

    #[test]
    fn points_run_in_reading_order_from_one() {
        let readings = vec![reading("1.050", "5.2", "18"), reading("1.040", "5.1", "18")];
        let points = points_of(&readings, "gravity");
        assert_eq!(points.iter().map(|p| p.x).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(points[1].y.to_string(), "1.040");
    }

    #[test]
    fn a_missing_value_is_left_out_of_its_chart_only() {
        let mut readings = vec![reading("1.050", "5.2", "18"), reading("1.040", "5.1", "18")];
        readings[0].ph = Value::Null;
        assert_eq!(points_of(&readings, "ph").len(), 1);
        assert_eq!(points_of(&readings, "gravity").len(), 2);
    }

    #[test]
    fn a_chart_with_no_points_says_so() {
        let err = series_for(&[], "gravity", "Gravity").unwrap_err();
        assert_eq!(err, "No Gravity readings to chart for this batch.");
    }

    #[test]
    fn a_malformed_batch_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("nope"), Err(ApiError::Decode(_))));
    }
}
