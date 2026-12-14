//! The unit board (`/aqua/units`): each unit with its newest alarm events, and a chart of one metric's readings over time.
//!
//! The server reads `GET /aqua/units` and `GET /aqua/alarm-events`. A unit's readings come from
//! `GET /aqua/units/{id}/readings`, read when the user asks for a metric, so the board never polls. Sensors send
//! readings over MQTT; the app only reads them. The chart is a K14 time series, shown with its table.

use std::any::Any;
use std::rc::Rc;

use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::dates::parse_ymd;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_widgets::series::{self, Point, Series};
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// The metrics a sensor reports, as the server names them, with the label the board shows.
pub const METRICS: &[(&str, &str)] = &[
    ("Temperature", "Temperature"),
    ("Oxygen", "Oxygen"),
    ("Ph", "pH"),
];

/// One unit on the board.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Unit {
    pub id: Value,
    pub name: String,
    pub kind: Value,
    pub volume_m3: Value,
}

/// The unit list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Units {
    pub units: Vec<Unit>,
}

/// One alarm event: a reading that broke a rule.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AlarmEvent {
    pub unit: Value,
    pub metric: Value,
    pub value: Value,
    pub at: String,
}

/// The alarm events answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AlarmEvents {
    pub events: Vec<AlarmEvent>,
}

/// One reading of a unit. Each sensor sends all three metrics with the time it was taken.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Reading {
    pub at: String,
    pub temperature: Decimal,
    pub oxygen: Decimal,
    pub ph: Decimal,
}

/// The readings answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Readings {
    pub readings: Vec<Reading>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BoardMsg {
    /// Load the units and the alarm events.
    Load,
    /// Load the readings of one unit and chart one metric of them.
    Show { unit: String, metric: String },
}

/// The per-app state of the unit board.
pub struct BoardState {
    pub units: Rc<Report<Units>>,
    pub events: Rc<Report<AlarmEvents>>,
    pub readings: Rc<Report<Readings>>,
    /// The unit and metric whose readings were asked for, so a late answer is not shown under another chart.
    pub asked: Signal<(String, String)>,
}

impl Default for BoardState {
    fn default() -> Self {
        Self {
            units: Rc::new(Report::default()),
            events: Rc::new(Report::default()),
            readings: Rc::new(Report::default()),
            asked: Signal::new((String::new(), String::new())),
        }
    }
}

/// The unit board module at `/aqua/units`.
pub struct BoardModule;

impl Module for BoardModule {
    fn id(&self) -> &'static str {
        "aqua-board"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/aqua/units",
            Access::SignedIn,
            move |_: &Params| screen(&board_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BoardMsg>() else {
            return Update::Ignored;
        };
        let st = board_of(state);
        match message {
            BoardMsg::Load => {
                Report::load(&st.units, state, "/aqua/units", decode_units);
                Report::load(&st.events, state, "/aqua/alarm-events", decode_events);
            }
            BoardMsg::Show { unit, metric } => {
                st.asked.set((unit.clone(), metric.clone()));
                let path = format!("/aqua/units/{}/readings", percent_encode(unit));
                Report::load(&st.readings, state, &path, decode_readings);
            }
        }
        Update::Stay
    }
}

/// The unit board state of this app.
pub fn board_of(state: &AppState) -> Rc<BoardState> {
    state.module_state::<BoardState>()
}

