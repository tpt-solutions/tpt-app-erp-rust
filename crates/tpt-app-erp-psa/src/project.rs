//! The project detail (`/psa/projects/:id`): the project, its team, its tasks, and its budget burn. The server reads
//! `GET /psa/projects/{id}`, `GET /psa/projects/{id}/budget` and `GET /psa/tasks`; the tasks are kept only where they name
//! this project. The burn is the amount used so far as a share of the budget, shown as a figure and a bar, with the
//! exact money beside it. The server gives the budget as one figure, not a series over time, so there is no burn chart.
//! The project's edit form is at `/psa/projects/:id/edit`.

use std::any::Any;
use std::rc::Rc;

use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::money_wire::parse_wire_money;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::budget::{money_text, Budget};
use crate::timesheet::{plain, Task, Tasks};

/// The bar has this many cells, so each one stands for five per cent of the budget.
pub const BAR_CELLS: usize = 20;

/// One member of the project's team.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Member {
    pub subject: String,
    pub role: String,
}

/// One project, as the server returns it. Only the fields the screen shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Project {
    pub id: Value,
    pub name: String,
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub members: Vec<Member>,
    #[serde(default)]
    pub active: bool,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectMsg {
    /// Load the project, its budget and its tasks.
    Load(String),
}

/// The per-app state: the project last asked for and its three answers.
pub struct ProjectState {
    pub asked: Signal<String>,
    pub project: Rc<Report<Project>>,
    pub budget: Rc<Report<Budget>>,
    pub tasks: Rc<Report<Tasks>>,
}

impl Default for ProjectState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            project: Rc::new(Report::default()),
            budget: Rc::new(Report::default()),
            tasks: Rc::new(Report::default()),
        }
    }
}

/// The project detail module at `/psa/projects/:id`. Reached from the project list, so it has no nav link of its own.
pub struct ProjectModule;

impl Module for ProjectModule {
    fn id(&self) -> &'static str {
        "psa-project"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/psa/projects/:id",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&project_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ProjectMsg>() else {
            return Update::Ignored;
        };
        match message {
            ProjectMsg::Load(id) => {
                let st = project_of(state);
                st.asked.set(id.clone());
                let base = format!("/psa/projects/{}", percent_encode(id));
                Report::load(&st.project, state, &base, decode_project);
                Report::load(&st.budget, state, &format!("{base}/budget"), decode_budget);
                Report::load(&st.tasks, state, "/psa/tasks", decode_tasks);
            }
        }
        Update::Stay
    }
}

/// The project detail state of this app.
pub fn project_of(state: &AppState) -> Rc<ProjectState> {
    state.module_state::<ProjectState>()
}

/// The share of the budget used so far, as a percentage with its exact decimal places. `None` when there is no budget
/// to measure against.
pub fn burn_percent(budget: Decimal, actual: Decimal) -> Option<Decimal> {
    if budget <= Decimal::ZERO {
        return None;
    }
    Some(actual * Decimal::from(100) / budget)
}

/// A bar of [`BAR_CELLS`] cells, filled for the share used, with the percentage in words beside it.
pub fn burn_bar(percent: Decimal) -> String {
    let value: f64 = percent.to_string().parse().unwrap_or(0.0);
    let filled = ((value / 100.0) * BAR_CELLS as f64).round().clamp(0.0, BAR_CELLS as f64) as usize;
    format!(
        "[{}{}] {} percent used",
        "#".repeat(filled),
        ".".repeat(BAR_CELLS - filled),
        percent.round_dp(1)
    )
}

/// The burn line for a budget answer: the bar, or the reason there is no bar.
pub fn burn_line(budget: &Budget) -> String {
    let parsed = (
        parse_wire_money(&budget.budget),
        parse_wire_money(&budget.actual),
    );
    match parsed {
        (Ok(total), Ok(used)) => match burn_percent(total.amount(), used.amount()) {
            Some(percent) => format!("{} of {} used. {}", money_text(&budget.actual), money_text(&budget.budget), burn_bar(percent)),
            None => "No budget is set, so there is no share to show.".to_string(),
        },
        _ => "The budget figures could not be read.".to_string(),
    }
}

