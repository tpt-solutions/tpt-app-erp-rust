//! The new-booking form (`/rent/book`) with a live availability check. Before the booking can be sent, the form checks
//! the resource is free for the typed window, and it shows the bookings that clash when it is not.
//!
//! The check reads `GET /rent/availability?resource=&from=&to=`, and the booking is sent with `POST /rent/bookings`
//! as `{resource, customer, start, end}`. The booking button stays off until the last check answered free for exactly
//! the resource and window now on the form, so a change to any field needs a new check. The server still checks the
//! clash itself and answers 409, which the form shows as sent.

use std::any::Any;
use std::rc::Rc;

use serde_json::json;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::availability::{plain, Availability};

/// Who may book. Mirrors the server's `AGENT_ROLES` for `rent`.
pub const BOOK_ROLES: &[&str] = &["agent", "rental_manager", "admin"];

/// The booking form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub resource: String,
    pub customer: String,
    pub start: String,
    pub end: String,
}

impl Draft {
    /// The resource and window as one key. A check answers for this key only.
    pub fn window_key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.resource.trim(),
            self.start.trim(),
            self.end.trim()
        )
    }
}

/// What the last booking attempt said.
#[derive(Clone, Debug, PartialEq)]
pub enum BookPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum BookMsg {
    /// A form box changed. `field` is `resource`, `customer`, `start` or `end`.
    Typed { field: &'static str, text: String },
    /// Check the typed resource and window.
    Check,
    /// Send the booking if the last check answered free for this window.
    Book,
}

/// The per-app state of the booking form.
pub struct BookState {
    pub draft: Signal<Draft>,
    /// The window key the last check was asked for, so an answer for an old window is not used.
    pub asked: Signal<String>,
    pub check: Rc<Report<Availability>>,
    pub post: Signal<BookPost>,
}

impl Default for BookState {
    fn default() -> Self {
        Self {
            draft: Signal::new(Draft::default()),
            asked: Signal::new(String::new()),
            check: Rc::new(Report::default()),
            post: Signal::new(BookPost::Idle),
        }
    }
}

/// The booking form module at `/rent/book`.
pub struct BookModule;

impl Module for BookModule {
    fn id(&self) -> &'static str {
        "rent-book"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "New booking",
            "/rent/book",
            Access::Roles(BOOK_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/rent/book",
            Access::Roles(BOOK_ROLES),
            move |_: &Params| screen(&book_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<BookMsg>() else {
            return Update::Ignored;
        };
        let st = book_of(state);
        match message {
            BookMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "resource" => draft.resource = text.clone(),
                    "customer" => draft.customer = text.clone(),
                    "start" => draft.start = text.clone(),
                    _ => draft.end = text.clone(),
                }
                st.draft.set(draft);
            }
            BookMsg::Check => check(state),
            BookMsg::Book => book(state),
        }
        Update::Stay
    }
}

/// The booking form state of this app.
pub fn book_of(state: &AppState) -> Rc<BookState> {
    state.module_state::<BookState>()
}

/// Whether the booking can be sent: the last check answered free, and it was for the window now on the form.
pub fn can_book(answer: &Slot<Availability>, asked: &str, draft: &Draft) -> bool {
    matches!(answer, Slot::Ready(a) if a.free) && asked == draft.window_key()
}

fn check(state: &AppState) {
    let st = book_of(state);
    let draft = st.draft.get();
    if draft.resource.trim().is_empty()
        || draft.start.trim().is_empty()
        || draft.end.trim().is_empty()
    {
        st.asked.set(String::new());
        st.check.fail(ApiError::BadRequest(
            "Enter the resource and both ends of the window.".into(),
        ));
        return;
    }
    st.asked.set(draft.window_key());
    Report::load(
        &st.check,
        state,
        &format!(
            "/rent/availability?resource={}&from={}&to={}",
            percent_encode(draft.resource.trim()),
            percent_encode(draft.start.trim()),
            percent_encode(draft.end.trim())
        ),
        decode,
    );
}

fn book(state: &AppState) {
    let st = book_of(state);
    let draft = st.draft.get();
    if draft.resource.trim().is_empty() || draft.customer.trim().is_empty() {
        st.post.set(BookPost::Failed(
            "Enter the resource and the customer.".into(),
        ));
        return;
    }
    if !can_book(&st.check.slot.get(), &st.asked.get(), &draft) {
        st.post.set(BookPost::Failed(
            "Check that the resource is free for this window before booking.".into(),
        ));
        return;
    }
    st.post.set(BookPost::InFlight);
    let body = booking_request(&draft);
    let post = st.post.clone();
    let asked = st.asked.clone();
    call_server(
        state,
        Method::Post,
        "/rent/bookings".into(),
        Some(body),
        move |result| match result {
            Ok(_) => {
                asked.set(String::new());
                post.set(BookPost::Done("Booked.".into()));
            }
            Err(error) => post.set(BookPost::Failed(error.user_message())),
        },
    );
}

