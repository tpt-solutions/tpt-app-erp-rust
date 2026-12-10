//! The maintenance module (cmms, wave 3): assets, preventive schedules, work orders, time, parts and
//! meter readings.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the work order states, the parts stock issue
//! and the cost totals. The technician's list (a handheld layout) and the backlog view are not
//! built here.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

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
        Field::new(
            "criticality",
            "Criticality",
            Kind::Choice(&["low", "medium", "high"]),
        ),
    ],
    create: true,
    actions: &[Action::with_fields(
        "Record meter reading",
        "meter",
        TECHNICIAN,
        &[
            Field::new("value", "Reading", Kind::Decimal).required(),
            Field::new("at", "Taken at", Kind::Text),
        ],
    )],
};

const SCHEDULES: Resource = Resource {
    routes: routes!("/cmms/schedules"),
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
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("asset", "Asset id", Kind::Text).required(),
        Field::new("interval_days", "Every (days)", Kind::Number),
        Field::new("meter_interval", "Every (meter units)", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const WORK_ORDERS: Resource = Resource {
    routes: routes!("/cmms/work-orders"),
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
        Field::new("asset", "Asset id", Kind::Text).required(),
        Field::new(
            "kind",
            "Kind",
            Kind::Choice(&["breakdown", "preventive", "inspection"]),
        ),
        Field::new(
            "priority",
            "Priority",
            Kind::Choice(&["low", "normal", "high", "urgent"]),
        ),
        Field::new("assignee", "Assignee", Kind::Text),
        Field::new("description", "Description", Kind::Text),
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
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[ASSETS, SCHEDULES, WORK_ORDERS];

/// The maintenance module. Its id is `cmms`.
pub fn module() -> ResourceModule {
    ResourceModule::new("cmms", RESOURCES)
}
