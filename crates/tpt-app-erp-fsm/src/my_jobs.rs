//! The technician's job list (`/fsm/my-jobs`): the jobs assigned to the signed-in technician, one line each. The
//! server already limits a technician to their own jobs in `GET /fsm/jobs`; this screen only reads it. The
//! handheld layout (time, parts and sign-off per job) is not built here: those are the job detail's actions.

use std::any::Any;
use std::rc::Rc;

use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::jobs::{decode, job_text, JobList};

/// Who may see their jobs. Mirrors the server's `TECH_ROLES` for `fsm`.
pub const MY_JOBS_ROLES: &[&str] = &["technician", "admin"];

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum MyJobsMsg {
    /// Load the jobs (`GET /fsm/jobs`).
    Load,
}

/// The technician's list module at `/fsm/my-jobs`.
pub struct MyJobsModule;

impl Module for MyJobsModule {
    fn id(&self) -> &'static str {
        "fsm-my-jobs"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new("My jobs", "/fsm/my-jobs", Access::Roles(MY_JOBS_ROLES))]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fsm/my-jobs",
            Access::Roles(MY_JOBS_ROLES),
            move |_: &Params| screen(&my_jobs_of(&screen_state)),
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
        }
        Update::Stay
    }
}

/// The technician's list state of this app.
pub fn my_jobs_of(state: &AppState) -> Rc<Report<JobList>> {
    state.module_state::<Report<JobList>>()
}

/// The technician's list body.
pub fn screen(report: &Report<JobList>) -> UITree<Msg> {
    let slot = report.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "My jobs".to_string());
        c.button("Load my jobs").on_click(msg(MyJobsMsg::Load));
        match &slot {
            Slot::Ready(list) if list.jobs.is_empty() => {
                c.text("No jobs are assigned to you.".to_string());
            }
            Slot::Ready(list) => {
                for job in &list.jobs {
                    c.text(job_text(job));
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

fn msg(message: MyJobsMsg) -> Msg {
    Msg::Module(Rc::new(message))
}
