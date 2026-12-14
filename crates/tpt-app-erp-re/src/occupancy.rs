//! The occupancy calendar (`/re/occupancy`): each unit on a row, with its leases laid over a 28-day window. Read only.
//!
//! The server reads `GET /re/units` (`{"units": [...]}`) and `GET /re/leases` (`{"leases": [...]}`). A lease holds its unit
//! from the day it starts up to the day it ends, which is not included, as the server counts a stay. Drafts and cancelled
//! leases hold nothing and are not drawn. The window starts on the day the user types, or today.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{now_unix, Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::dates::{add_days, day_of_unix, format_ymd, parse_ymd};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_widgets::booking::{self, Booking, BookingGrid};
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::arrears::ARREARS_ROLES;

/// The calendar shows this many days.
pub const WINDOW_DAYS: i64 = 28;

/// One unit, as the server returns it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct UnitItem {
    pub id: Value,
    pub label: String,
}

/// The unit list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Units {
    pub units: Vec<UnitItem>,
}

/// One lease. Its dates are `YYYY-MM-DD`; only the days are drawn.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LeaseItem {
    pub id: Value,
    pub unit: Value,
    pub start: String,
    pub end: String,
    pub status: String,
}

/// The lease list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Leases {
    pub leases: Vec<LeaseItem>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum OccupancyMsg {
    /// Load the units and the leases.
    Load,
    /// The first-day box changed.
    Typed(String),
}

/// The per-app state of the occupancy calendar.
pub struct OccupancyState {
    pub from: Signal<String>,
    pub units: Rc<Report<Units>>,
    pub leases: Rc<Report<Leases>>,
}

impl Default for OccupancyState {
    fn default() -> Self {
        Self {
            from: Signal::new(String::new()),
            units: Rc::new(Report::default()),
            leases: Rc::new(Report::default()),
        }
    }
}

/// The occupancy calendar module at `/re/occupancy`.
pub struct OccupancyModule;

impl Module for OccupancyModule {
    fn id(&self) -> &'static str {
        "re-occupancy"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/re/occupancy",
            Access::Roles(ARREARS_ROLES),
            move |_: &Params| screen(&occupancy_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<OccupancyMsg>() else {
            return Update::Ignored;
        };
        let st = occupancy_of(state);
        match message {
            OccupancyMsg::Load => {
                Report::load(&st.units, state, "/re/units", decode_units);
                Report::load(&st.leases, state, "/re/leases", decode_leases);
            }
            OccupancyMsg::Typed(text) => st.from.set(text.clone()),
        }
        Update::Stay
    }
}

/// The occupancy state of this app.
pub fn occupancy_of(state: &AppState) -> Rc<OccupancyState> {
    state.module_state::<OccupancyState>()
}

/// Whether a lease in this status holds its unit: an active, renewed or terminated lease does, for the days it covers.
pub fn holds(status: &str) -> bool {
    matches!(status, "Active" | "Renewed" | "Terminated")
}

/// The window's first day: the typed day, or today when nothing is typed.
fn window_start(from: &str) -> Result<i64, String> {
    let from = from.trim();
    if from.is_empty() {
        return Ok(day_of_unix(now_unix()));
    }
    parse_ymd(from).ok_or_else(|| "Enter the first day as YYYY-MM-DD.".to_string())
}

/// The day part of a `YYYY-MM-DD` or RFC 3339 date, as a day number.
fn day_part(date: &str) -> Option<i64> {
    parse_ymd(date.get(..10)?)
}

