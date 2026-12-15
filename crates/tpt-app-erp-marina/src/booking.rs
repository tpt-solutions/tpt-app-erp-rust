//! The new booking screen (`/marina/new-booking`): choose a vessel, the kind and the dates, find the berths free for
//! the whole window that take the vessel's dimensions, choose one, and request the booking. The server checks the fit and
//! the overlap again when the booking is posted; a refusal is shown as the server sends it.
//!
//! The server quotes a stored booking only (`GET /marina/bookings/{id}/quote`), so the quote is shown after the request
//! is accepted, not before. The booking is requested, not confirmed: a dockmaster confirms it on the bookings screen.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::dates::parse_ymd;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::BOOK_ROLES;

/// The booking kinds the server takes, with the labels shown for them.
pub const KINDS: &[(&str, &str)] = &[
    ("seasonal", "Seasonal"),
    ("monthly", "Monthly"),
    ("transient", "Transient (nightly)"),
];

/// One vessel on the choice list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vessel {
    pub id: Value,
    pub name: String,
    pub registration: String,
    pub length: Value,
    pub beam: Value,
    pub draft: Value,
}

/// The vessel list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Vessels {
    pub vessels: Vec<Vessel>,
}

/// One berth that is free and takes the vessel.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Berth {
    pub id: Value,
    pub name: String,
    pub dock: String,
    pub length: Value,
    pub max_beam: Value,
    pub max_draft: Value,
}

/// The free berths answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Free {
    pub berths: Vec<Berth>,
}

/// The quote for a stored booking.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Quote {
    pub units: Value,
    pub unit: String,
    pub rate: Value,
    pub total: Value,
    #[serde(default)]
    pub utilities: String,
}

/// The booking form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookingDraft {
    pub vessel: String,
    pub kind: String,
    pub start: String,
    pub end: String,
    pub berth: String,
}

/// What the last request said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Booked(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BookingMsg {
    /// Load the vessel list for the choice.
    LoadVessels,
    /// A form box or select changed. `field` is `vessel`, `kind`, `start`, `end` or `berth`.
    Typed { field: &'static str, text: String },
    /// Find the berths free for the window that take the chosen vessel.
    FindBerths,
    /// Request the booking on the form.
    Book,
}

/// The per-app state of the booking screen.
pub struct BookingState {
    pub vessels: Rc<Report<Vessels>>,
    pub free: Rc<Report<Free>>,
    pub draft: Signal<BookingDraft>,
    pub post: Signal<Post>,
}

