//! The berth map (`/marina/map`): the berths grouped by dock, with the vessel in each berth on each day of a fourteen-day
//! window. It reads `GET /marina/berths` and `GET /marina/bookings`, and places every stay that holds its berth in the
//! window. The window starts on the date typed in the box, or today. The grid is the K13 booking grid, shown as a
//! table so every cell can be read without the picture.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_widgets::booking::{self, Booking, BookingGrid};
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::calendar::{holds_berth, span, today, window};

/// One berth on the map. Only the fields the map shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Berth {
    pub id: Value,
    pub name: String,
    pub dock: String,
}

/// The berth list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Berths {
    pub berths: Vec<Berth>,
}

/// One stay on the map.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stay {
    pub id: Value,
    pub berth: Value,
    pub vessel: Value,
    pub start: String,
    pub end: String,
    pub status: String,
}

/// The booking list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stays {
    pub bookings: Vec<Stay>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum MapMsg {
    /// Load the berths and the stays for the window that starts on the typed date.
    Load,
    /// The start-date box changed.
    Typed(String),
}

/// The per-app state of the berth map.
pub struct MapState {
    pub berths: Rc<Report<Berths>>,
    pub stays: Rc<Report<Stays>>,
    /// The start date of the window on screen. Empty means today.
    pub from: Signal<String>,
}

impl Default for MapState {
    fn default() -> Self {
        Self {
            berths: Rc::new(Report::default()),
            stays: Rc::new(Report::default()),
            from: Signal::new(String::new()),
        }
    }
}

/// The berth map module at `/marina/map`.
pub struct MapModule;

impl Module for MapModule {
    fn id(&self) -> &'static str {
        "marina-map"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/marina/map",
            Access::SignedIn,
            move |_: &Params| screen(&map_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<MapMsg>() else {
            return Update::Ignored;
        };
        let st = map_of(state);
        match message {
            MapMsg::Load => {
                Report::load(&st.berths, state, "/marina/berths", decode_berths);
                Report::load(&st.stays, state, "/marina/bookings", decode_stays);
            }
            MapMsg::Typed(text) => st.from.set(text.clone()),
        }
        Update::Stay
    }
}

/// The berth map state of this app.
pub fn map_of(state: &AppState) -> Rc<MapState> {
    state.module_state::<MapState>()
}

/// Build the grid for a window: one row per berth in dock order, and each holding stay placed on its days. The window
/// start is the typed date, or today when it is blank or not a date (the screen says which it used).
pub fn grid_for(
    berths: &Berths,
    stays: &Stays,
    from: &str,
) -> Result<(BookingGrid, String), String> {
    let start_text = if from.trim().is_empty() {
        today()
    } else {
        from.trim().to_string()
    };
    let (window_start, days) =
        window(&start_text).ok_or_else(|| "Enter the start date as YYYY-MM-DD.".to_string())?;
    let mut ordered: Vec<&Berth> = berths.berths.iter().collect();
    ordered.sort_by(|a, b| {
        (a.dock.as_str(), a.name.as_str()).cmp(&(b.dock.as_str(), b.name.as_str()))
    });
    let resources: Vec<String> = ordered
        .iter()
        .map(|b| format!("{}, {}", b.dock, b.name))
        .collect();
    let mut bookings = Vec::new();
    for stay in stays.bookings.iter().filter(|s| holds_berth(&s.status)) {
        let berth = plain(&stay.berth);
        let Some(resource) = ordered.iter().position(|b| plain(&b.id) == berth) else {
            continue;
        };
        let Some((start, end)) = span(&stay.start, &stay.end, window_start) else {
            continue;
        };
        bookings.push(Booking {
            id: plain(&stay.id),
            label: format!("Vessel {}", plain(&stay.vessel)),
            resource,
            start,
            end,
        });
    }
    let grid = BookingGrid::new(resources, days, bookings)?;
    Ok((grid, start_text))
}

