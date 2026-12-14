//! The weekly timesheet (`/psa/timesheet`): the signed-in consultant's hours for each task, one box per day of the week
//! starting on a Monday. Each box saves on its own: a box with no entry yet creates one (`POST /psa/time-entries`), and a
//! box that already has one updates it (`PUT /psa/time-entries/{id}`). The screen checks each figure is a number from 0 to
//! 24 before it is sent. A locked or approved week is refused by the server and its text is shown as sent. The week is
//! submitted with `POST /psa/timesheets/{week}/submit`.

use std::any::Any;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{now_unix, Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::dates::{
    add_days, day_of_unix, format_ymd, monday_on_or_before, parse_ymd,
};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who records time. Mirrors the server's `CONSULTANT` roles for `psa`.
pub const CONSULTANT_ROLES: &[&str] = &["consultant", "admin"];

/// The day names, Monday first.
pub const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// One task a consultant may book time to.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Task {
    pub id: Value,
    pub project: Value,
    pub name: String,
}

/// The task list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tasks {
    pub tasks: Vec<Task>,
}

/// One entry of time. Only the fields the grid reads.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entry {
    pub id: Value,
    pub task: Value,
    pub date: String,
    pub hours: Value,
}

/// The entry list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entries {
    pub entries: Vec<Entry>,
}

/// What the last save or submit said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum TimesheetMsg {
    /// Load the tasks and the entries of the week on screen.
    Load,
    /// The week box changed (any day of the week, `YYYY-MM-DD`).
    Week(String),
    /// A day box changed. `key` is `task|date`.
    Typed { key: String, text: String },
    /// Save one day's box for a task.
    Save { task: String, date: String },
    /// Submit the week on screen.
    Submit,
}

/// The per-app state of the weekly timesheet.
pub struct TimesheetState {
    pub tasks: Rc<Report<Tasks>>,
    pub entries: Rc<Report<Entries>>,
    /// The week the user chose. Empty means the current week.
    pub week: Signal<String>,
    /// What each day box holds as typed, by `task|date`.
    pub typed: Signal<BTreeMap<String, String>>,
    pub post: Signal<Post>,
}