/// The epoch second of a server timestamp such as `2026-12-15T03:00:00Z`. Anything that does not read as one is `None`.
pub fn instant_of(text: &str) -> Option<i64> {
    let day = parse_ymd(text.get(0..10)?)?;
    let bytes = text.as_bytes();
    if bytes.get(10) != Some(&b'T') || bytes.get(13) != Some(&b':') || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let hour: i64 = text.get(11..13)?.parse().ok()?;
    let minute: i64 = text.get(14..16)?.parse().ok()?;
    let second: i64 = text.get(17..19)?.parse().ok()?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(day * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// The points of one metric in time order. A reading with no readable time is left out, and when two readings share a
/// time the later one in the list is kept, so the series runs strictly left to right.
pub fn points_of(readings: &[Reading], metric: &str) -> Vec<Point> {
    let mut points: Vec<Point> = readings
        .iter()
        .filter_map(|reading| {
            let x = instant_of(&reading.at)?;
            let y = match metric {
                "Oxygen" => reading.oxygen,
                "Ph" => reading.ph,
                _ => reading.temperature,
            };
            Some(Point { x, y })
        })
        .collect();
    points.sort_by_key(|p| p.x);
    let mut kept: Vec<Point> = Vec::with_capacity(points.len());
    for point in points {
        match kept.last_mut() {
            Some(last) if last.x == point.x => *last = point,
            _ => kept.push(point),
        }
    }
    kept
}

/// The series of one metric, or the reason there is none to draw.
pub fn series_for(readings: &[Reading], metric: &str) -> Result<Series, String> {
    let label = METRICS
        .iter()
        .find(|(name, _)| *name == metric)
        .map(|(_, label)| *label)
        .unwrap_or("Temperature");
    let points = points_of(readings, metric);
    if points.is_empty() {
        return Err("No readings with a time to chart for this metric.".into());
    }
    Series::new(label, points)
}

/// The unit board body.
pub fn screen(st: &BoardState) -> UITree<Msg> {
    let units = st.units.slot.get();
    let events = st.events.slot.get();
    let asked = st.asked.get();
    let readings = st.readings.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Unit board".to_string());
        c.text("Each unit with its newest alarm events. Choose a metric to chart its readings over time.".to_string());
        c.button("Load board").on_click(msg(BoardMsg::Load));
        match &units {
            Slot::Ready(list) if list.units.is_empty() => {
                c.text("No units yet.".to_string());
            }
            Slot::Ready(list) => {
                for unit in &list.units {
                    let id = plain(&unit.id);
                    c.heading(3, unit.name.clone());
                    c.text(format!(
                        "{}, {} cubic metres.",
                        plain(&unit.kind),
                        plain(&unit.volume_m3)
                    ));
                    if let Slot::Ready(log) = &events {
                        let mine: Vec<&AlarmEvent> = log
                            .events
                            .iter()
                            .filter(|event| plain(&event.unit) == id)
                            .take(3)
                            .collect();
                        if mine.is_empty() {
                            c.text("No alarm events.".to_string());
                        }
                        for event in mine {
                            c.text(format!(
                                "Alarm: {} read {} at {}.",
                                plain(&event.metric),
                                plain(&event.value),
                                event.at
                            ));
                        }
                    }
                    for (metric, label) in METRICS {
                        c.button(format!("Chart {label} for {}", unit.name))
                            .on_click(msg(BoardMsg::Show {
                                unit: id.clone(),
                                metric: metric.to_string(),
                            }));
                    }
                }
            }
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        if let Slot::Failed(error) = &events {
            c.with(ui::alert(&error.user_message()));
        }
        let (unit, metric) = asked;
        if !unit.is_empty() {
            let label = METRICS
                .iter()
                .find(|(name, _)| *name == metric)
                .map(|(_, label)| *label)
                .unwrap_or("Temperature");
            c.heading(3, format!("{label} for unit {unit}"));
            match &readings {
                Slot::Ready(list) => match series_for(&list.readings, &metric) {
                    Ok(series) => {
                        c.with(series::chart::<Msg>(&series, 480, 200));
                    }
                    Err(message) => {
                        c.text(message);
                    }
                },
                Slot::Loading(_) => {
                    c.text("Loading readings…".to_string());
                }
                Slot::Failed(error) => {
                    c.with(ui::alert(&error.user_message()));
                }
                Slot::Idle => {}
            }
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

fn msg(message: BoardMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_units(text: &str) -> Result<Units, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_events(text: &str) -> Result<AlarmEvents, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_readings(text: &str) -> Result<Readings, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(at: &str, temperature: &str) -> Reading {
        Reading {
            at: at.into(),
            temperature: temperature.parse().unwrap(),
            oxygen: "7.5".parse().unwrap(),
            ph: "7.1".parse().unwrap(),
        }
    }

    #[test]
    fn a_timestamp_reads_as_its_epoch_second() {
        // 1970-01-02T00:00:00Z is 86400 seconds.
        assert_eq!(instant_of("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(
            instant_of("1970-01-02T01:02:03+00:00"),
            Some(86_400 + 3_600 + 120 + 3)
        );
        assert_eq!(instant_of("1970-01-02 00:00:00"), None);
        assert_eq!(instant_of("not a time"), None);
        assert_eq!(instant_of("1970-01-02T25:00:00Z"), None);
    }

    #[test]
    fn readings_chart_in_time_order_and_a_repeated_time_keeps_the_later_reading() {
        let readings = vec![
            reading("1970-01-02T01:00:00Z", "12.0"),
            reading("1970-01-02T00:00:00Z", "10.0"),
            reading("1970-01-02T00:00:00Z", "10.5"),
            reading("bad", "99.0"),
        ];
        let points = points_of(&readings, "Temperature");
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].x, 86_400);
        assert_eq!(points[0].y, "10.5".parse::<Decimal>().unwrap());
        assert_eq!(points[1].x, 86_400 + 3_600);
    }

    #[test]
    fn a_metric_picks_its_own_reading_value() {
        let readings = vec![reading("1970-01-02T00:00:00Z", "10.0")];
        assert_eq!(
            points_of(&readings, "Oxygen")[0].y,
            "7.5".parse::<Decimal>().unwrap()
        );
        assert_eq!(
            points_of(&readings, "Ph")[0].y,
            "7.1".parse::<Decimal>().unwrap()
        );
    }

    #[test]
    fn a_unit_with_no_timed_readings_says_so_instead_of_drawing_nothing() {
        let readings = vec![reading("bad", "10.0")];
        assert!(series_for(&readings, "Temperature").is_err());
        assert!(series_for(&[], "Temperature").is_err());
    }

    #[test]
    fn the_readings_answer_decodes_the_server_shape() {
        let text = r#"{"readings":[{"unit":"u1","at":"2026-12-15T03:00:00Z","temperature":"12.4","oxygen":"7.9","ph":"7.2"}]}"#;
        let answer: Readings = serde_json::from_str(text).expect("the server shape decodes");
        assert_eq!(
            answer.readings[0].temperature,
            "12.4".parse::<Decimal>().unwrap()
        );
    }

    #[test]
    fn a_malformed_unit_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_units("not json"), Err(ApiError::Decode(_))));
    }
}
