//! The booking calendar (`/rent/calendar`): each rentable resource on a row, and its bookings laid over a 14-day window.
//! The server reads `GET /rent/resources` (`{"resources": [...]}`) and `GET /rent/bookings` (`{"bookings": [...]}`); the
//! screen reads both and draws the grid. A cancelled or no-show booking holds nothing and is not drawn. A booking is
//! drawn from the day it starts up to the day it ends, which is not included, as the server counts a stay. The window
//! starts on the day the user types, or today.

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

use crate::availability::AVAILABILITY_ROLES;

/// The calendar shows this many days.
pub const WINDOW_DAYS: i64 = 14;

/// One rentable resource, as the server returns it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResourceItem {
    pub id: Value,
    pub name: String,
}

/// The resource list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Resources {
    pub resources: Vec<ResourceItem>,
}

/// One booking. Times are RFC 3339 timestamps; only their dates are drawn.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BookingItem {
    pub id: Value,
    pub resource: Value,
    pub start: String,
    pub end: String,
    pub status: String,
}

/// The booking list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bookings {
    pub bookings: Vec<BookingItem>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum CalendarMsg {
    /// Load the resources and the bookings.
    Load,
    /// The first-day box changed.
    Typed(String),
}

/// The per-app state of the calendar.
pub struct CalendarState {
    pub from: Signal<String>,
    pub resources: Rc<Report<Resources>>,
    pub bookings: Rc<Report<Bookings>>,
}

impl Default for CalendarState {
    fn default() -> Self {
        Self {
            from: Signal::new(String::new()),
            resources: Rc::new(Report::default()),
            bookings: Rc::new(Report::default()),
        }
    }
}

/// The booking calendar module at `/rent/calendar`.
pub struct CalendarModule;

impl Module for CalendarModule {
    fn id(&self) -> &'static str {
        "rent-calendar"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/rent/calendar",
            Access::Roles(AVAILABILITY_ROLES),
            move |_: &Params| screen(&calendar_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<CalendarMsg>() else {
            return Update::Ignored;
        };
        let st = calendar_of(state);
        match message {
            CalendarMsg::Load => {
                Report::load(&st.resources, state, "/rent/resources", decode_resources);
                Report::load(&st.bookings, state, "/rent/bookings", decode_bookings);
            }
            CalendarMsg::Typed(text) => st.from.set(text.clone()),
        }
        Update::Stay
    }
}

/// The calendar state of this app.
pub fn calendar_of(state: &AppState) -> Rc<CalendarState> {
    state.module_state::<CalendarState>()
}

fn holds(status: &str) -> bool {
    !matches!(status, "Cancelled" | "NoShow")
}

/// The window's first day: the typed day, or today when nothing is typed.
fn window_start(from: &str) -> Result<i64, String> {
    let from = from.trim();
    if from.is_empty() {
        return Ok(day_of_unix(now_unix()));
    }
    parse_ymd(from).ok_or_else(|| "Enter the first day as YYYY-MM-DD.".to_string())
}

/// Build the grid for the window that starts at `from`. A booking is drawn over its days inside the window and not
/// drawn at all when it does not reach the window.
pub fn grid_for(
    resources: &Resources,
    bookings: &Bookings,
    from: &str,
) -> Result<(BookingGrid, String), String> {
    let first = window_start(from)?;
    let days: Vec<String> = (0..WINDOW_DAYS)
        .map(|i| format_ymd(add_days(first, i)))
        .collect();
    let names: Vec<String> = resources.resources.iter().map(|r| r.name.clone()).collect();
    let mut drawn = Vec::new();
    for booking in bookings.bookings.iter().filter(|b| holds(&b.status)) {
        let Some(resource) = resources
            .resources
            .iter()
            .position(|r| plain(&r.id) == plain(&booking.resource))
        else {
            continue;
        };
        let (Some(start), Some(end)) = (day_part(&booking.start), day_part(&booking.end)) else {
            continue;
        };
        let from_col = (start - first).clamp(0, WINDOW_DAYS);
        let to_col = (end - first).clamp(0, WINDOW_DAYS);
        if from_col >= to_col {
            continue;
        }
        drawn.push(Booking {
            id: plain(&booking.id),
            label: format!("Booking {}, {}", plain(&booking.id), booking.status),
            resource,
            start: from_col as usize,
            end: to_col as usize,
        });
    }
    let grid = BookingGrid::new(names, days, drawn)?;
    Ok((grid, format_ymd(first)))
}