/// The berth map screen.
pub fn screen(st: &MapState) -> UITree<Msg> {
    let berths = st.berths.slot.get();
    let stays = st.stays.slot.get();
    let from = st.from.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Berth map".to_string());
        c.text(
            "Berths by dock for fourteen days. Each cell names the vessel in the berth that day."
                .to_string(),
        );
        c.input(from.clone())
            .aria("label", "Start date (YYYY-MM-DD)")
            .on_input(|text| msg(MapMsg::Typed(text)));
        c.button("Show berths").on_click(msg(MapMsg::Load));
        match (&berths, &stays) {
            (Slot::Ready(list), Slot::Ready(_)) if list.berths.is_empty() => {
                c.text("No berths yet.".to_string());
            }
            (Slot::Ready(list), Slot::Ready(log)) => match grid_for(list, log, &from) {
                Ok((grid, used)) => {
                    c.text(format!("The window starts on {used}."));
                    c.with(booking::view::<Msg>(&grid));
                }
                Err(message) => {
                    c.with(ui::alert(&message));
                }
            },
            (Slot::Failed(error), _) | (_, Slot::Failed(error)) => {
                c.with(ui::alert(&error.user_message()));
            }
            (Slot::Loading(_), _) | (_, Slot::Loading(_)) => {
                c.text("Loading…".to_string());
            }
            _ => {}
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

fn msg(message: MapMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_berths(text: &str) -> Result<Berths, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_stays(text: &str) -> Result<Stays, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn berth(id: &str, name: &str, dock: &str) -> Berth {
        Berth {
            id: Value::String(id.into()),
            name: name.into(),
            dock: dock.into(),
        }
    }

    fn stay(id: &str, berth: &str, start: &str, end: &str, status: &str) -> Stay {
        Stay {
            id: Value::String(id.into()),
            berth: Value::String(berth.into()),
            vessel: Value::String(format!("v-{id}")),
            start: start.into(),
            end: end.into(),
            status: status.into(),
        }
    }

    #[test]
    fn a_stay_lands_in_its_berth_on_its_days_and_berths_run_in_dock_order() {
        let berths = Berths {
            berths: vec![berth("b2", "B2", "East"), berth("b1", "A1", "West")],
        };
        let stays = Stays {
            bookings: vec![stay("s1", "b2", "2026-12-02", "2026-12-04", "Confirmed")],
        };
        let (grid, used) = grid_for(&berths, &stays, "2026-12-01").expect("the grid builds");
        assert_eq!(used, "2026-12-01");
        assert_eq!(
            grid.resources,
            vec!["East, B2".to_string(), "West, A1".to_string()]
        );
        // The stay is in row 0 (East, B2) on the 2nd and 3rd.
        assert_eq!(grid.cell(0, 1).len(), 1);
        assert_eq!(grid.cell(0, 2).len(), 1);
        assert!(grid.cell(0, 3).is_empty());
        assert!(grid.cell(1, 1).is_empty());
    }

    #[test]
    fn a_cancelled_stay_is_not_shown_on_the_map() {
        let berths = Berths {
            berths: vec![berth("b1", "A1", "West")],
        };
        let stays = Stays {
            bookings: vec![stay("s1", "b1", "2026-12-02", "2026-12-04", "Cancelled")],
        };
        let (grid, _) = grid_for(&berths, &stays, "2026-12-01").expect("the grid builds");
        assert!(grid.bookings.is_empty());
    }

    #[test]
    fn a_start_date_that_is_not_a_date_is_refused_with_the_message() {
        let berths = Berths { berths: vec![] };
        let stays = Stays { bookings: vec![] };
        let err = grid_for(&berths, &stays, "next week").unwrap_err();
        assert_eq!(err, "Enter the start date as YYYY-MM-DD.");
    }

    #[test]
    fn the_berth_list_decodes_the_server_shape() {
        let text = r#"{"berths":[{"id":"b1","name":"A1","dock":"West","length":"12.0","max_beam":"4.0","max_draft":"2.0","monthly_rate":{"amount":"300","currency":"USD"},"nightly_rate":{"amount":"40","currency":"USD"}}]}"#;
        let list = decode_berths(text).expect("the server shape decodes");
        assert_eq!(list.berths[0].dock, "West");
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_stays("not json"), Err(ApiError::Decode(_))));
    }
}
