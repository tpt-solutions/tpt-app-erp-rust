//! The customer relationship module (crm, wave 4): accounts, contacts, leads, deals and activities.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the deal stages and the conversion of a lead
//! into an account, contact and deal. The pipeline by stage and the forecast are read-only screens,
//! built in [`pipeline`]; the deal list and its stage action cover the deals themselves.

pub mod board;
pub mod pipeline;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served};

/// Reps work accounts, leads and deals; sales managers also move deals and win them. Mirrors the
/// server's `REP_ROLES` and `MANAGER_ROLES` in tpt-erp-rust (`examples/crm/src/lib.rs`).
const REP: &[&str] = &["rep", "sales_manager", "admin"];
const MANAGER: &[&str] = &["sales_manager", "admin"];

/// The deal stages (crm.md section 4).
const STAGES: &[&str] = &[
    "Prospecting",
    "Qualification",
    "Proposal",
    "Negotiation",
    "Won",
    "Lost",
];

const ACCOUNTS: Resource = Resource {
    routes: routes!("/crm/accounts"),
    served: Served::ALL,
    api: "/crm/accounts",
    title: "Accounts",
    nav: Some("Accounts"),
    list_key: "accounts",
    read: &[],
    write: REP,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("industry", "Industry", Kind::Text),
        Field::new("owner", "Owner", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("website", "Website", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const CONTACTS: Resource = Resource {
    routes: routes!("/crm/contacts"),
    served: Served::ALL,
    api: "/crm/contacts",
    title: "Contacts",
    nav: Some("Contacts"),
    list_key: "contacts",
    read: &[],
    write: REP,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("email", "Email", Kind::Text),
        Field::new("account", "Account", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("email", "Email", Kind::Text),
        Field::new("account", "Account id", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const LEADS: Resource = Resource {
    routes: routes!("/crm/leads"),
    served: Served::ALL,
    api: "/crm/leads",
    title: "Leads",
    nav: Some("Leads"),
    list_key: "leads",
    read: &[],
    write: REP,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("company", "Company", Kind::Text),
        Field::new("source", "Source", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("company", "Company", Kind::Text),
        Field::new("source", "Source", Kind::Text),
    ],
    create: true,
    actions: &[Action::new("Convert", "convert", REP)],
};

const DEALS: Resource = Resource {
    routes: routes!("/crm/deals"),
    served: Served::ALL,
    api: "/crm/deals",
    title: "Deals",
    nav: Some("Deals"),
    list_key: "deals",
    read: &[],
    write: REP,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("stage", "Stage", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
    ],
    fields: &[
        Field::new("account", "Account id", Kind::Text),
        Field::new("name", "Name", Kind::Text),
        Field::new("amount", "Amount", Kind::Money),
        Field::new("probability", "Probability", Kind::Decimal),
        Field::new("close_date", "Close date", Kind::Text),
        Field::new("owner", "Owner", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Move to stage",
            "stage",
            MANAGER,
            &[Field::new("to", "Stage", Kind::Choice(STAGES)).required()],
        ),
        Action::new("Mark won", "win", MANAGER),
    ],
};

const ACTIVITIES: Resource = Resource {
    routes: routes!("/crm/activities"),
    served: Served::ALL,
    api: "/crm/activities",
    title: "Activities",
    nav: Some("Activities"),
    list_key: "activities",
    read: &[],
    write: REP,
    columns: &[
        Field::new("kind", "Kind", Kind::Text),
        Field::new("subject", "Subject", Kind::Text),
        Field::new("due", "Due", Kind::Text),
    ],
    fields: &[
        Field::new("kind", "Kind", Kind::Choice(&["call", "note", "task"])).required(),
        Field::new("subject", "Subject", Kind::Text).required(),
        Field::new("due", "Due (YYYY-MM-DD)", Kind::Text),
        Field::new("deal", "Deal id", Kind::Text),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[ACCOUNTS, CONTACTS, LEADS, DEALS, ACTIVITIES];

/// The customer relationship module. Its id is `crm`.
pub fn module() -> Composite {
    Composite::new(
        "crm",
        vec![
            Box::new(ResourceModule::new("crm", RESOURCES)) as Box<dyn Module>,
            Box::new(pipeline::PipelineModule),
            Box::new(board::BoardModule),
        ],
    )
}