impl Default for TimesheetState {
    fn default() -> Self {
        Self {
            tasks: Rc::new(Report::default()),
            entries: Rc::new(Report::default()),
            week: Signal::new(String::new()),
            typed: Signal::new(BTreeMap::new()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The weekly timesheet module at `/psa/timesheet`.
pub struct TimesheetModule;

impl Module for TimesheetModule {
    fn id(&self) -> &'static str {
        "psa-timesheet"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/psa/timesheet",
            Access::SignedIn,
            move |_: &Params| {
                let can_record = screen_state
                    .session
                    .current()
                    .is_some_and(|s| s.has_any_role(CONSULTANT_ROLES));
                screen(&timesheet_of(&screen_state), can_record)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<TimesheetMsg>() else {
            return Update::Ignored;
        };
        let st = timesheet_of(state);
        match message {
            TimesheetMsg::Load => load(state),
            TimesheetMsg::Week(text) => st.week.set(text.clone()),
            TimesheetMsg::Typed { key, text } => {
                let mut typed = st.typed.get();
                typed.insert(key.clone(), text.clone());
                st.typed.set(typed);
            }
            TimesheetMsg::Save { task, date } => save(state, task, date),
            TimesheetMsg::Submit => submit(state),
        }
        Update::Stay
    }
}

/// The timesheet state of this app.
pub fn timesheet_of(state: &AppState) -> Rc<TimesheetState> {
    state.module_state::<TimesheetState>()
}

/// The Monday of the week on screen: the typed date's week, or the current week when none is typed.
pub fn week_start(typed: &str) -> Option<i64> {
    let text = typed.trim();
    if text.is_empty() {
        return Some(monday_on_or_before(day_of_unix(now_unix())));
    }
    parse_ymd(text).map(monday_on_or_before)
}

/// The seven dates of a week, Monday first, as `YYYY-MM-DD`.
pub fn week_dates(monday: i64) -> Vec<String> {
    (0..7).map(|n| format_ymd(add_days(monday, n))).collect()
}

fn load(state: &AppState) {
    let st = timesheet_of(state);
    Report::load(&st.tasks, state, "/psa/tasks", decode_tasks);
    Report::load(&st.entries, state, "/psa/time-entries", decode_entries);
}

/// The key of one day box.
pub fn cell_key(task: &str, date: &str) -> String {
    format!("{task}|{date}")
}

/// Check one day box and build its request. An empty or out-of-range figure is refused here and nothing is sent. An
/// existing entry for the task and day is updated; otherwise a new entry is created.
pub fn cell_request(
    task: &str,
    date: &str,
    typed: &str,
    existing: Option<&str>,
) -> Result<(Method, String, String), String> {
    let text = typed.trim();
    let hours = match text.parse::<f64>() {
        Ok(value) if value.is_finite() && (0.0..=24.0).contains(&value) => text.to_string(),
        _ => return Err("Enter the hours for the day as a number from 0 to 24.".into()),
    };
    match existing {
        Some(id) => Ok((
            Method::Put,
            format!("/psa/time-entries/{}", percent_encode(id)),
            json!({ "hours": hours }).to_string(),
        )),
        None => Ok((
            Method::Post,
            "/psa/time-entries".to_string(),
            json!({ "task": task, "date": date, "hours": hours }).to_string(),
        )),
    }
}

/// The id of the entry on a task and day, if one exists.
pub fn entry_for<'a>(entries: &'a Entries, task: &str, date: &str) -> Option<&'a Entry> {
    entries
        .entries
        .iter()
        .find(|e| plain(&e.task) == task && e.date == date)
}

/// The hours on a task and day as the server holds them, or empty when there is no entry.
fn saved_hours(entries: &Entries, task: &str, date: &str) -> String {
    entry_for(entries, task, date)
        .map(|e| plain(&e.hours))
        .unwrap_or_default()
}

fn save(state: &AppState, task: &str, date: &str) {
    let st = timesheet_of(state);
    let key = cell_key(task, date);
    let typed = st.typed.get().get(&key).cloned().unwrap_or_default();
    let existing = st
        .entries
        .ready()
        .and_then(|list| entry_for(&list, task, date).map(|e| plain(&e.id)));
    let (method, path, body) = match cell_request(task, date, &typed, existing.as_deref()) {
        Ok(request) => request,
        Err(message) => {
            st.post.set(Post::Failed(message));
            return;
        }
    };
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let done = format!("Saved {} hours on {date}.", typed.trim());
    call_server(
        state,
        method,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(done));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

fn submit(state: &AppState) {
    let st = timesheet_of(state);
    let Some(monday) = week_start(&st.week.get()) else {
        st.post
            .set(Post::Failed("Enter the week as a date, YYYY-MM-DD.".into()));
        return;
    };
    let week = format_ymd(monday);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let path = format!("/psa/timesheets/{}/submit", percent_encode(&week));
    call_server(
        state,
        Method::Post,
        path,
        None,
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(format!("Submitted the week of {week}.")));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The weekly timesheet screen. A user who cannot record time sees the week but no boxes to change.
pub fn screen(st: &TimesheetState, can_record: bool) -> UITree<Msg> {
    let tasks = st.tasks.slot.get();
    let entries = st.entries.slot.get();
    let typed = st.typed.get();
    let post = st.post.get();
    let week_text = st.week.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Timesheet".to_string());
        c.input(week_text.clone())
            .aria("label", "Any date in the week (YYYY-MM-DD)")
            .on_input(|text| msg(TimesheetMsg::Week(text)));
        c.button("Show week").on_click(msg(TimesheetMsg::Load));
        let Some(monday) = week_start(&week_text) else {
            c.with(ui::alert("Enter the week as a date, YYYY-MM-DD."));
            return;
        };
        let dates = week_dates(monday);
        c.heading(3, format!("Week of {}", dates[0]));
        match (&tasks, &entries) {
            (Slot::Ready(list), Slot::Ready(_)) if list.tasks.is_empty() => {
                c.text("No tasks to book time to yet.".to_string());
            }
            (Slot::Ready(list), Slot::Ready(log)) => {
                let total: f64 = log
                    .entries
                    .iter()
                    .filter(|e| dates.contains(&e.date))
                    .filter_map(|e| plain(&e.hours).parse::<f64>().ok())
                    .sum();
                c.text(format!("Total {total} hours this week."));
                for task in &list.tasks {
                    let id = plain(&task.id);
                    c.heading(4, task.name.clone());
                    for (n, date) in dates.iter().enumerate() {
                        let key = cell_key(&id, date);
                        let value = typed
                            .get(&key)
                            .cloned()
                            .unwrap_or_else(|| saved_hours(log, &id, date));
                        let label = format!("Hours on {} {date} for {}", DAY_NAMES[n], task.name);
                        if can_record {
                            c.input(value).aria("label", label.clone()).on_input({
                                let key = key.clone();
                                move |text| {
                                    msg(TimesheetMsg::Typed {
                                        key: key.clone(),
                                        text,
                                    })
                                }
                            });
                            let save = c
                                .button(format!("Save {} {date} for {}", DAY_NAMES[n], task.name))
                                .on_click(msg(TimesheetMsg::Save {
                                    task: id.clone(),
                                    date: date.clone(),
                                }));
                            if in_flight {
                                save.attr("disabled", "disabled");
                            }
                        } else {
                            c.text(format!("{}: {value}", label));
                        }
                    }
                }
                if can_record {
                    let submit = c
                        .button("Submit this week")
                        .on_click(msg(TimesheetMsg::Submit));
                    if in_flight {
                        submit.attr("disabled", "disabled");
                    }
                }
            }
            (Slot::Failed(error), _) | (_, Slot::Failed(error)) => {
                c.with(ui::alert(&error.user_message()));
            }
            (Slot::Loading(_), _) | (_, Slot::Loading(_)) => {
                c.text("Loading…".to_string());
            }
            _ => {
                c.text("Show the week to load your tasks and hours.".to_string());
            }
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(text) => {
                c.with(ui::live_text(&text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(&text));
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

fn msg(message: TimesheetMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_tasks(text: &str) -> Result<Tasks, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_entries(text: &str) -> Result<Entries, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_is_seven_dates_from_its_monday() {
        use tpt_app_erp_core::kit::dates::weekday;
        // 2026-12-15 is a Tuesday; its week starts on Monday 2026-12-14.
        let tuesday = parse_ymd("2026-12-15").unwrap();
        let dates = week_dates(monday_on_or_before(tuesday));
        assert_eq!(dates.len(), 7);
        assert_eq!(dates[0], "2026-12-14");
        assert_eq!(dates[6], "2026-12-20");
        assert_eq!(weekday(parse_ymd(&dates[0]).unwrap()), 0);
    }

    #[test]
    fn a_typed_date_picks_its_own_week_and_a_bad_one_is_refused() {
        let monday = week_start("2026-12-18").expect("a date gives a week");
        assert_eq!(format_ymd(monday), "2026-12-14");
        assert!(week_start("18/12/2026").is_none());
    }

    #[test]
    fn a_new_day_box_creates_an_entry_and_an_existing_one_is_updated() {
        let (method, path, body) = cell_request("t1", "2026-12-14", " 7.5 ", None).expect("sent");
        assert_eq!(method, Method::Post);
        assert_eq!(path, "/psa/time-entries");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "task": "t1", "date": "2026-12-14", "hours": "7.5" })
        );

        let (method, path, body) = cell_request("t1", "2026-12-14", "8", Some("e9")).expect("sent");
        assert_eq!(method, Method::Put);
        assert_eq!(path, "/psa/time-entries/e9");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({ "hours": "8" })
        );
    }

    #[test]
    fn hours_must_be_a_number_from_zero_to_twenty_four() {
        assert!(cell_request("t1", "2026-12-14", "lots", None).is_err());
        assert!(cell_request("t1", "2026-12-14", "25", None).is_err());
        assert!(cell_request("t1", "2026-12-14", "-1", None).is_err());
        assert!(cell_request("t1", "2026-12-14", "", None).is_err());
        assert!(cell_request("t1", "2026-12-14", "0", None).is_ok());
    }

    #[test]
    fn the_entry_for_a_task_and_day_is_found_by_both() {
        let text = r#"{"entries":[{"id":"e1","task":"t1","consultant":"ana","date":"2026-12-14","hours":"7.5","note":"","timesheet":"s1","billed":false}]}"#;
        let list = decode_entries(text).expect("the server shape decodes");
        assert_eq!(saved_hours(&list, "t1", "2026-12-14"), "7.5");
        assert_eq!(saved_hours(&list, "t1", "2026-12-15"), "");
        assert_eq!(
            plain(&entry_for(&list, "t1", "2026-12-14").unwrap().id),
            "e1"
        );
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_tasks("not json"), Err(ApiError::Decode(_))));
    }
}