/// The booking body: `{resource, customer, start, end}`, each trimmed.
pub fn booking_request(draft: &Draft) -> String {
    json!({
        "resource": draft.resource.trim(),
        "customer": draft.customer.trim(),
        "start": draft.start.trim(),
        "end": draft.end.trim(),
    })
    .to_string()
}

/// The new-booking body: the form, with the check result when there is one.
pub fn screen(st: &BookState) -> UITree<Msg> {
    let draft = st.draft.get();
    let slot = st.check.slot.get();
    let asked = st.asked.get();
    let post = st.post.get();
    let bookable = can_book(&slot, &asked, &draft);
    let in_flight = matches!(post, BookPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "New booking".to_string());
        c.text(
            "Check the resource is free for the window before booking. The check is repeated when the resource or window changes."
                .to_string(),
        );
        let fields: [(&'static str, &str, &str); 4] = [
            ("resource", "Resource id", draft.resource.as_str()),
            ("customer", "Customer id", draft.customer.as_str()),
            ("start", "Start (date and time, UTC)", draft.start.as_str()),
            ("end", "End (date and time, UTC)", draft.end.as_str()),
        ];
        for (field, label, value) in fields {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(BookMsg::Typed { field, text }));
        }
        c.button("Check availability").on_click(msg(BookMsg::Check));
        match &slot {
            Slot::Ready(answer) if answer.free && bookable => {
                c.text("The resource is free in that window.".to_string());
            }
            Slot::Ready(answer) if answer.free => {
                c.text("The check is for a different resource or window. Check again.".to_string());
            }
            Slot::Ready(answer) => {
                c.with(ui::alert(&format!(
                    "{} booking(s) overlap that window. Choose another window or resource.",
                    answer.conflicts.len()
                )));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Booking", "Customer", "Start", "End", "Status"],
                        answer.conflicts.iter().map(|b| {
                            [
                                plain(&b.id),
                                plain(&b.customer),
                                plain(&b.start),
                                plain(&b.end),
                                plain(&b.status),
                            ]
                        }),
                    );
                }))
                .class("table-scroll");
            }
            Slot::Loading(_) => {
                c.text("Checking…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        let book = c.button("Book").on_click(msg(BookMsg::Book));
        if !bookable || in_flight {
            book.attr("disabled", "disabled");
        }
        match &post {
            BookPost::Done(text) => {
                c.with(ui::live_text(text));
            }
            BookPost::Failed(text) => {
                c.with(ui::alert(text));
            }
            BookPost::InFlight | BookPost::Idle => {}
        }
    })
}

fn msg(message: BookMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Availability, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn draft(resource: &str, start: &str, end: &str) -> Draft {
        Draft {
            resource: resource.into(),
            customer: "C1".into(),
            start: start.into(),
            end: end.into(),
        }
    }

    fn free() -> Slot<Availability> {
        Slot::Ready(Availability {
            free: true,
            conflicts: vec![],
        })
    }

    #[test]
    fn a_free_check_allows_the_booking_only_for_the_same_window() {
        let form = draft("R1", "2026-12-20T09:00:00Z", "2026-12-22T09:00:00Z");
        let asked = form.window_key();
        assert!(can_book(&free(), &asked, &form));
        let moved = draft("R1", "2026-12-21T09:00:00Z", "2026-12-22T09:00:00Z");
        assert!(
            !can_book(&free(), &asked, &moved),
            "a new start needs a new check"
        );
        let other = draft("R2", "2026-12-20T09:00:00Z", "2026-12-22T09:00:00Z");
        assert!(
            !can_book(&free(), &asked, &other),
            "a new resource needs a new check"
        );
    }

    #[test]
    fn a_clash_or_no_answer_never_allows_the_booking() {
        let form = draft("R1", "2026-12-20T09:00:00Z", "2026-12-22T09:00:00Z");
        let asked = form.window_key();
        let clash = Slot::Ready(Availability {
            free: false,
            conflicts: vec![],
        });
        assert!(!can_book(&clash, &asked, &form));
        assert!(!can_book(&Slot::Idle, &asked, &form));
        assert!(!can_book(&Slot::Idle, "", &form));
    }

    #[test]
    fn the_booking_body_is_trimmed_and_carries_the_window() {
        let form = draft(" R1 ", " 2026-12-20T09:00:00Z ", "2026-12-22T09:00:00Z");
        let body: Value = serde_json::from_str(&booking_request(&form)).unwrap();
        assert_eq!(body["resource"], "R1");
        assert_eq!(body["start"], "2026-12-20T09:00:00Z");
        assert_eq!(body["customer"], "C1");
    }

    #[test]
    fn a_malformed_check_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("nope"), Err(ApiError::Decode(_))));
    }
}
