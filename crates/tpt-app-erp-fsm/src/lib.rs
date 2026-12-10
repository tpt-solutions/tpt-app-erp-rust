//! The field service module (fsm, wave 5): customers, sites, equipment, jobs, time, parts and
//! sign-off.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the job states, the technician's double-booking
//! check and the invoice posting. The day board by technician and the handheld my-jobs list are
//! bespoke layouts and are not built here.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// Dispatchers write customers, sites, equipment and jobs.
const DISPATCHER: &[&str] = &["dispatcher", "admin"];
/// Technicians log time and parts and sign jobs off.
const TECHNICIAN: &[&str] = &["technician", "dispatcher", "admin"];
/// The office invoices completed jobs.
const OFFICE: &[&str] = &["office", "admin"];

/// The job states (fsm.md section 4).
const JOB_STATES: &[&str] = &["Scheduled", "EnRoute", "OnSite", "Completed", "Cancelled"];

const CUSTOMERS: Resource = Resource {
    routes: routes!("/fsm/customers"),
    api: "/fsm/customers",
    title: "Customers",
    nav: Some("Customers"),
    list_key: "customers",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("phone", "Phone", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("phone", "Phone", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const SITES: Resource = Resource {
    routes: routes!("/fsm/sites"),
    api: "/fsm/sites",
    title: "Sites",
    nav: Some("Sites"),
    list_key: "sites",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("customer", "Customer", Kind::Text),
        Field::new("address", "Address", Kind::Text),
    ],
    fields: &[
        Field::new("customer", "Customer id", Kind::Text).required(),
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("address", "Address", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const EQUIPMENT: Resource = Resource {
    routes: routes!("/fsm/equipment"),
    api: "/fsm/equipment",
    title: "Equipment",
    nav: Some("Equipment"),
    list_key: "equipment",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("site", "Site", Kind::Text),
        Field::new("serial", "Serial", Kind::Text),
    ],
    fields: &[
        Field::new("site", "Site id", Kind::Text).required(),
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("serial", "Serial", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const JOBS: Resource = Resource {
    routes: routes!("/fsm/jobs"),
    api: "/fsm/jobs",
    title: "Jobs",
    nav: Some("Jobs"),
    list_key: "jobs",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("number", "Number", Kind::Text),
        Field::new("site", "Site", Kind::Text),
        Field::new("technician", "Technician", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("site", "Site id", Kind::Text).required(),
        Field::new("description", "Description", Kind::Text).required(),
        Field::new("scheduled", "Scheduled (YYYY-MM-DD HH:MM)", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Assign technician",
            "assign",
            DISPATCHER,
            &[Field::new("technician", "Technician id", Kind::Text).required()],
        ),
        Action::with_fields(
            "Move to state",
            "transition",
            TECHNICIAN,
            &[Field::new("to", "New state", Kind::Choice(JOB_STATES)).required()],
        ),
        Action::with_fields(
            "Log time",
            "time",
            TECHNICIAN,
            &[
                Field::new("hours", "Hours", Kind::Decimal).required(),
                Field::new("note", "Note", Kind::Text),
            ],
        ),
        Action::with_fields(
            "Use a part",
            "parts",
            TECHNICIAN,
            &[
                Field::new("item", "Part (item id)", Kind::Text).required(),
                Field::new("qty", "Quantity", Kind::Decimal).required(),
            ],
        ),
        Action::with_fields(
            "Sign off",
            "signoff",
            TECHNICIAN,
            &[Field::new("signature", "Signature reference", Kind::Text).required()],
        ),
        Action::new("Create invoice", "invoice", OFFICE),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[CUSTOMERS, SITES, EQUIPMENT, JOBS];

/// The field service module. Its id is `fsm`.
pub fn module() -> ResourceModule {
    ResourceModule::new("fsm", RESOURCES)
}
