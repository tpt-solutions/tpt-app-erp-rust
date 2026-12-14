//! The yard calendar (`/marina/yard`): the haul-outs in their storage slots over a fourteen-day window, one row per slot.
//! It reads `GET /marina/haulouts`. A haul-out holds its slot from the day it is scheduled until it is launched, so a
//! launched or cancelled haul-out is not shown. A haul-out with no slot yet is placed on the row "No slot". The grid is
//! the K13 booking grid, and it is shown as a table so each cell can be read without the picture.

use std::any::Any;
use std::collections::BTreeSet;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::kit::dates::{add_days, format_ymd, parse_ymd};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_widgets::booking::{self, Booking, BookingGrid};
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::calendar::{span, today, window};

/// Yard managers run haul-outs and the storage plan. Mirrors the server's `YARD_ROLES` for `marina`.
pub const YARD_ROLES: &[&str] = &["yard_manager", "admin"];

/// The row a haul-out with no storage slot yet is placed on.
pub const NO_SLOT: &str = "No slot";

/// One haul-out on the calendar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HaulOut {
    pub id: Value,
    pub vessel: Value,
    pub scheduled_on: String,
    #[serde(default)]
    pub storage_slot: Option<String>,
    pub status: String,
}

/// The haul-out list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HaulOuts {
    pub haulouts: Vec<HaulOut>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum YardMsg {
    /// Load the haul-outs for the window that starts on the typed date.
    Load,
    /// The start-date box changed.
    Typed(String),
}

/// The per-app state of the yard calendar.
pub struct YardState {
    pub haulouts: Rc<Report<HaulOuts>>,
    /// The start date of the window on screen. Empty means today.
    pub from: Signal<String>,
}

impl Default for YardState {
    fn default() -> Self {
        Self {
            haulouts: Rc::new(Report::default()),
            from: Signal::new(String::new()),
        }
    }
}

/// The yard calendar module at `/marina/yard`.
pub struct YardModule;

impl Module for YardModule {
    fn id(&self) -> &'static str {
        "marina-yard"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/marina/yard",
            Access::Roles(YARD_ROLES),
            move |_: &Params| screen(&yard_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<YardMsg>() else {
            return Update::Ignored;
        };
        let st = yard_of(state);
        match message {
            YardMsg::Load => Report::load(&st.haulouts, state, "/marina/haulouts", decode),
            YardMsg::Typed(text) => st.from.set(text.clone()),
        }
        Update::Stay
    }
}

/// The yard calendar state of this app.
pub fn yard_of(state: &AppState) -> Rc<YardState> {
    state.module_state::<YardState>()
}

/// Whether a haul-out still holds a storage slot.
pub fn holds_slot(status: &str) -> bool {
    !matches!(status, "Launched" | "Cancelled")
}

/// Build the calendar for a window: one row per storage slot, and each haul-out on its scheduled day.
pub fn grid_for(haulouts: &HaulOuts, from: &str) -> Result<(BookingGrid, String), String> {
    let start_text = if from.trim().is_empty() {
        today()
    } else {
        from.trim().to_string()
    };
    let (window_start, days) =
        window(&start_text).ok_or_else(|| "Enter the start date as YYYY-MM-DD.".to_string())?;
    let shown: Vec<(&HaulOut, String)> = haulouts
        .haulouts
        .iter()
        .filter(|h| holds_slot(&h.status))
        .map(|h| (h, slot_label(h)))
        .collect();
    // The storage slots in order, with the row for haul-outs not yet given a slot last.
    let slots: BTreeSet<String> = shown.iter().map(|(_, slot)| slot.clone()).collect();
    let mut resources: Vec<String> = slots
        .iter()
        .filter(|slot| slot.as_str() != NO_SLOT)
        .cloned()
        .collect();
    if slots.contains(NO_SLOT) {
        resources.push(NO_SLOT.to_string());
    }
    let mut bookings = Vec::new();
    for (haulout, slot) in &shown {
        let Some(resource) = resources.iter().position(|r| r == slot) else {
            continue;
        };
        let Some(day) = parse_ymd(&haulout.scheduled_on) else {
            continue;
        };
        let next = format_ymd(add_days(day, 1));
        let Some((start, end)) = span(&haulout.scheduled_on, &next, window_start) else {
            continue;
        };
        bookings.push(Booking {
            id: plain(&haulout.id),
            label: format!("Vessel {}", plain(&haulout.vessel)),
            resource,
            start,
            end,
        });
    }
    let grid = BookingGrid::new(resources, days, bookings)?;
    Ok((grid, start_text))
}

