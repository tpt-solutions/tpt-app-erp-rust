//! The construction module (con, wave 5): jobs, cost codes, budgets, subcontracts, change orders,
//! daily costs and progress claims.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the budget roll-up, the costing figures and
//! the claim posting. The generic screens cover the records and their actions; the job costing
//! view ([`costing`]) and the foreman's cost entry ([`costs`]) are their own screens.

pub mod costing;
pub mod costs;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Project managers run jobs, budgets and change orders.
const PROJECT_MANAGER: &[&str] = &["project_manager", "admin"];
/// Foremen record daily costs.
const FOREMAN: &[&str] = &["foreman", "project_manager", "admin"];
/// Contracts admins write subcontracts.
/// The server's contracts role (construction `CONTRACTS_ROLES`).
const CONTRACTS: &[&str] = &["contracts", "admin"];
/// Accounts and project managers raise progress claims (`CLAIM_ROLES`).
const CLAIMS: &[&str] = &["project_manager", "accounts", "admin"];
/// Accounts and admins pay a certified claim (`PAY_ROLES`).
const PAY: &[&str] = &["accounts", "admin"];
/// Who may read the job figures (`VIEW_ROLES`).
pub(crate) const VIEW_ROLES: &[&str] =
    &["viewer", "foreman", "project_manager", "accounts", "admin"];

