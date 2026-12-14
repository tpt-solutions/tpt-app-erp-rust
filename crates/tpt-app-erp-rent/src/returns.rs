//! The returns list (`/rent/returns`): the bookings checked out whose hire ends today. Read only; the server reads
//! `GET /rent/bookings` (`{"bookings": [...]}`) and this screen keeps the checked-out ones due back today. The day is
//! taken from the device clock as a UTC date, so a return due late on the day may show on the next day.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{
    now_unix, Access, AppState, Module, Msg, NavLink, Params, Screen, Update,
};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// Who may see the returns. Mirrors the server's `VIEW_ROLES` for `rent`.
pub const RETURNS_ROLES: &[&str] = &["viewer", "agent", "rental_manager", "admin"];

/// One booking. Only the fields the list shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Booking {
    pub id: Value,
    pub resource: Value,
    pub customer: Value,
    pub end: Value,
    pub status: Value,
}

/// The booking list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bookings {
    pub bookings: Vec<Booking>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ReturnsMsg {
    /// Load the bookings (`GET /rent/bookings`).
    Load,
}

/// The per-app state of the returns list.
pub type ReturnsState = Report<Bookings>;

/// The returns module at `/rent/returns`.
pub struct ReturnsModule;

impl Module for ReturnsModule {
    fn id(&self) -> &'static str {
        "rent-returns"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Returns",
            "/rent/returns",
            Access::Roles(RETURNS_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/rent/returns",
            Access::Roles(RETURNS_ROLES),
            move |_: &Params| screen(&returns_of(&screen_state), &today()),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ReturnsMsg>() else {
            return Update::Ignored;
        };
        match message {
            ReturnsMsg::Load => {
                Report::load(&returns_of(state), state, "/rent/bookings", decode);
            }
        }
        Update::Stay
    }
}

/// The returns state of this app.
pub fn returns_of(state: &AppState) -> Rc<ReturnsState> {
    state.module_state::<ReturnsState>()
}

/// Whether a booking is out and its hire ends on `day`. The server's status name is the variant's name; a
/// snake-case form is accepted too.
pub fn due_back_on(booking: &Booking, day: &str) -> bool {
    let out = matches!(
        booking.status.as_str(),
        Some("CheckedOut") | Some("checked_out")
    );
    let ends_today = booking.end.as_str().is_some_and(|end| end.starts_with(day));
    out && ends_today
}

/// The returns screen body: the checked-out bookings due back on `day`.
pub fn screen(report: &ReturnsState, day: &str) -> UITree<Msg> {
    let slot = report.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Due back today".to_string());
        c.text(format!("Bookings checked out whose hire ends on {day}."));
        c.button("Load returns").on_click(msg(ReturnsMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let due: Vec<&Booking> = list
                    .bookings
                    .iter()
                    .filter(|b| due_back_on(b, day))
                    .collect();
                if due.is_empty() {
                    c.text("Nothing is due back today.".to_string());
                }
                for booking in due {
                    c.text(format!(
                        "Booking {}: resource {}, customer {}, due back {}.",
                        plain(&booking.id),
                        plain(&booking.resource),
                        plain(&booking.customer),
                        plain(&booking.end)
                    ));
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
    })
}

/// Today's UTC date as `YYYY-MM-DD`, from the device clock.
pub fn today() -> String {
    let (y, m, d) = civil_from_days((now_unix() / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The calendar date of a day count since 1970-01-01 (proleptic Gregorian).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: ReturnsMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Bookings, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn booking(status: &str, end: &str) -> Booking {
        Booking {
            id: Value::from("b1"),
            resource: Value::from("van-1"),
            customer: Value::from("c1"),
            end: Value::from(end),
            status: Value::from(status),
        }
    }

    #[test]
    fn a_checked_out_booking_ending_today_is_due_back() {
        assert!(due_back_on(
            &booking("CheckedOut", "2026-12-15T17:00:00Z"),
            "2026-12-15"
        ));
        assert!(due_back_on(
            &booking("checked_out", "2026-12-15T09:00:00Z"),
            "2026-12-15"
        ));
    }

    #[test]
    fn a_booking_not_out_or_ending_another_day_is_not_due_back() {
        assert!(!due_back_on(
            &booking("Confirmed", "2026-12-15T17:00:00Z"),
            "2026-12-15"
        ));
        assert!(!due_back_on(
            &booking("CheckedOut", "2026-12-16T09:00:00Z"),
            "2026-12-15"
        ));
    }

    #[test]
    fn the_calendar_date_is_right_for_known_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 1_000_000_000 seconds after the epoch is 2001-09-09 01:46:40 UTC.
        assert_eq!(civil_from_days(1_000_000_000 / 86_400), (2001, 9, 9));
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
