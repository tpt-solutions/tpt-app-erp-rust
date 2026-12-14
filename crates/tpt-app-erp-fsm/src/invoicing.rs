//! The invoicing screen (`/fsm/invoicing`): the completed jobs not yet invoiced, each with an invoice action.
//! The server reads `GET /fsm/jobs` and posts `POST /fsm/jobs/{id}/invoice` (office only; the job must be
//! completed, and the server answers 409 otherwise). A job is invoiced once; after a successful invoice the
//! list reloads, so the job leaves it.

use std::rc::Rc;

use tpt_app_erp_core::api::Method;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::jobs::{decode, job_text, JobList};

/// Who may invoice. Mirrors the server's `OFFICE_ROLES` for `fsm`.
pub const INVOICING_ROLES: &[&str] = &["office", "admin"];

/// What the last invoice said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum InvoicingMsg {
    /// Load the jobs (`GET /fsm/jobs`).
    Load,
    /// Invoice the job with this id (`POST /fsm/jobs/{id}/invoice`).
    Invoice(String),
}

/// The per-app state of the invoicing screen.
pub struct InvoicingState {
    pub jobs: Rc<Report<JobList>>,
    pub post: Signal<Post>,
}

impl Default for InvoicingState {
    fn default() -> Self {
        Self {
            jobs: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The invoicing module: a list of completed jobs with invoice actions at `/fsm/invoicing`.
pub struct InvoicingModule;

impl Module for InvoicingModule {
    fn id(&self) -> &'static str {
        "fsm-invoicing"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Invoicing",
            "/fsm/invoicing",
            Access::Roles(INVOICING_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fsm/invoicing",
            Access::Roles(INVOICING_ROLES),
            move |_: &Params| screen(&invoicing_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn std::any::Any) -> Update {
        let Some(message) = payload.downcast_ref::<InvoicingMsg>() else {
            return Update::Ignored;
        };
        match message {
            InvoicingMsg::Load => load(state),
            InvoicingMsg::Invoice(id) => invoice(state, id),
        }
        Update::Stay
    }
}

/// The invoicing state of this app.
pub fn invoicing_of(state: &AppState) -> Rc<InvoicingState> {
    state.module_state::<InvoicingState>()
}

fn load(state: &AppState) {
    Report::load(&invoicing_of(state).jobs, state, "/fsm/jobs", decode);
}

/// Invoice one job, then reload. The reload happens only when the server accepts the invoice.
fn invoice(state: &AppState, id: &str) {
    let st = invoicing_of(state);
    st.post.set(Post::InFlight);
    let path = format!("/fsm/jobs/{}/invoice", percent_encode(id));
    let post = st.post.clone();
    let reload_state = state.clone();
    call_server(
        state,
        Method::Post,
        path,
        None,
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done("Invoiced the job.".into()));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The invoicing screen body: the completed jobs, each with an invoice action.
pub fn screen(st: &InvoicingState) -> UITree<Msg> {
    let slot = st.jobs.slot.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Invoicing".to_string());
        c.text("Completed jobs that are not invoiced yet.".to_string());
        c.button("Load jobs").on_click(msg(InvoicingMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let completed: Vec<_> = list
                    .jobs
                    .iter()
                    .filter(|j| j.status == "completed")
                    .collect();
                if completed.is_empty() {
                    c.text("No completed jobs are waiting to be invoiced.".to_string());
                }
                for job in completed {
                    c.text(job_text(job));
                    let button = c
                        .button(format!("Invoice job {}", job.id))
                        .on_click(msg(InvoicingMsg::Invoice(job.id.clone())));
                    if in_flight {
                        button.attr("disabled", "disabled");
                    }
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

fn msg(message: InvoicingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}
