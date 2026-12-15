//! The field service module (fsm, wave 5): customers, sites, equipment, jobs, time, parts and
//! sign-off, plus the day board.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the job states, the technician's double-booking
//! check and the invoice posting. The generic screens cover the records; the day board by technician
//! is in [`schedule`]. The handheld my-jobs list, with each job's step buttons, is in [`my_jobs`]; the job
//! log for time on site and parts used is in [`log`]. Sign-off is not built here.
//!
//! Field names and job states follow the server's request bodies (`examples/fsm/src/routes.rs`).
//! Timestamps are sent as `YYYY-MM-DDTHH:MM:SS`, which is what the server parses.

pub mod invoicing;
pub mod jobs;
pub mod log;
pub mod my_jobs;
pub mod schedule;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Dispatchers write customers, sites, equipment and jobs.
const DISPATCHER: &[&str] = &["dispatcher", "admin"];
/// Technicians log time and parts and sign jobs off.
const TECHNICIAN: &[&str] = &["technician", "dispatcher", "admin"];
/// The office invoices completed jobs.
const OFFICE: &[&str] = &["office", "admin"];

/// The job states, as the server's `JobStatus` names them (fsm.md section 4).
const JOB_STATES: &[&str] = &[
    "Booked",
    "Assigned",
    "EnRoute",
    "OnSite",
    "Completed",
    "Incomplete",
    "Invoiced",
    "Cancelled",
];

const CUSTOMERS: Resource = Resource {
    routes: routes!("/fsm/customers"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/fsm/customers",
    title: "Customers",
    nav: Some("Customers"),
    list_key: "customers",
    read: &[],
    write: DISPATCHER,
    columns: &[Field::new("name", "Name", Kind::Text)],
    fields: &[Field::new("name", "Name", Kind::Text).required()],
    create: true,
    actions: &[],
};

const SITES: Resource = Resource {
    routes: routes!("/fsm/sites"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/fsm/sites",
    title: "Sites",
    nav: Some("Sites"),
    list_key: "sites",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("customer", "Customer", Kind::Text),
        Field::new("address", "Address", Kind::Text),
    ],
    fields: &[
        Field::new(
            "customer",
            "Customer id",
            Kind::Ref {
                path: "/fsm/customers",
                list_key: "customers",
            },
        )
        .required(),
        Field::new("address", "Address", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const EQUIPMENT: Resource = Resource {
    routes: routes!("/fsm/equipment"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/fsm/equipment",
    title: "Equipment",
    nav: Some("Equipment"),
    list_key: "equipment",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("description", "Description", Kind::Text),
        Field::new("site", "Site", Kind::Text),
        Field::new("serial", "Serial", Kind::Text),
    ],
    fields: &[
        Field::new(
            "site",
            "Site id",
            Kind::Ref {
                path: "/fsm/sites",
                list_key: "sites",
            },
        )
        .required(),
        Field::new("description", "Description", Kind::Text).required(),
        Field::new("serial", "Serial", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const JOBS: Resource = Resource {
    routes: routes!("/fsm/jobs"),
    served: Served::ALL,
    api: "/fsm/jobs",
    title: "Jobs",
    nav: Some("Jobs"),
    list_key: "jobs",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("description", "Description", Kind::Text),
        Field::new("site", "Site", Kind::Text),
        Field::new("window_start", "Window start", Kind::Text),
        Field::new("technician", "Technician", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "customer",
            "Customer id",
            Kind::Ref {
                path: "/fsm/customers",
                list_key: "customers",
            },
        )
        .required(),
        Field::new(
            "site",
            "Site id",
            Kind::Ref {
                path: "/fsm/sites",
                list_key: "sites",
            },
        )
        .required(),
        Field::new(
            "equipment",
            "Equipment id",
            Kind::Ref {
                path: "/fsm/equipment",
                list_key: "equipment",
            },
        ),
        Field::new("description", "Description", Kind::Text).required(),
        Field::new(
            "window_start",
            "Window start (YYYY-MM-DDTHH:MM:SS)",
            Kind::Text,
        )
        .required(),
        Field::new("window_end", "Window end (YYYY-MM-DDTHH:MM:SS)", Kind::Text).required(),
        Field::new("labour_rate", "Labour rate", Kind::Money),
        Field::new("signoff_required", "Sign-off required", Kind::Check),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Assign technician",
            "assign",
            DISPATCHER,
            &[Field::new("technician", "Technician", Kind::Text).required()],
        ),
        Action::with_fields(
            "Move to state",
            "transition",
            TECHNICIAN,
            &[Field::new("to", "New state", Kind::Choice(JOB_STATES)).required()],
        ),
        Action::with_fields(
            "Log time on site",
            "time",
            TECHNICIAN,
            &[
                Field::new("start", "Start (YYYY-MM-DDTHH:MM:SS)", Kind::Text).required(),
                Field::new("end", "End (YYYY-MM-DDTHH:MM:SS)", Kind::Text).required(),
            ],
        ),
        Action::with_fields(
            "Use a part",
            "parts",
            TECHNICIAN,
            &[
                Field::new("sku", "Part SKU", Kind::Text).required(),
                Field::new("quantity", "Quantity", Kind::Decimal).required(),
                Field::new("unit_price", "Charge per unit", Kind::Money).required(),
                Field::new("unit_cost", "Cost per unit", Kind::Money),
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

/// The field service module. Its id is `fsm`: the generic screens plus the day board.
pub fn module() -> Composite {
    Composite::new(
        "fsm",
        vec![
            Box::new(ResourceModule::new("fsm", RESOURCES)) as Box<dyn Module>,
            Box::new(schedule::ScheduleModule),
            Box::new(invoicing::InvoicingModule),
            Box::new(my_jobs::MyJobsModule),
            Box::new(log::LogModule),
        ],
    )
}
