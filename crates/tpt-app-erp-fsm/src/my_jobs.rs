//! The technician's handheld job screen (`/fsm/my-jobs`). Each job is a large card with its site, its window and its
//! status, and one button for each step the technician may take next (travel, arrived, complete, incomplete). A
//! step posts `POST /fsm/jobs/{id}/transition {to}`; on success the card's status changes in place. The server
//! limits a technician to their own jobs in `GET /fsm/jobs` and checks every transition, so this screen only offers
//! the steps the job's status allows. Parts and sign-off are not on this screen.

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

use crate::jobs::{decode, JobList};
use crate::schedule::Job;

/// Who may see their jobs. Mirrors the server's `TECH_ROLES` for `fsm`.
pub const MY_JOBS_ROLES: &[&str] = &["technician", "admin"];

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum MyJobsMsg {
    /// Load the jobs (`GET /fsm/jobs`).
    Load,
    /// Move one job to the next status (`POST /fsm/jobs/{id}/transition`).
    Move { id: String, to: &'static str },
}

/// What the last step said.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Action {
    #[default]
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// The per-app state of the step buttons: what the last step said.
pub struct JobsPost {
    pub action: Signal<Action>,
}

impl Default for JobsPost {
    fn default() -> Self {
        Self {
            action: Signal::new(Action::Idle),
        }
    }
}

/// The technician's handheld module at `/fsm/my-jobs`.
pub struct MyJobsModule;

impl Module for MyJobsModule {
    fn id(&self) -> &'static str {
        "fsm-my-jobs"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "My jobs",
            "/fsm/my-jobs",
            Access::Roles(MY_JOBS_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fsm/my-jobs",
            Access::Roles(MY_JOBS_ROLES),
            move |_: &Params| {
                let report = my_jobs_of(&screen_state);
                let action = post_of(&screen_state).action.get();
                screen(&report, &action)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<MyJobsMsg>() else {
            return Update::Ignored;
        };
        match message {
            MyJobsMsg::Load => {
                Report::load(&my_jobs_of(state), state, "/fsm/jobs", decode);
            }
            MyJobsMsg::Move { id, to } => move_job(state, id, to),
        }
        Update::Stay
    }
}

/// The technician's job list state of this app.
pub fn my_jobs_of(state: &AppState) -> Rc<Report<JobList>> {
    state.module_state::<Report<JobList>>()
}

/// The step buttons' state of this app.
pub fn post_of(state: &AppState) -> Rc<JobsPost> {
    state.module_state::<JobsPost>()
}

/// The steps a technician may take from a status, in the order the buttons show them. Matching ignores case, since
/// the server's casing for a status is not fixed here. A job with no steps left has an empty list.
pub fn next_steps(status: &str) -> &'static [&'static str] {
    match status.to_ascii_lowercase().as_str() {
        "assigned" => &["EnRoute"],
        "enroute" => &["OnSite"],
        "onsite" => &["Completed", "Incomplete"],
        _ => &[],
    }
}

/// The button label for a step.
pub fn step_label(to: &str) -> &'static str {
    match to {
        "EnRoute" => "Start travel",
        "OnSite" => "Arrived on site",
        "Completed" => "Complete job",
        "Incomplete" => "Mark incomplete",
        _ => "Next step",
    }
}

/// The request body for a step.
pub fn transition_body(to: &str) -> String {
    json!({ "to": to }).to_string()
}

/// Record a job's new status in the loaded list, so its card shows the step at once.
pub fn set_status(list: &mut JobList, id: &str, to: &str) {
    for job in list.jobs.iter_mut().filter(|job| job.id == id) {
        job.status = to.to_string();
    }
}

/// Post one step. A step already in flight is not sent again.
fn move_job(state: &AppState, id: &str, to: &'static str) {
    let post = post_of(state);
    if matches!(post.action.get(), Action::InFlight) {
        return;
    }
    post.action.set(Action::InFlight);
    let action = post.action.clone();
    let report = my_jobs_of(state);
    let job_id = id.to_string();
    call_server(
        state,
        Method::Post,
        format!("/fsm/jobs/{}/transition", percent_encode(id)),
        Some(transition_body(to)),
        move |result: Result<String, ApiError>| match result {
            Ok(_) => {
                if let Slot::Ready(mut list) = report.slot.get() {
                    set_status(&mut list, &job_id, to);
                    report.slot.set(Slot::Ready(list));
                }
                action.set(Action::Done(format!("Job {job_id} is now {to}.")));
            }
            Err(error) => {
                action.set(Action::Failed(error.user_message()));
            }
        },
    );
}

