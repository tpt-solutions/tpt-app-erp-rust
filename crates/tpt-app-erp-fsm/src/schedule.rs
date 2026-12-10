//! The day board (`/fsm/schedule`): one day's jobs by technician, and the jobs not yet assigned.
//!
//! The server reads `GET /fsm/schedule?day=YYYY-MM-DD` and returns `{day, by_technician, unassigned}`.
//! A dispatcher assigns an unassigned job with `POST /fsm/jobs/{id}/assign`. The server runs the
//! double-booking check and answers 409 when the technician is already busy in that window; that
//! message is shown as the server sends it through core's conflict wording.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use serde::Deserialize;
use serde_json::json;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read the board and assign jobs. Mirrors `DISPATCH_ROLES` on the server.
const DISPATCH: &[&str] = &["dispatcher", "admin"];

/// A job on the board. Only the fields the board shows are read.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Job {
    pub id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub window_start: String,
    #[serde(default)]
    pub window_end: String,
    #[serde(default)]
    pub technician: Option<String>,
    #[serde(default)]
    pub status: String,
}

/// One day's board, as the server returns it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Board {
    pub day: String,
    pub by_technician: BTreeMap<String, Vec<Job>>,
    pub unassigned: Vec<Job>,
}

/// The loaded board, or why there is none.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading,
    Ready(Board),
    Failed(String),
}

/// Where the last assignment stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    /// The technician the job went to.
    Done(String),
    Failed(String),
}

/// A change the board asks for. Sent as [`Msg::Module`] and applied in `update`.
#[derive(Clone, Debug)]
pub enum ScheduleMsg {
    Day(String),
    Load,
    /// The technician typed for an unassigned job: (job id, technician).
    TechnicianFor(String, String),
    Assign(String),
}

/// The board's state for the session.
pub struct ScheduleState {
    pub day: Signal<String>,
    pub board: Signal<Slot>,
    /// The technician typed for each unassigned job, keyed by job id.
    pub technicians: Signal<HashMap<String, String>>,
    pub post: Signal<Post>,
    in_flight: RefCell<bool>,
}

impl Default for ScheduleState {
    fn default() -> Self {
        Self {
            day: Signal::new(String::new()),
            board: Signal::new(Slot::Idle),
            technicians: Signal::new(HashMap::new()),
            post: Signal::new(Post::Idle),
            in_flight: RefCell::new(false),
        }
    }
}

