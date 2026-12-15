//! The professional services module (psa, wave 4): projects, tasks, time, expenses and billing.
//!
//! Built on [`tpt_app_erp_resource`]. The server checks timesheet states and budgets, and bills a
//! project into the receivables module. The timesheet approvals list is built in [`approvals`]. The
//! weekly timesheet grid is in [`timesheet`], and the project detail with its budget burn is in
//! [`project`], with its burn chart from the budget series; the project's budget figures are in
//! [`budget`]. The ready-to-bill list, with a bill action per project, is in [`billing`].

pub mod approvals;
pub mod billing;
pub mod budget;
pub mod project;
pub mod timesheet;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Routes, Served,
};

/// Project managers run projects and tasks, and approve timesheets.
const PROJECT_MANAGER: &[&str] = &["project_manager", "admin"];
/// Consultants record their own time and expenses.
const CONSULTANT: &[&str] = &["consultant", "admin"];
/// Finance bills projects.
const FINANCE: &[&str] = &["finance", "admin"];

/// The project detail is the bespoke screen in [`project`], so the project's edit form moves to `/psa/projects/:id/edit`.
const PROJECTS: Resource = Resource {
    routes: Routes {
        list: "/psa/projects",
        new: "/psa/projects/new",
        detail: "/psa/projects/:id/edit",
    },
    served: Served::ALL,
    api: "/psa/projects",
    title: "Projects",
    nav: Some("Projects"),
    list_key: "projects",
    read: &[],
    write: PROJECT_MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("budget", "Budget", Kind::Money),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("client", "Client id", Kind::Text),
        Field::new("budget", "Budget", Kind::Money),
    ],
    create: true,
    actions: &[Action::new("Bill project", "bill", FINANCE)],
};

const TASKS: Resource = Resource {
    routes: routes!("/psa/tasks"),
    served: Served::ALL,
    api: "/psa/tasks",
    title: "Tasks",
    nav: Some("Tasks"),
    list_key: "tasks",
    read: &[],
    write: PROJECT_MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("project", "Project", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new(
            "project",
            "Project id",
            Kind::Ref {
                path: "/psa/projects",
                list_key: "projects",
            },
        )
        .required(),
    ],
    create: true,
    actions: &[],
};

const TIME_ENTRIES: Resource = Resource {
    routes: routes!("/psa/time"),
    served: Served::ALL,
    api: "/psa/time-entries",
    title: "Time entries",
    nav: Some("Time"),
    list_key: "entries",
    read: &[],
    write: CONSULTANT,
    columns: &[
        Field::new("date", "Date", Kind::Text),
        Field::new("project", "Project", Kind::Text),
        Field::new("hours", "Hours", Kind::Decimal),
    ],
    fields: &[
        Field::new(
            "task",
            "Task",
            Kind::Ref {
                path: "/psa/tasks",
                list_key: "tasks",
            },
        ),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text),
        Field::new("hours", "Hours", Kind::Decimal),
        Field::new("note", "Note", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const EXPENSES: Resource = Resource {
    routes: routes!("/psa/expenses"),
    served: Served::ALL,
    api: "/psa/expenses",
    title: "Expenses",
    nav: Some("Expenses"),
    list_key: "expenses",
    read: &[],
    write: CONSULTANT,
    columns: &[
        Field::new("date", "Date", Kind::Text),
        Field::new("project", "Project", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
    ],
    fields: &[
        Field::new(
            "project",
            "Project id",
            Kind::Ref {
                path: "/psa/projects",
                list_key: "projects",
            },
        ),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
        Field::new("description", "Description", Kind::Text),
        Field::new("billable", "Billable", Kind::Check),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[PROJECTS, TASKS, TIME_ENTRIES, EXPENSES];

/// The professional services module. Its id is `psa`.
pub fn module() -> Composite {
    Composite::new(
        "psa",
        vec![
            Box::new(ResourceModule::new("psa", RESOURCES)) as Box<dyn Module>,
            Box::new(approvals::ApprovalModule),
            Box::new(billing::BillingModule),
            Box::new(budget::BudgetModule),
            Box::new(timesheet::TimesheetModule),
            Box::new(project::ProjectModule),
        ],
    )
}