/// The project detail screen for the project in the route. Nothing is shown under a route for a different project.
pub fn screen(st: &ProjectState, id: &str) -> UITree<Msg> {
    let project = st.project.slot.get();
    let budget = st.budget.slot.get();
    let tasks = st.tasks.slot.get();
    let asked = st.asked.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Project".to_string());
        c.button("Load project").on_click(msg(ProjectMsg::Load(id.clone())));
        match &project {
            Slot::Ready(record) if asked == id && plain(&record.id) == id => {
                c.heading(3, record.name.clone());
                c.text(format!(
                    "Client {}, owner {}, {}.",
                    record.client,
                    record.owner,
                    if record.active { "active" } else { "not active" }
                ));
                c.heading(3, "Team".to_string());
                if record.members.is_empty() {
                    c.text("No team members yet.".to_string());
                }
                for member in &record.members {
                    c.text(format!("{}, {}.", member.subject, member.role));
                }
                c.heading(3, "Budget burn".to_string());
                match &budget {
                    Slot::Ready(figures) => {
                        c.text(burn_line(figures));
                    }
                    Slot::Loading(_) => {
                        c.text("Loading budget…".to_string());
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    Slot::Idle => {}
                }
                c.heading(3, "Tasks".to_string());
                match &tasks {
                    Slot::Ready(list) => {
                        let mine: Vec<&Task> = list
                            .tasks
                            .iter()
                            .filter(|t| plain(&t.project) == id)
                            .collect();
                        if mine.is_empty() {
                            c.text("No tasks on this project.".to_string());
                        }
                        for task in mine {
                            c.text(task.name.clone());
                        }
                    }
                    Slot::Loading(_) => {
                        c.text("Loading tasks…".to_string());
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    Slot::Idle => {}
                }
            }
            Slot::Ready(_) => {}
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

fn msg(message: ProjectMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_project(text: &str) -> Result<Project, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_budget(text: &str) -> Result<Budget, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_tasks(text: &str) -> Result<Tasks, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    #[test]
    fn the_share_used_is_actual_over_budget_as_a_percentage() {
        assert_eq!(burn_percent(dec("10000"), dec("2500")), Some(dec("25")));
        assert_eq!(burn_percent(dec("0"), dec("10")), None);
    }

    #[test]
    fn the_bar_fills_one_cell_per_five_percent() {
        assert_eq!(
            burn_bar(dec("25")),
            "[#####...............] 25 percent used"
        );
        assert_eq!(burn_bar(dec("0")), "[....................] 0 percent used");
        // Over budget fills the whole bar and says so in the figure.
        assert_eq!(burn_bar(dec("130")), "[####################] 130 percent used");
    }

    #[test]
    fn a_budget_line_shows_the_money_and_the_bar() {
        let text = r#"{"budget":{"amount":"10000","currency":"USD"},"actual":{"amount":"2500","currency":"USD"},"remaining":{"amount":"7500","currency":"USD"}}"#;
        let figures: Budget = serde_json::from_str(text).unwrap();
        let line = burn_line(&figures);
        assert!(line.starts_with("2,500.00 USD of 10,000.00 USD used."), "{line}");
        assert!(line.contains("25 percent used"), "{line}");
    }

    #[test]
    fn a_project_with_no_budget_has_no_bar() {
        let text = r#"{"budget":{"amount":"0","currency":"USD"},"actual":{"amount":"0","currency":"USD"},"remaining":{"amount":"0","currency":"USD"}}"#;
        let figures: Budget = serde_json::from_str(text).unwrap();
        assert!(burn_line(&figures).starts_with("No budget is set"));
    }

    #[test]
    fn a_project_decodes_its_team() {
        let text = r#"{"id":"p1","name":"Refit","client":"acme","owner":"ana","billing":"TimeAndMaterials","budget":{"amount":"1","currency":"USD"},"rates":[],"members":[{"subject":"ben","role":"consultant"}],"active":true}"#;
        let project = decode_project(text).expect("the server shape decodes");
        assert_eq!(project.members[0].subject, "ben");
        assert!(project.active);
    }

    #[test]
    fn a_malformed_project_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_project("not json"), Err(ApiError::Decode(_))));
    }
}