/// The day part of an RFC 3339 timestamp, as a day number.
fn day_part(timestamp: &str) -> Option<i64> {
    parse_ymd(timestamp.get(..10)?)
}

/// The calendar screen body: the first-day box, the load button, and the grid or the reason there is none.
pub fn screen(st: &CalendarState) -> UITree<Msg> {
    let from = st.from.get();
    let resources = st.resources.slot.get();
    let bookings = st.bookings.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Booking calendar".to_string());
        c.text("Each resource on a row, with its bookings over fourteen days. Cancelled and no-show bookings are not drawn.".to_string());
        c.input(from.clone())
            .aria("label", "First day (YYYY-MM-DD)")
            .on_input(|text| msg(CalendarMsg::Typed(text)));
        c.button("Load calendar").on_click(msg(CalendarMsg::Load));
        match (&resources, &bookings) {
            (Slot::Ready(resources), Slot::Ready(bookings)) => {
                match grid_for(resources, bookings, &from) {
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

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: CalendarMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_resources(text: &str) -> Result<Resources, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_bookings(text: &str) -> Result<Bookings, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resources() -> Resources {
        serde_json::from_str(
            r#"{"resources":[{"id":"r1","name":"Kayak 1"},{"id":"r2","name":"Kayak 2"}]}"#,
        )
        .unwrap()
    }

    fn bookings(text: &str) -> Bookings {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_booking_is_drawn_from_its_start_day_to_its_end_day() {
        let list = bookings(
            r#"{"bookings":[{"id":"b1","resource":"r1","start":"2026-12-16T09:00:00Z","end":"2026-12-18T17:00:00Z","status":"Confirmed"}]}"#,
        );
        let (grid, start) = grid_for(&resources(), &list, "2026-12-15").unwrap();
        assert_eq!(start, "2026-12-15");
        // Day 1 (16th) up to, not including, day 3 (18th): the stay covers two day columns.
        assert!(grid.cell_text(0, 1).ends_with("Booking b1, Confirmed"));
        assert!(grid.cell_text(0, 2).ends_with("Booking b1, Confirmed"));
        assert!(grid.cell_text(0, 3).ends_with("free"));
        assert!(grid.cell_text(1, 1).ends_with("free"));
    }

    #[test]
    fn a_cancelled_booking_is_not_drawn_and_one_before_the_window_is_clipped_out() {
        let list = bookings(
            r#"{"bookings":[
              {"id":"b1","resource":"r1","start":"2026-12-16T09:00:00Z","end":"2026-12-17T09:00:00Z","status":"Cancelled"},
              {"id":"b2","resource":"r2","start":"2026-11-01T09:00:00Z","end":"2026-11-05T09:00:00Z","status":"Confirmed"}]}"#,
        );
        let (grid, _) = grid_for(&resources(), &list, "2026-12-15").unwrap();
        assert!(grid.cell_text(0, 1).ends_with("free"));
        assert!(grid.cell_text(1, 0).ends_with("free"));
    }

    #[test]
    fn a_first_day_that_is_not_a_date_is_refused() {
        let list = bookings(r#"{"bookings":[]}"#);
        assert!(grid_for(&resources(), &list, "15/12/2026")
            .unwrap_err()
            .contains("YYYY-MM-DD"));
    }
}
