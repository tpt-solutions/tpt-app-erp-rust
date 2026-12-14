//! The bench and bay map (`/nurs/map`): each location with its capacity, the batches standing on it and how full it is,
//! then the batches that are on no location. Read only.
//!
//! The server reads `GET /nurs/locations` (capacity and kind) and `GET /nurs/batches` (where each batch stands and how
//! many plants it has). Occupancy is the plant count of the batches on a location over its capacity. A location with no
//! capacity on record shows no percentage. A batch on a location the server did not list is shown as unplaced.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// Who may read the map. Mirrors the server's `VIEW_ROLES` for `nurs`, as the availability view does.
pub const MAP_ROLES: &[&str] = &["viewer", "grower", "sales", "manager", "admin"];

/// One bench, bay or other location.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Location {
    pub id: Value,
    pub name: String,
    #[serde(default)]
    pub kind: Value,
    #[serde(default)]
    pub capacity: Value,
}

/// The location list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Locations {
    pub locations: Vec<Location>,
}

/// One batch on the map: where it stands and how many plants it has.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batch {
    pub id: Value,
    pub variety: Value,
    #[serde(default)]
    pub count: Value,
    #[serde(default)]
    pub stage: Value,
    /// The location the batch stands on, or null when it stands on none.
    #[serde(default)]
    pub location: Value,
}

/// The batch list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batches {
    pub batches: Vec<Batch>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum MapMsg {
    /// Load the locations and the batches.
    Load,
}

/// The per-app state of the map.
#[derive(Default)]
pub struct MapState {
    pub locations: Rc<Report<Locations>>,
    pub batches: Rc<Report<Batches>>,
}

/// The bench and bay map module at `/nurs/map`.
pub struct MapModule;

impl Module for MapModule {
    fn id(&self) -> &'static str {
        "nurs-map"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Bench and bay map",
            "/nurs/map",
            Access::Roles(MAP_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/nurs/map",
            Access::Roles(MAP_ROLES),
            move |_: &Params| screen(&map_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<MapMsg>() else {
            return Update::Ignored;
        };
        match message {
            MapMsg::Load => {
                let st = map_of(state);
                Report::load(&st.locations, state, "/nurs/locations", decode_locations);
                Report::load(&st.batches, state, "/nurs/batches", decode_batches);
            }
        }
        Update::Stay
    }
}

/// The map state of this app.
pub fn map_of(state: &AppState) -> Rc<MapState> {
    state.module_state::<MapState>()
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A server count as a whole number. Anything that is not a non-negative whole number is `None`.
pub fn count_of(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

/// The batches standing on one location, by the location's id.
pub fn on_location<'a>(batches: &'a [Batch], location: &Value) -> Vec<&'a Batch> {
    let id = plain(location);
    batches
        .iter()
        .filter(|batch| !batch.location.is_null() && plain(&batch.location) == id)
        .collect()
}

/// The batches standing on no location the server lists.
pub fn unplaced<'a>(batches: &'a [Batch], locations: &[Location]) -> Vec<&'a Batch> {
    let known: Vec<String> = locations.iter().map(|l| plain(&l.id)).collect();
    batches
        .iter()
        .filter(|batch| batch.location.is_null() || !known.contains(&plain(&batch.location)))
        .collect()
}

/// The line that says how full a location is: the plants on it over its capacity.
pub fn occupancy_text(occupied: u64, capacity: &Value) -> String {
    match count_of(capacity) {
        Some(0) | None => format!("{occupied} plants; capacity not on record."),
        Some(capacity) if occupied > capacity => format!(
            "{occupied} of {capacity} plants ({}% full), over capacity by {}.",
            occupied * 100 / capacity,
            occupied - capacity
        ),
        Some(capacity) => format!(
            "{occupied} of {capacity} plants ({}% full).",
            occupied * 100 / capacity
        ),
    }
}

