//! The maintenance module (cmms, wave 3): assets, preventive schedules, work orders, time, parts and
//! meter readings.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the work order states, the parts stock issue
//! and the cost totals. The backlog is a read-only summary, built in [`backlog`]. The technician's
//! list (a handheld layout) is not built here.

pub mod backlog;
pub mod downtime;
pub mod my_work;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Planners own assets, schedules and work orders.
const PLANNER: &[&str] = &["planner", "admin"];
/// Technicians log time, parts and meter readings.
const TECHNICIAN: &[&str] = &["technician", "planner", "admin"];

/// The work order states (cmms.md section 4).
const WORK_ORDER_STATES: &[&str] = &[
    "Approved",
    "Scheduled",
    "InProgress",
    "OnHold",
    "Completed",
    "Closed",
    "Rejected",
];

const ASSETS: Resource = Resource {
    routes: routes!("/cmms/assets"),
    served: Served::ALL,
    api: "/cmms/assets",
    title: "Assets",
    nav: Some("Assets"),
    list_key: "items",
    read: &[],
    write: PLANNER,
    columns: &[
        Field::new("tag", "Tag", Kind::Text),
        Field::new("name", "Name", Kind::Text),
        Field::new("criticality", "Criticality", Kind::Text),
    ],
    fields: &[
        Field::new("tag", "Tag", Kind::Text).required(),
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("location", "Location", Kind::Text),
        Field::new("parent", "Parent asset id", Kind::Text),
        Field::new("criticality", "Criticality", Kind::Number).required(),
        Field::new("active", "Active", Kind::Check).required(),
    ],
    create: true,
    actions: &[Action::with_fields(
        "Record meter reading",
        "meter",
        TECHNICIAN,
        &[Field::new("value", "Reading", Kind::Decimal).required()],
    )],
};

const SCHEDULES: Resource = Resource {
    routes: routes!("/cmms/schedules"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/cmms/schedules",
    title: "Preventive schedules",
    nav: Some("Schedules"),
    list_key: "schedules",
    read: &[],
    write: PLANNER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("asset", "Asset", Kind::Text),
        Field::new("interval_days", "Every (days)", Kind::Number),
    ],
    fields: &[
        Field::new(
            "asset",
            "Asset id",
            Kind::Ref {
                path: "/cmms/assets",
                list_key: "items",
            },
        )
        .required(),
        Field::new("title", "Title", Kind::Text).required(),
        Field::new("interval_days", "Every (days)", Kind::Number),
        Field::new("interval_meter", "Interval meter", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const WORK_ORDERS: Resource = Resource {
    routes: routes!("/cmms/work-orders"),
    served: Served::ALL,
    api: "/cmms/work-orders",
    title: "Work orders",
    nav: Some("Work orders"),
    list_key: "work_orders",
    read: &[],
    write: TECHNICIAN,
    columns: &[
        Field::new("asset", "Asset", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("priority", "Priority", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("cost", "Cost", Kind::Money),
    ],
    fields: &[
        Field::new(
            "asset",
            "Asset id",
            Kind::Ref {
                path: "/cmms/assets",
                list_key: "items",
            },
        )
        .required(),
        Field::new(
            "kind",
            "Kind",
            Kind::Choice(&["breakdown", "preventive", "inspection"]),
        )
        .required(),
        Field::new(
            "priority",
            "Priority",
            Kind::Choice(&["low", "normal", "high", "urgent"]),
        )
        .required(),
        Field::new("description", "Description", Kind::Text).required(),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Move to state",
            "transition",
            PLANNER,
            &[Field::new("to", "New state", Kind::Choice(WORK_ORDER_STATES)).required()],
        ),
        Action::with_fields(
            "Log time",
            "time",
            TECHNICIAN,
            &[
                Field::new("hours", "Hours", Kind::Decimal).required(),
                Field::new("date", "Date", Kind::Text).required(),
                Field::new("note", "Note", Kind::Text),
            ],
        ),
        Action::with_fields(
            "Use a part",
            "parts",
            TECHNICIAN,
            &[
                Field::new("sku", "Sku", Kind::Text).required(),
                Field::new("qty", "Quantity", Kind::Decimal).required(),
            ],
        ),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[ASSETS, SCHEDULES, WORK_ORDERS];

/// The maintenance module. Its id is `cmms`.
pub fn module() -> Composite {
    Composite::new(
        "cmms",
        vec![
            Box::new(ResourceModule::new("cmms", RESOURCES)) as Box<dyn Module>,
            Box::new(backlog::BacklogModule),
            Box::new(downtime::DowntimeModule),
            Box::new(my_work::MyWorkModule),
        ],
    )
}