const JOBS: Resource = Resource {
    routes: routes!("/con/jobs"),
    served: Served::ALL,
    api: "/con/jobs",
    title: "Jobs",
    nav: Some("Jobs"),
    list_key: "jobs",
    read: &[],
    write: PROJECT_MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("client", "Client", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("client", "Client id", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const COST_CODES: Resource = Resource {
    routes: routes!("/con/cost-codes"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/con/cost-codes",
    title: "Cost codes",
    nav: Some("Cost codes"),
    list_key: "cost_codes",
    read: &[],
    write: PROJECT_MANAGER,
    columns: &[
        Field::new("code", "Code", Kind::Text),
        Field::new("name", "Name", Kind::Text),
    ],
    fields: &[
        Field::new("code", "Code", Kind::Text),
        Field::new("description", "Description", Kind::Text),
        Field::new("category", "Category", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const BUDGETS: Resource = Resource {
    routes: routes!("/con/budgets"),
    served: Served {
        list: true,
        detail: false,
        save: true,
    },
    api: "/con/budgets",
    title: "Budgets",
    nav: Some("Budgets"),
    list_key: "budgets",
    read: &[],
    write: PROJECT_MANAGER,
    columns: &[
        Field::new("job", "Job", Kind::Text),
        Field::new("total", "Total", Kind::Money),
    ],
    fields: &[
        Field::new(
            "job",
            "Job id",
            Kind::Ref {
                path: "/con/jobs",
                list_key: "jobs",
            },
        ),
        Field::new("cost_code", "Cost code", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
    ],
    create: true,
    actions: &[],
};

const SUBCONTRACTS: Resource = Resource {
    routes: routes!("/con/subcontracts"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/con/subcontracts",
    title: "Subcontracts",
    nav: Some("Subcontracts"),
    list_key: "subcontracts",
    read: &[],
    write: CONTRACTS,
    columns: &[
        Field::new("job", "Job", Kind::Text),
        Field::new("vendor", "Vendor", Kind::Text),
        Field::new("value", "Value", Kind::Money),
    ],
    fields: &[
        Field::new(
            "job",
            "Job id",
            Kind::Ref {
                path: "/con/jobs",
                list_key: "jobs",
            },
        ),
        Field::new("subcontractor", "Subcontractor", Kind::Text),
        Field::new("value", "Value", Kind::Money),
    ],
    create: true,
    actions: &[],
};

const CHANGE_ORDERS: Resource = Resource {
    routes: routes!("/con/change-orders"),
    served: Served {
        list: true,
        detail: true,
        save: false,
    },
    api: "/con/change-orders",
    title: "Change orders",
    nav: Some("Change orders"),
    list_key: "change_orders",
    read: &[],
    write: PROJECT_MANAGER,
    columns: &[
        Field::new("job", "Job", Kind::Text),
        Field::new("description", "Description", Kind::Text),
        Field::new("value", "Value", Kind::Money),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "job",
            "Job id",
            Kind::Ref {
                path: "/con/jobs",
                list_key: "jobs",
            },
        ),
        Field::new("description", "Description", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
    ],
    create: true,
    // The server's states, spelled as its enum has them (no serde rename on `ChangeStatus`).
    actions: &[
        Action {
            from: &["Draft"],
            ..Action::new("Submit", "submit", PROJECT_MANAGER)
        },
        Action {
            from: &["Submitted"],
            ..Action::new("Approve", "approve", PROJECT_MANAGER)
        },
        Action {
            from: &["Submitted"],
            ..Action::new("Reject", "reject", PROJECT_MANAGER)
        },
        Action {
            from: &["Approved"],
            ..Action::new("Apply", "apply", PROJECT_MANAGER)
        },
    ],
};

const COSTS: Resource = Resource {
    routes: routes!("/con/costs"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/con/costs",
    title: "Daily costs",
    nav: Some("Costs"),
    list_key: "costs",
    read: &[],
    write: FOREMAN,
    columns: &[
        Field::new("job", "Job", Kind::Text),
        Field::new("cost_code", "Cost code", Kind::Text),
        Field::new("date", "Date", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
    ],
    fields: &[
        Field::new(
            "job",
            "Job id",
            Kind::Ref {
                path: "/con/jobs",
                list_key: "jobs",
            },
        )
        .required(),
        Field::new("cost_code", "Cost code id", Kind::Text).required(),
        Field::new("amount", "Amount", Kind::Money).required(),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text),
    ],
    // The foreman's handheld entry at `/con/costs/new` (`costs.rs`) replaces the generic create form, which
    // would take the same route and does not show the over-budget answer.
    create: false,
    actions: &[],
};

const CLAIMS_RES: Resource = Resource {
    routes: routes!("/con/claims"),
    served: Served {
        list: true,
        detail: true,
        save: false,
    },
    api: "/con/claims",
    title: "Progress claims",
    nav: Some("Progress claims"),
    list_key: "claims",
    read: &[],
    write: CLAIMS,
    columns: &[
        Field::new("job", "Job", Kind::Text),
        Field::new("number", "Claim", Kind::Number),
        Field::new("date", "Date", Kind::Text),
        Field::new("gross_to_date", "Gross to date", Kind::Money),
        Field::new("net_due", "Net due", Kind::Money),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "job",
            "Job id",
            Kind::Ref {
                path: "/con/jobs",
                list_key: "jobs",
            },
        ),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text),
        Field::new("gross_to_date", "Gross to date", Kind::Money),
    ],
    create: true,
    // The server's claim states, spelled as its enum has them (no serde rename on `ClaimStatus`).
    actions: &[
        Action {
            from: &["Draft"],
            ..Action::new("Issue", "issue", CLAIMS)
        },
        Action {
            from: &["Issued"],
            ..Action::new("Certify", "certify", PROJECT_MANAGER)
        },
        Action {
            from: &["Certified"],
            ..Action::new("Pay", "pay", PAY)
        },
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[
    JOBS,
    COST_CODES,
    BUDGETS,
    SUBCONTRACTS,
    CHANGE_ORDERS,
    COSTS,
    CLAIMS_RES,
];

/// The construction module. Its id is `con`: the generic record screens, the job costing and the
/// foreman's cost entry.
pub fn module() -> Composite {
    Composite::new(
        "con",
        vec![
            Box::new(ResourceModule::new("con", RESOURCES)) as Box<dyn Module>,
            Box::new(costing::CostingModule),
            Box::new(costs::CostEntryModule),
        ],
    )
}