/// Whether the text is a calendar day written `YYYY-MM-DD`. The server checks it again; this only
/// stops a malformed day being sent.
pub fn valid_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let month: u32 = text[5..7].parse().unwrap_or(0);
    let day: u32 = text[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// The `HH:MM` part of a server timestamp such as `2026-12-11T09:00:00`.
pub fn clock(timestamp: &str) -> &str {
    timestamp.get(11..16).unwrap_or("")
}

fn decode(text: &str) -> Result<Board, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Load the board for the typed day (`GET /fsm/schedule?day=`).
pub fn load(state: &AppState, sched: &Rc<ScheduleState>) {
    let day = sched.day.get();
    if !valid_day(&day) {
        sched
            .board
            .set(Slot::Failed("Enter the day as YYYY-MM-DD.".into()));
        return;
    }
    sched.board.set(Slot::Loading);
    let slot = sched.board.clone();
    call_server(
        state,
        Method::Get,
        format!("/fsm/schedule?day={day}"),
        None,
        move |result| {
            slot.set(match result.and_then(|text| decode(&text)) {
                Ok(board) => Slot::Ready(board),
                Err(error) => Slot::Failed(error.user_message()),
            });
        },
    );
}

/// Assign the job to the technician typed for it, then reload the board. Ignored while one
/// assignment is in flight.
pub fn assign(state: &AppState, sched: &Rc<ScheduleState>, job_id: &str) {
    if *sched.in_flight.borrow() {
        return;
    }
    let technician = sched
        .technicians
        .get()
        .get(job_id)
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    if technician.is_empty() {
        sched
            .post
            .set(Post::Failed("Enter a technician id first.".into()));
        return;
    }
    *sched.in_flight.borrow_mut() = true;
    sched.post.set(Post::InFlight);
    let path = format!(
        "/fsm/jobs/{}/assign",
        tpt_app_erp_core::auth::pkce::percent_encode(job_id)
    );
    let body = json!({ "technician": technician }).to_string();
    let guard = sched.clone();
    let post = sched.post.clone();
    let shown = technician.clone();
    let state_for_reload = state.clone();
    call_server(state, Method::Post, path, Some(body), move |result| {
        *guard.in_flight.borrow_mut() = false;
        match result {
            Ok(_) => {
                post.set(Post::Done(shown));
                load(&state_for_reload, &guard);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        }
    });
}

/// Wrap a board message for the shell.
fn msg(message: ScheduleMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// The day board screen.
pub fn screen(sched: &ScheduleState) -> UITree<Msg> {
    let day = sched.day.get();
    let board = sched.board.get();
    let technicians = sched.technicians.get();
    let post = sched.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Day board".to_string());
        c.text("Jobs on one day, by technician. Assign the unassigned jobs below.".to_string());
        c.input(day)
            .aria("label", "Day (YYYY-MM-DD)")
            .on_input(|v| msg(ScheduleMsg::Day(v)));
        c.button("Load day").on_click(msg(ScheduleMsg::Load));
        match board {
            Slot::Idle => {}
            Slot::Loading => {
                c.text("Loading the day.".to_string());
            }
            Slot::Failed(message) => {
                c.with(ui::alert(&message));
            }
            Slot::Ready(board) => {
                for (name, jobs) in &board.by_technician {
                    c.heading(3, name.clone());
                    for job in jobs {
                        c.text(job_line(job));
                    }
                }
                c.heading(3, "Unassigned".to_string());
                if board.unassigned.is_empty() {
                    c.text("No unassigned jobs.".to_string());
                }
                for job in &board.unassigned {
                    c.text(job_line(job));
                    let typed = technicians.get(&job.id).cloned().unwrap_or_default();
                    let id = job.id.clone();
                    c.input(typed.clone())
                        .aria("label", format!("Technician for job {}", job.id))
                        .on_input({
                            let id = id.clone();
                            move |v| msg(ScheduleMsg::TechnicianFor(id.clone(), v))
                        });
                    let assign_button = c.button("Assign").on_click(msg(ScheduleMsg::Assign(id)));
                    if typed.trim().is_empty() || in_flight {
                        assign_button.attr("disabled", "disabled");
                    }
                }
            }
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(technician) => {
                c.with(ui::live_text(&format!("Assigned the job to {technician}.")));
            }
            Post::Failed(message) => {
                c.with(ui::alert(&message));
            }
        }
    })
}

fn job_line(job: &Job) -> String {
    let who = job
        .technician
        .clone()
        .unwrap_or_else(|| "unassigned".into());
    format!(
        "{}-{} {} at {} ({}, {})",
        clock(&job.window_start),
        clock(&job.window_end),
        job.description,
        job.site,
        job.status,
        who
    )
}

/// The day board part of the field service module. Its screen is `/fsm/schedule`.
pub struct ScheduleModule;

fn schedule_of(state: &AppState) -> Rc<ScheduleState> {
    state.module_state::<ScheduleState>()
}

impl Module for ScheduleModule {
    fn id(&self) -> &'static str {
        "fsm-schedule"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Day board",
            "/fsm/schedule",
            Access::Roles(DISPATCH),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let board_state = state.clone();
        vec![Screen::new(
            "/fsm/schedule",
            Access::Roles(DISPATCH),
            move |_: &Params| screen(&schedule_of(&board_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ScheduleMsg>() else {
            return Update::Ignored;
        };
        let sched = schedule_of(state);
        match message.clone() {
            ScheduleMsg::Day(value) => sched.day.set(value),
            ScheduleMsg::Load => load(state, &sched),
            ScheduleMsg::TechnicianFor(job, value) => {
                let mut all = sched.technicians.get();
                all.insert(job, value);
                sched.technicians.set(all);
            }
            ScheduleMsg::Assign(job) => assign(state, &sched, &job),
        }
        Update::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_checked_before_it_is_sent() {
        assert!(valid_day("2026-12-11"));
        assert!(!valid_day("2026-13-11"));
        assert!(!valid_day("2026-12-32"));
        assert!(!valid_day("11/12/2026"));
        assert!(!valid_day("2026-1-11"));
        assert!(!valid_day(""));
    }

    #[test]
    fn the_clock_is_read_from_a_server_timestamp() {
        assert_eq!(clock("2026-12-11T09:30:00"), "09:30");
        assert_eq!(clock("short"), "");
    }

    #[test]
    fn a_board_decodes_with_its_groups() {
        let text = r#"{"day":"2026-12-11","by_technician":{"ana":[{"id":"j1","customer":"c1","site":"s1","description":"Boiler service","window_start":"2026-12-11T09:00:00","window_end":"2026-12-11T10:00:00","technician":"ana","status":"Assigned","labour_rate":{"amount":"90","currency":"USD"}}]},"unassigned":[{"id":"j2","description":"Leak","site":"s2","window_start":"2026-12-11T13:00:00","window_end":"2026-12-11T14:00:00","technician":null,"status":"Booked"}]}"#;
        let board = decode(text).unwrap();
        assert_eq!(board.by_technician["ana"][0].description, "Boiler service");
        assert_eq!(board.unassigned[0].id, "j2");
        assert_eq!(
            job_line(&board.unassigned[0]),
            "13:00-14:00 Leak at s2 (Booked, unassigned)"
        );
    }

    #[test]
    fn the_board_renders_accessibly_with_an_unassigned_job() {
        use tpt_appfront::test::{assert_accessible, text_of, walk};
        let sched = ScheduleState::default();
        sched.board.set(Slot::Ready(Board {
            day: "2026-12-11".into(),
            by_technician: BTreeMap::new(),
            unassigned: vec![Job {
                id: "j2".into(),
                description: "Leak".into(),
                site: "s2".into(),
                window_start: "2026-12-11T13:00:00".into(),
                window_end: "2026-12-11T14:00:00".into(),
                technician: None,
                status: "Booked".into(),
            }],
        }));
        let ui = screen(&sched);
        assert_accessible(&ui);
        let texts: Vec<String> = walk(&ui)
            .into_iter()
            .filter_map(text_of)
            .map(str::to_string)
            .collect();
        assert!(texts.iter().any(|t| t == "Unassigned"));
    }
}