impl Default for BookingState {
    fn default() -> Self {
        Self {
            vessels: Rc::new(Report::default()),
            free: Rc::new(Report::default()),
            draft: Signal::new(BookingDraft::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The new booking module at `/marina/new-booking`.
pub struct BookingModule;

impl Module for BookingModule {
    fn id(&self) -> &'static str {
        "marina-booking"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/marina/new-booking",
            Access::Roles(BOOK_ROLES),
            move |_: &Params| screen(&booking_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BookingMsg>() else {
            return Update::Ignored;
        };
        let st = booking_of(state);
        match message {
            BookingMsg::LoadVessels => {
                Report::load(&st.vessels, state, "/marina/vessels", decode_vessels);
            }
            BookingMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "vessel" => draft.vessel = text.clone(),
                    "kind" => draft.kind = text.clone(),
                    "start" => draft.start = text.clone(),
                    "end" => draft.end = text.clone(),
                    _ => draft.berth = text.clone(),
                }
                // A new vessel, window or kind means the old berth list no longer applies.
                if *field != "berth" {
                    draft.berth.clear();
                    st.free.slot.set(Slot::Idle);
                }
                st.draft.set(draft);
            }
            BookingMsg::FindBerths => match search_path(state, &st.draft.get()) {
                Ok(path) => {
                    Report::load(&st.free, state, &path, decode_free);
                    st.post.set(Post::Idle);
                }
                Err(message) => st.post.set(Post::Failed(message)),
            },
            BookingMsg::Book => match booking_request(&st.draft.get()) {
                Ok(body) => send(state, body),
                Err(message) => st.post.set(Post::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The booking state of this app.
pub fn booking_of(state: &AppState) -> Rc<BookingState> {
    state.module_state::<BookingState>()
}

/// Request the booking, then read its quote and show it with the request's outcome.
fn send(state: &AppState, body: String) {
    let st = booking_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let quote_state = state.clone();
    call_server(
        state,
        Method::Post,
        "/marina/bookings".to_string(),
        Some(body),
        move |result| match result {
            Ok(text) => {
                let Some(id) = booked_id(&text) else {
                    post.set(Post::Failed("The server did not name the booking.".into()));
                    return;
                };
                let quote_post = post.clone();
                call_server(
                    &quote_state,
                    Method::Get,
                    format!("/marina/bookings/{}/quote", percent_encode(&id)),
                    None,
                    move |quote| match quote {
                        Ok(text) => quote_post.set(Post::Booked(quoted_text(&text))),
                        Err(_) => quote_post.set(Post::Booked(
                            "Booking requested. The quote could not be read; see the booking."
                                .into(),
                        )),
                    },
                );
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The id of the booking the server made, from its answer.
pub fn booked_id(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let id = plain(value.get("id")?);
    (!id.is_empty()).then_some(id)
}

/// The text shown after a booking is requested and quoted.
pub fn quoted_text(body: &str) -> String {
    match serde_json::from_str::<Quote>(body) {
        Ok(quote) => format!(
            "Booking requested: {} {} at {}, total {}. Utilities: {}.",
            plain(&quote.units),
            quote.unit,
            money_text(&quote.rate),
            money_text(&quote.total),
            quote.utilities
        ),
        Err(_) => "Booking requested.".to_string(),
    }
}

/// The find-berths path for the window and the chosen vessel's dimensions. Checks the form first, so a bad window or
/// no vessel sends nothing.
pub fn search_path(state: &AppState, draft: &BookingDraft) -> Result<String, String> {
    let vessel = chosen_vessel(state, draft)?;
    let (start, end) = window(draft)?;
    Ok(format!(
        "/marina/berths/availability?from={}&to={}&loa={}&beam={}&draft={}",
        percent_encode(start),
        percent_encode(end),
        percent_encode(&plain(&vessel.length)),
        percent_encode(&plain(&vessel.beam)),
        percent_encode(&plain(&vessel.draft)),
    ))
}

/// Check the booking form and build the body. A vessel, a kind, a berth, and a window of two real dates with the end
/// after the start are needed before anything is sent.
pub fn booking_request(draft: &BookingDraft) -> Result<String, String> {
    if draft.vessel.trim().is_empty() {
        return Err("Choose the vessel.".into());
    }
    if !KINDS.iter().any(|(value, _)| *value == draft.kind) {
        return Err("Choose the kind of booking.".into());
    }
    window(draft)?;
    let berth = draft.berth.trim();
    if berth.is_empty() {
        return Err("Find the free berths and choose one.".into());
    }
    Ok(json!({
        "berth": berth,
        "vessel": draft.vessel.trim(),
        "kind": draft.kind,
        "start": draft.start.trim(),
        "end": draft.end.trim(),
    })
    .to_string())
}

fn window(draft: &BookingDraft) -> Result<(&str, &str), String> {
    let start = draft.start.trim();
    let end = draft.end.trim();
    if parse_ymd(start).is_none() || parse_ymd(end).is_none() {
        return Err("Enter the start and end as YYYY-MM-DD.".into());
    }
    // Both are real YYYY-MM-DD dates, so their text sorts in date order.
    if end <= start {
        return Err("The end must be after the start.".into());
    }
    Ok((start, end))
}

fn chosen_vessel(state: &AppState, draft: &BookingDraft) -> Result<Vessel, String> {
    let Slot::Ready(list) = booking_of(state).vessels.slot.get() else {
        return Err("Load the vessels first.".into());
    };
    list.vessels
        .into_iter()
        .find(|v| plain(&v.id) == draft.vessel)
        .ok_or_else(|| "Choose the vessel from the list.".to_string())
}

/// The booking form: the vessel, kind and dates, the free berths for them, and the request.
pub fn screen(st: &BookingState) -> UITree<Msg> {
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "New booking".to_string());
        c.button("Load vessels")
            .on_click(msg(BookingMsg::LoadVessels));
        match st.vessels.slot.get() {
            Slot::Ready(list) if list.vessels.is_empty() => {
                c.text("No vessels are on file yet.".to_string());
            }
            Slot::Ready(list) => {
                let options = std::iter::once(("".to_string(), "Choose a vessel".to_string()))
                    .chain(
                        list.vessels
                            .iter()
                            .map(|v| (plain(&v.id), format!("{} ({})", v.name, v.registration))),
                    );
                c.select(options, draft.vessel.clone())
                    .aria("label", "Vessel")
                    .on_input(|text| {
                        msg(BookingMsg::Typed {
                            field: "vessel",
                            text,
                        })
                    });
            }
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        let kinds = std::iter::once(("".to_string(), "Choose a kind".to_string()))
            .chain(KINDS.iter().map(|(v, l)| (v.to_string(), l.to_string())));
        c.select(kinds, draft.kind.clone())
            .aria("label", "Kind of booking")
            .on_input(|text| {
                msg(BookingMsg::Typed {
                    field: "kind",
                    text,
                })
            });
        for (field, label, value) in [
            ("start", "Start (YYYY-MM-DD)", draft.start.as_str()),
            (
                "end",
                "End, the day after the last night (YYYY-MM-DD)",
                draft.end.as_str(),
            ),
        ] {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(BookingMsg::Typed { field, text }));
        }
        c.button("Find free berths")
            .on_click(msg(BookingMsg::FindBerths));
        match st.free.slot.get() {
            Slot::Ready(free) if free.berths.is_empty() => {
                c.text("No berth is free for these dates that takes this vessel.".to_string());
            }
            Slot::Ready(free) => {
                let options = std::iter::once(("".to_string(), "Choose a berth".to_string()))
                    .chain(free.berths.iter().map(|b| {
                        (
                            plain(&b.id),
                            format!(
                                "{} ({}): up to {} m long, {} m beam, {} m draft",
                                b.name,
                                b.dock,
                                plain(&b.length),
                                plain(&b.max_beam),
                                plain(&b.max_draft)
                            ),
                        )
                    }));
                c.select(options, draft.berth.clone())
                    .aria("label", "Berth")
                    .on_input(|text| {
                        msg(BookingMsg::Typed {
                            field: "berth",
                            text,
                        })
                    });
            }
            Slot::Loading(_) => {
                c.text("Looking for free berths…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        let request = c.button("Request booking").on_click(msg(BookingMsg::Book));
        if in_flight {
            request.attr("disabled", "disabled");
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Booked(text) => {
                c.with(ui::live_text(&text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

/// A money value from the server as display text, or its raw text if it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => plain(value),
    }
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: BookingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_vessels(text: &str) -> Result<Vessels, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_free(text: &str) -> Result<Free, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(vessel: &str, kind: &str, start: &str, end: &str, berth: &str) -> BookingDraft {
        BookingDraft {
            vessel: vessel.into(),
            kind: kind.into(),
            start: start.into(),
            end: end.into(),
            berth: berth.into(),
        }
    }

    #[test]
    fn a_booking_sends_the_vessel_berth_kind_and_window() {
        let body: Value = serde_json::from_str(
            &booking_request(&draft("v1", "transient", "2026-12-20", "2026-12-23", "b4"))
                .expect("sent"),
        )
        .unwrap();
        assert_eq!(body["berth"], json!("b4"));
        assert_eq!(body["vessel"], json!("v1"));
        assert_eq!(body["kind"], json!("transient"));
        assert_eq!(body["start"], json!("2026-12-20"));
        assert_eq!(body["end"], json!("2026-12-23"));
    }

    #[test]
    fn a_booking_without_a_berth_a_kind_or_a_real_window_sends_nothing() {
        assert!(
            booking_request(&draft("v1", "transient", "2026-12-20", "2026-12-23", "")).is_err()
        );
        assert!(booking_request(&draft("v1", "", "2026-12-20", "2026-12-23", "b4")).is_err());
        assert!(
            booking_request(&draft("", "transient", "2026-12-20", "2026-12-23", "b4")).is_err()
        );
        assert!(
            booking_request(&draft("v1", "transient", "2026-12-23", "2026-12-20", "b4")).is_err()
        );
        assert!(
            booking_request(&draft("v1", "transient", "2026-02-30", "2026-03-02", "b4")).is_err()
        );
    }

    #[test]
    fn the_quote_after_the_request_says_what_the_stay_costs() {
        let text = r#"{"units":3,"unit":"nights","rate":{"amount":"120","currency":"USD"},"utilities":"billed on the billing run","tax":{"amount":"0","currency":"USD"},"total":{"amount":"360","currency":"USD"}}"#;
        assert_eq!(
            quoted_text(text),
            "Booking requested: 3 nights at 120.00 USD, total 360.00 USD. Utilities: billed on the billing run."
        );
        assert_eq!(quoted_text("not json"), "Booking requested.");
    }

    #[test]
    fn the_booked_id_is_read_from_the_answer() {
        assert_eq!(booked_id(r#"{"id":"bk1"}"#), Some("bk1".to_string()));
        assert_eq!(booked_id(r#"{"id":""}"#), None);
        assert_eq!(booked_id("not json"), None);
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_free("not json"), Err(ApiError::Decode(_))));
        assert!(matches!(
            decode_vessels("not json"),
            Err(ApiError::Decode(_))
        ));
    }
}
