//! The fleet overview (`/tms`): each vehicle with its newest GPS position, a map of those positions, and a live feed.
//! The server reads `GET /tms/vehicles` and `GET /tms/positions` (the newest frame per vehicle). The feed is read when the
//! user refreshes it, so the screen never polls. The map is a plain plot of latitude and longitude drawn as an SVG image,
//! with the same positions written out beside it; a map tile library needs a licence check and a CSP change first.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{now_unix, Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// A position older than this many seconds is shown as stale.
pub const STALE_AFTER_SECONDS: u64 = 15 * 60;

/// One vehicle on the fleet list. Only the fields the overview shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vehicle {
    pub id: Value,
    pub plate: String,
    #[serde(default)]
    pub status: Value,
}

/// The vehicle list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vehicles {
    pub items: Vec<Vehicle>,
}

/// A position sample, as the server's GPS event carries it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Position {
    pub vehicle: String,
    pub pos: LatLng,
    pub speed: f64,
    /// Epoch milliseconds.
    pub ts: i64,
}

/// A point on the earth, in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct LatLng {
    #[serde(deserialize_with = "degrees")]
    pub lat: f64,
    #[serde(deserialize_with = "degrees")]
    pub lng: f64,
}

/// A coordinate in degrees, as a JSON number or as a decimal string (`"51.5072"`). The decision of 2026-12-16 is
/// decimal strings on the wire; the server still sends numbers until that change is made (see the TODO), so both
/// forms are accepted.
fn degrees<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        Number(f64),
        Text(String),
    }
    match Wire::deserialize(deserializer)? {
        Wire::Number(value) => Ok(value),
        Wire::Text(text) => text.trim().parse::<f64>().map_err(serde::de::Error::custom),
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum OverviewMsg {
    /// Load the vehicles and the positions.
    Load,
    /// Read the positions again: the live feed.
    Refresh,
}

/// The per-app state of the overview.
pub struct OverviewState {
    pub vehicles: Rc<Report<Vehicles>>,
    pub positions: Rc<Report<Vec<Position>>>,
}

impl Default for OverviewState {
    fn default() -> Self {
        Self {
            vehicles: Rc::new(Report::default()),
            positions: Rc::new(Report::default()),
        }
    }
}

/// The fleet overview module at `/tms`.
pub struct OverviewModule;

impl Module for OverviewModule {
    fn id(&self) -> &'static str {
        "tms-overview"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new("/tms", Access::SignedIn, move |_: &Params| {
            screen(&overview_of(&screen_state), now_unix())
        })]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<OverviewMsg>() else {
            return Update::Ignored;
        };
        let st = overview_of(state);
        match message {
            OverviewMsg::Load => {
                Report::load(&st.vehicles, state, "/tms/vehicles", decode_vehicles);
                Report::load(&st.positions, state, "/tms/positions", decode_positions);
            }
            OverviewMsg::Refresh => {
                Report::load(&st.positions, state, "/tms/positions", decode_positions);
            }
        }
        Update::Stay
    }
}

/// The overview state of this app.
pub fn overview_of(state: &AppState) -> Rc<OverviewState> {
    state.module_state::<OverviewState>()
}

/// How long ago a position was taken, in words. A position from the future reads as just now.
pub fn age_text(now_seconds: u64, ts_ms: i64) -> String {
    let then = (ts_ms / 1000).max(0) as u64;
    let age = now_seconds.saturating_sub(then);
    match age {
        0..=59 => format!("{age} seconds ago"),
        60..=3599 => format!("{} minutes ago", age / 60),
        _ => format!("{} hours ago", age / 3600),
    }
}

/// The map of the positions as an SVG image, as a data URI. See [`map_markup`] for the layout.
pub fn map_svg(points: &[(String, LatLng)], width: u32, height: u32) -> String {
    format!(
        "data:image/svg+xml;charset=utf-8,{}",
        percent_encode(&map_markup(points, width, height))
    )
}