fn slot_label(haulout: &HaulOut) -> String {
    match haulout.storage_slot.as_deref() {
        Some(slot) if !slot.trim().is_empty() => format!("Slot {slot}"),
        _ => NO_SLOT.to_string(),
    }
}

/// The yard calendar screen.
pub fn screen(st: &YardState) -> UITree<Msg> {
    let slot = st.haulouts.slot.get();
    let from = st.from.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Yard calendar".to_string());
        c.text("Haul-outs by storage slot for fourteen days. A vessel holds its slot from the day it is scheduled until it is launched.".to_string());
        c.input(from.clone())
            .aria("label", "Start date (YYYY-MM-DD)")
            .on_input(|text| msg(YardMsg::Typed(text)));
        c.button("Show calendar").on_click(msg(YardMsg::Load));
        match &slot {
            Slot::Ready(list) => match grid_for(list, &from) {
                Ok((grid, used)) if grid.resources.is_empty() => {
                    c.text(format!("No haul-outs in the fourteen days from {used}."));
                }
                Ok((grid, used)) => {
                    c.text(format!("The window starts on {used}."));
                    c.with(booking::view::<Msg>(&grid));
                }
                Err(message) => {
                    c.with(ui::alert(&message));
                }
            },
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

fn msg(message: YardMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<HaulOuts, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn haulout(id: &str, on: &str, slot: Option<&str>, status: &str) -> HaulOut {
        HaulOut {
            id: Value::String(id.into()),
            vessel: Value::String(format!("v-{id}")),
            scheduled_on: on.into(),
            storage_slot: slot.map(str::to_string),
            status: status.into(),
        }
    }

    #[test]
    fn a_haul_out_sits_in_its_slot_on_its_scheduled_day() {
        let list = HaulOuts {
            haulouts: vec![
                haulout("h1", "2026-12-03", Some("A4"), "Scheduled"),
                haulout("h2", "2026-12-03", None, "LiftedOut"),
            ],
        };
        let (grid, _) = grid_for(&list, "2026-12-01").expect("the calendar builds");
        assert_eq!(
            grid.resources,
            vec!["Slot A4".to_string(), NO_SLOT.to_string()]
        );
        assert_eq!(
            grid.cell(0, 2).len(),
            1,
            "the slot holds the vessel on the 3rd"
        );
        assert!(grid.cell(0, 1).is_empty());
        assert_eq!(
            grid.cell(1, 2).len(),
            1,
            "a vessel with no slot yet is shown on its own row"
        );
    }

    #[test]
    fn a_launched_or_cancelled_haul_out_is_not_shown() {
        let list = HaulOuts {
            haulouts: vec![
                haulout("h1", "2026-12-03", Some("A4"), "Launched"),
                haulout("h2", "2026-12-03", Some("B1"), "Cancelled"),
            ],
        };
        let (grid, _) = grid_for(&list, "2026-12-01").expect("the calendar builds");
        assert!(grid.resources.is_empty());
        assert!(grid.bookings.is_empty());
    }

    #[test]
    fn a_haul_out_outside_the_window_is_left_off_the_calendar() {
        let list = HaulOuts {
            haulouts: vec![haulout("h1", "2027-03-01", Some("A4"), "Scheduled")],
        };
        let (grid, _) = grid_for(&list, "2026-12-01").expect("the calendar builds");
        assert!(grid.bookings.is_empty());
    }

    #[test]
    fn the_yard_manager_and_admin_may_open_the_calendar() {
        assert!(YARD_ROLES.contains(&"yard_manager"));
        assert!(!YARD_ROLES.contains(&"office"));
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