/// The map body: each location with its occupancy and its batches, then the unplaced batches.
pub fn screen(st: &MapState) -> UITree<Msg> {
    let locations = st.locations.slot.get();
    let batches = st.batches.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Bench and bay map".to_string());
        c.text("Each location with the batches on it and how full it is.".to_string());
        c.button("Load map").on_click(msg(MapMsg::Load));
        match (&locations, &batches) {
            (Slot::Ready(places), Slot::Ready(all)) => {
                if places.locations.is_empty() {
                    c.text("No locations yet.".to_string());
                }
                for place in &places.locations {
                    let here = on_location(&all.batches, &place.id);
                    let occupied: u64 = here.iter().filter_map(|b| count_of(&b.count)).sum();
                    c.heading(3, place.name.clone());
                    c.text(format!("{}.", plain(&place.kind)));
                    c.text(occupancy_text(occupied, &place.capacity));
                    if here.is_empty() {
                        c.text("No batches on this location.".to_string());
                    }
                    for batch in here {
                        c.text(format!(
                            "Batch {} ({}), {} plants, {}.",
                            plain(&batch.id),
                            plain(&batch.variety),
                            count_of(&batch.count).unwrap_or(0),
                            plain(&batch.stage)
                        ));
                    }
                }
                let loose = unplaced(&all.batches, &places.locations);
                c.heading(3, "Not on a location".to_string());
                if loose.is_empty() {
                    c.text("Every batch is on a location.".to_string());
                }
                for batch in loose {
                    c.text(format!(
                        "Batch {} ({}), {} plants, {}.",
                        plain(&batch.id),
                        plain(&batch.variety),
                        count_of(&batch.count).unwrap_or(0),
                        plain(&batch.stage)
                    ));
                }
            }
            _ => {
                for slot in [status_of(&locations), status_of(&batches)] {
                    match slot {
                        Some(Status::Loading) => {
                            c.text("Loading…".to_string());
                        }
                        Some(Status::Failed(text)) => {
                            c.with(ui::alert(&text));
                        }
                        None => {}
                    }
                }
            }
        }
    })
}

enum Status {
    Loading,
    Failed(String),
}

fn status_of<T>(slot: &Slot<T>) -> Option<Status> {
    match slot {
        Slot::Loading(_) => Some(Status::Loading),
        Slot::Failed(error) => Some(Status::Failed(error.user_message())),
        _ => None,
    }
}

fn msg(message: MapMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_locations(text: &str) -> Result<Locations, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_batches(text: &str) -> Result<Batches, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn batch(id: &str, count: u64, location: Value) -> Batch {
        Batch {
            id: json!(id),
            variety: json!("Rosemary"),
            count: json!(count),
            stage: json!("growing"),
            location,
        }
    }

    #[test]
    fn a_location_lists_only_the_batches_standing_on_it() {
        let batches = vec![
            batch("b1", 40, json!("L1")),
            batch("b2", 10, json!("L2")),
            batch("b3", 5, Value::Null),
        ];
        let here = on_location(&batches, &json!("L1"));
        assert_eq!(here.len(), 1);
        assert_eq!(plain(&here[0].id), "b1");
    }

    #[test]
    fn a_batch_on_an_unlisted_or_no_location_is_unplaced() {
        let locations = vec![Location {
            id: json!("L1"),
            name: "Bench 1".into(),
            kind: json!("bench"),
            capacity: json!(100),
        }];
        let batches = vec![
            batch("b1", 40, json!("L1")),
            batch("b2", 10, json!("L9")),
            batch("b3", 5, Value::Null),
        ];
        let loose = unplaced(&batches, &locations);
        let ids: Vec<String> = loose.iter().map(|b| plain(&b.id)).collect();
        assert_eq!(ids, vec!["b2", "b3"]);
    }

    #[test]
    fn occupancy_is_plants_over_capacity_and_flags_overfill() {
        assert_eq!(
            occupancy_text(40, &json!(100)),
            "40 of 100 plants (40% full)."
        );
        assert_eq!(
            occupancy_text(120, &json!(100)),
            "120 of 100 plants (120% full), over capacity by 20."
        );
        assert_eq!(
            occupancy_text(5, &json!(0)),
            "5 plants; capacity not on record."
        );
        assert_eq!(
            occupancy_text(5, &Value::Null),
            "5 plants; capacity not on record."
        );
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_locations("nope"), Err(ApiError::Decode(_))));
        assert!(matches!(decode_batches("nope"), Err(ApiError::Decode(_))));
    }
}