/// Build the grid for the window that starts at `from`. A lease is drawn over its days inside the window, and not at
/// all when it does not reach the window.
pub fn grid_for(
    units: &Units,
    leases: &Leases,
    from: &str,
) -> Result<(BookingGrid, String), String> {
    let first = window_start(from)?;
    let days: Vec<String> = (0..WINDOW_DAYS)
        .map(|i| format_ymd(add_days(first, i)))
        .collect();
    let labels: Vec<String> = units.units.iter().map(|u| u.label.clone()).collect();
    let mut drawn = Vec::new();
    for lease in leases.leases.iter().filter(|l| holds(&l.status)) {
        let Some(unit) = units
            .units
            .iter()
            .position(|u| plain(&u.id) == plain(&lease.unit))
        else {
            continue;
        };
        let (Some(start), Some(end)) = (day_part(&lease.start), day_part(&lease.end)) else {
            continue;
        };
        let from_col = (start - first).clamp(0, WINDOW_DAYS);
        let to_col = (end - first).clamp(0, WINDOW_DAYS);
        if from_col >= to_col {
            continue;
        }
        drawn.push(Booking {
            id: plain(&lease.id),
            label: format!("Lease {}, {}", plain(&lease.id), lease.status),
            resource: unit,
            start: from_col as usize,
            end: to_col as usize,
        });
    }
    let grid = BookingGrid::new(labels, days, drawn)?;
    Ok((grid, format_ymd(first)))
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The occupancy screen body: the first-day box, the load button, and the grid or the reason there is none.
pub fn screen(st: &OccupancyState) -> UITree<Msg> {
    let from = st.from.get();
    let units = st.units.slot.get();
    let leases = st.leases.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Occupancy calendar".to_string());
        c.text(
            "Each unit on a row with its leases over four weeks. Drafts and cancelled leases are not drawn."
                .to_string(),
        );
        c.input(from.clone())
            .aria("label", "First day (YYYY-MM-DD)")
            .on_input(|text| msg(OccupancyMsg::Typed(text)));
        c.button("Load calendar").on_click(msg(OccupancyMsg::Load));
        match (&units, &leases) {
            (Slot::Ready(units), Slot::Ready(leases)) => {
                if units.units.is_empty() {
                    c.text("No units yet.".to_string());
                }
                match grid_for(units, leases, &from) {
                    Ok((grid, start)) => {
                        c.text(format!("From {start}."));
                        c.with(booking::view::<Msg>(&grid));
                    }
                    Err(reason) => {
                        c.text(reason);
                    }
                }
            }
            (Slot::Failed(error), _) | (_, Slot::Failed(error)) => {
                c.with(ui::alert(&error.user_message()));
            }
            (Slot::Loading(_), _) | (_, Slot::Loading(_)) => {
                c.text("Loading the calendar…".to_string());
            }
            _ => {}
        }
    })
}

fn msg(message: OccupancyMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_units(text: &str) -> Result<Units, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_leases(text: &str) -> Result<Leases, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units() -> Units {
        serde_json::from_str(
            r#"{"units":[{"id":"u1","label":"Flat 1"},{"id":"u2","label":"Flat 2"}]}"#,
        )
        .unwrap()
    }

    fn leases(text: &str) -> Leases {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_lease_is_drawn_from_its_start_day_up_to_its_end_day() {
        let list = leases(
            r#"{"leases":[{"id":"l1","unit":"u1","start":"2026-12-16","end":"2026-12-18","status":"Active"}]}"#,
        );
        let (grid, start) = grid_for(&units(), &list, "2026-12-15").unwrap();
        assert_eq!(start, "2026-12-15");
        assert!(grid.cell_text(0, 1).ends_with("Lease l1, Active"));
        assert!(grid.cell_text(0, 2).ends_with("Lease l1, Active"));
        assert!(grid.cell_text(0, 3).ends_with("free"));
        assert!(grid.cell_text(1, 1).ends_with("free"));
    }

    #[test]
    fn drafts_and_cancelled_leases_hold_nothing() {
        let list = leases(
            r#"{"leases":[
                {"id":"l1","unit":"u1","start":"2026-12-16","end":"2026-12-18","status":"Draft"},
                {"id":"l2","unit":"u2","start":"2026-12-16","end":"2026-12-18","status":"Cancelled"}
            ]}"#,
        );
        let (grid, _) = grid_for(&units(), &list, "2026-12-15").unwrap();
        assert!(grid.cell_text(0, 1).ends_with("free"));
        assert!(grid.cell_text(1, 1).ends_with("free"));
    }

    #[test]
    fn a_lease_outside_the_window_is_not_drawn() {
        let list = leases(
            r#"{"leases":[{"id":"l1","unit":"u1","start":"2026-01-01","end":"2026-01-10","status":"Active"}]}"#,
        );
        let (grid, _) = grid_for(&units(), &list, "2026-12-15").unwrap();
        assert!(grid.cell_text(0, 0).ends_with("free"));
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_units("nope"), Err(ApiError::Decode(_))));
        assert!(matches!(decode_leases("nope"), Err(ApiError::Decode(_))));
    }
}