/// The technician's handheld screen body.
pub fn screen(report: &Report<JobList>, action: &Action) -> UITree<Msg> {
    let slot = report.slot.get();
    let in_flight = matches!(action, Action::InFlight);
    let action = action.clone();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "My jobs".to_string());
        c.button("Load my jobs").on_click(msg(MyJobsMsg::Load));
        match &slot {
            Slot::Ready(list) if list.jobs.is_empty() => {
                c.text("No jobs are assigned to you.".to_string());
            }
            Slot::Ready(list) => {
                for job in &list.jobs {
                    job_card(c, job, in_flight);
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
        match &action {
            Action::Idle => {}
            Action::InFlight => {
                c.text("Saving…".to_string());
            }
            Action::Done(text) => {
                c.with(ui::live_text(text));
            }
            Action::Failed(text) => {
                c.with(ui::alert(text));
            }
        }
    })
}

/// One job as a card: what it is, where and when, and the steps still open to the technician.
fn job_card(c: &mut ContainerBuilder<Msg>, job: &Job, in_flight: bool) {
    let title = if job.description.is_empty() {
        job.id.clone()
    } else {
        format!("{} ({})", job.description, job.id)
    };
    c.heading(3, title);
    c.text(format!("Site: {}", job.site));
    c.text(format!(
        "Window: {} to {}",
        job.window_start, job.window_end
    ));
    c.text(format!("Status: {}", job.status));
    c.button(format!("Log time and parts for {}", job.id))
        .on_click(Msg::Navigate(format!("/fsm/jobs/{}/log", job.id)));
    let steps = next_steps(&job.status);
    if steps.is_empty() {
        c.text("No further steps for this job.".to_string());
    }
    for to in steps {
        c.button(step_label(to).to_string())
            .on_click(msg(MyJobsMsg::Move {
                id: job.id.clone(),
                to,
            }));
    }
    if in_flight {
        c.text("A step is being saved; wait for it to finish.".to_string());
    }
}

fn msg(message: MyJobsMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> JobList {
        JobList {
            jobs: vec![Job {
                id: "j1".to_string(),
                description: "Pump service".to_string(),
                site: "Dock 3".to_string(),
                window_start: "2026-12-16T09:00:00".to_string(),
                window_end: "2026-12-16T11:00:00".to_string(),
                technician: Some("tom".to_string()),
                status: "Assigned".to_string(),
            }],
        }
    }

    #[test]
    fn each_status_offers_only_the_next_technician_steps() {
        assert_eq!(next_steps("Assigned"), &["EnRoute"]);
        assert_eq!(next_steps("enroute"), &["OnSite"]);
        assert_eq!(next_steps("OnSite"), &["Completed", "Incomplete"]);
        assert!(next_steps("Invoiced").is_empty());
        assert!(next_steps("Booked").is_empty());
    }

    #[test]
    fn every_offered_step_has_a_label() {
        for status in ["Assigned", "EnRoute", "OnSite"] {
            for to in next_steps(status) {
                assert_ne!(step_label(to), "Next step", "{to} needs its own label");
            }
        }
    }

    #[test]
    fn the_step_body_names_the_target_status() {
        let body: serde_json::Value = serde_json::from_str(&transition_body("OnSite")).unwrap();
        assert_eq!(body, json!({ "to": "OnSite" }));
    }

    #[test]
    fn a_completed_step_updates_only_that_job() {
        let mut jobs = list();
        set_status(&mut jobs, "j1", "EnRoute");
        assert_eq!(jobs.jobs[0].status, "EnRoute");
        set_status(&mut jobs, "other", "Completed");
        assert_eq!(jobs.jobs[0].status, "EnRoute");
    }
}