/// The map's SVG markup. Latitude runs up the page and longitude across it. A single position, or positions that
/// share a latitude or longitude, sit in the middle of that axis.
pub fn map_markup(points: &[(String, LatLng)], width: u32, height: u32) -> String {
    let (w, h) = (width as f64, height as f64);
    let margin = 24.0;
    let lats: Vec<f64> = points.iter().map(|(_, p)| p.lat).collect();
    let lngs: Vec<f64> = points.iter().map(|(_, p)| p.lng).collect();
    let (lat_lo, lat_hi) = bounds(&lats);
    let (lng_lo, lng_hi) = bounds(&lngs);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    svg.push_str(&format!(
        "<rect width=\"{width}\" height=\"{height}\" fill=\"#fff\"/>"
    ));
    svg.push_str(&format!(
        "<path d=\"M{margin},{margin} V{} H{}\" stroke=\"#555\" fill=\"none\"/>",
        h - margin,
        w - margin
    ));
    for (label, point) in points {
        let x = place(point.lng, lng_lo, lng_hi, margin, w - margin);
        let y = h - place(point.lat, lat_lo, lat_hi, margin, h - margin);
        svg.push_str(&format!(
            "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"5\" fill=\"#1d4ed8\"/>"
        ));
        svg.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\">{}</text>",
            x + 7.0,
            y - 4.0,
            xml_escape(label)
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// Where a value falls between `lo` and `hi`, mapped onto `start` to `end`. A flat range sits in the middle.
fn place(value: f64, lo: f64, hi: f64, start: f64, end: f64) -> f64 {
    if hi > lo {
        start + (value - lo) / (hi - lo) * (end - start)
    } else {
        (start + end) / 2.0
    }
}

fn bounds(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        })
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Percent-encode everything but the unreserved characters, so the SVG survives inside a URI.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The plate of a vehicle id, or the id itself when the vehicle list does not name it.
pub fn plate_of(vehicles: Option<&Vehicles>, id: &str) -> String {
    vehicles
        .and_then(|list| list.items.iter().find(|v| plain(&v.id) == id))
        .map(|v| v.plate.clone())
        .unwrap_or_else(|| id.to_string())
}

/// The fleet overview screen.
pub fn screen(st: &OverviewState, now_seconds: u64) -> UITree<Msg> {
    let vehicles = st.vehicles.slot.get();
    let positions = st.positions.slot.get();
    let vehicle_list = match &vehicles {
        Slot::Ready(list) => Some(list.clone()),
        _ => None,
    };
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Fleet".to_string());
        c.text("Each vehicle's newest position. The feed is read when you refresh it.".to_string());
        c.button("Load fleet").on_click(msg(OverviewMsg::Load));
        c.button("Refresh positions")
            .on_click(msg(OverviewMsg::Refresh));
        match &vehicles {
            Slot::Ready(list) if list.items.is_empty() => {
                c.text("No vehicles yet.".to_string());
            }
            Slot::Ready(list) => {
                c.heading(3, "Vehicles".to_string());
                for vehicle in &list.items {
                    c.text(format!("{}, {}.", vehicle.plate, plain(&vehicle.status)));
                }
            }
            Slot::Loading(_) => {
                c.text("Loading vehicles…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        c.heading(3, "Live positions".to_string());
        match &positions {
            Slot::Ready(list) if list.is_empty() => {
                c.text("No positions have been received.".to_string());
            }
            Slot::Ready(list) => {
                let mut newest: Vec<&Position> = list.iter().collect();
                newest.sort_by(|a, b| a.vehicle.cmp(&b.vehicle));
                let mut points = Vec::new();
                for position in &newest {
                    let plate = plate_of(vehicle_list.as_ref(), &position.vehicle);
                    let age = age_text(now_seconds, position.ts);
                    let stale = now_seconds.saturating_sub((position.ts / 1000).max(0) as u64)
                        > STALE_AFTER_SECONDS;
                    c.text(format!(
                        "{plate}: {:.5}, {:.5}, {} km/h, last seen {age}{}.",
                        position.pos.lat,
                        position.pos.lng,
                        position.speed,
                        if stale { ", stale" } else { "" }
                    ));
                    points.push((plate, position.pos));
                }
                let alt = format!(
                    "Map of {} vehicles by latitude and longitude, listed above.",
                    points.len()
                );
                c.image(map_svg(&points, 480, 320), alt);
            }
            Slot::Loading(_) => {
                c.text("Loading positions…".to_string());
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

fn msg(message: OverviewMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_vehicles(text: &str) -> Result<Vehicles, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_positions(text: &str) -> Result<Vec<Position>, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_decodes_from_the_server_frame() {
        let text = r#"[{"vehicle":"v1","pos":{"lat":-41.28,"lng":174.77},"speed":42.5,"ts":1798000000000}]"#;
        let positions = decode_positions(text).expect("the server shape decodes");
        assert_eq!(positions[0].vehicle, "v1");
        assert_eq!(positions[0].pos.lat, -41.28);
    }

    #[test]
    fn a_coordinate_decodes_from_a_number_or_a_decimal_string() {
        let number: LatLng =
            serde_json::from_str(r#"{"lat":-41.28,"lng":174.77}"#).expect("numbers decode");
        let text: LatLng = serde_json::from_str(r#"{"lat":"-41.28","lng":" 174.77 "}"#)
            .expect("decimal strings decode");
        assert_eq!(number, text);
        assert_eq!(text.lat, -41.28);
        assert_eq!(text.lng, 174.77);
        assert!(serde_json::from_str::<LatLng>(r#"{"lat":"north","lng":"0"}"#).is_err());
    }

    #[test]
    fn an_age_reads_in_seconds_minutes_or_hours() {
        assert_eq!(age_text(1000, 1000 * 1000 - 5_000), "5 seconds ago");
        assert_eq!(age_text(10_000, (10_000 - 125) * 1000), "2 minutes ago");
        assert_eq!(age_text(20_000, (20_000 - 7_300) * 1000), "2 hours ago");
        // A frame stamped after now reads as just now, never a negative age.
        assert_eq!(age_text(100, 200_000), "0 seconds ago");
    }

    #[test]
    fn the_map_places_each_vehicle_and_names_it() {
        let points = vec![
            ("AB12".to_string(), LatLng { lat: 0.0, lng: 0.0 }),
            ("CD34".to_string(), LatLng { lat: 1.0, lng: 1.0 }),
        ];
        let uri = map_svg(&points, 200, 100);
        assert!(uri.starts_with("data:image/svg+xml;charset=utf-8,"));
        let svg = map_markup(&points, 200, 100);
        assert_eq!(svg.matches("<circle").count(), 2);
        assert!(svg.contains("AB12"));
        assert!(svg.contains("CD34"));
    }

    #[test]
    fn a_single_position_sits_in_the_middle_of_the_map() {
        let (x, y) = (
            place(5.0, 5.0, 5.0, 24.0, 176.0),
            place(5.0, 5.0, 5.0, 24.0, 76.0),
        );
        assert_eq!((x, y), (100.0, 50.0));
    }

    #[test]
    fn a_plate_is_shown_when_the_vehicle_is_on_the_list_and_the_id_otherwise() {
        let list = Vehicles {
            items: vec![Vehicle {
                id: Value::String("v1".into()),
                plate: "AB12".into(),
                status: Value::Null,
            }],
        };
        assert_eq!(plate_of(Some(&list), "v1"), "AB12");
        assert_eq!(plate_of(Some(&list), "v9"), "v9");
        assert_eq!(plate_of(None, "v1"), "v1");
    }

    #[test]
    fn a_malformed_feed_is_a_decode_error_not_a_panic() {
        assert!(matches!(
            decode_positions("not json"),
            Err(ApiError::Decode(_))
        ));
    }
}
