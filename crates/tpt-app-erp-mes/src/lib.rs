//! The manufacturing execution module (mes, wave 3): parts, bills of material, work orders, work in
//! progress, defects, rework and MRP.
//!
//! Built on [`tpt_app_erp_resource`]. The WIP states and their transitions are the engine's
//! (docs/domains/mes.md section 4); the server refuses an illegal jump with 409. The WIP board is in
//! [`board`] and the unit detail with its actions is in [`unit`]. The OEE view is not built here.

pub mod board;
pub mod oee;
pub mod unit;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Planners own parts, bills and work orders, and run MRP.
const PLANNER: &[&str] = &["planner", "admin"];
/// Operators advance units through the line; inspectors record defects and dispositions.
const OPERATOR: &[&str] = &["operator", "admin"];
const INSPECTOR: &[&str] = &["inspector", "admin"];

/// The WIP states the engine knows (mes.md section 4).
const WIP_STATES: &[&str] = &[
    "Raw",
    "Machined",
    "Welded",
    "Assembled",
    "Inspected",
    "Reworking",
    "Quarantined",
    "Finished",
    "Scrapped",
];

const PARTS: Resource = Resource {
    routes: routes!("/mes/parts"),
    served: Served::ALL,
    api: "/mes/parts",
    title: "Parts",
    nav: Some("Parts"),
    list_key: "items",
    read: &[],
    write: PLANNER,
    columns: &[
        Field::new("number", "Part number", Kind::Text),
        Field::new("description", "Description", Kind::Text),
    ],
    fields: &[
        Field::new("number", "Part number", Kind::Text).required(),
        Field::new("description", "Description", Kind::Text).required(),
        Field::new("lead_time_days", "Lead time days", Kind::Number).required(),
    ],
    create: true,
    actions: &[],
};

const BOMS: Resource = Resource {
    routes: routes!("/mes/boms"),
    served: Served::ALL,
    api: "/mes/boms",
    title: "Bills of material",
    nav: Some("Bills of material"),
    list_key: "items",
    read: &[],
    write: PLANNER,
    columns: &[
        Field::new("part", "Part", Kind::Text),
        Field::new("children", "Components (JSON)", Kind::Json),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new(
            "part",
            "Part id",
            Kind::Ref {
                path: "/mes/parts",
                list_key: "items",
            },
        )
        .required(),
        Field::new("root", "Root", Kind::Json).required(),
    ],
    create: true,
    actions: &[],
};

const WORK_ORDERS: Resource = Resource {
    routes: routes!("/mes/work-orders"),
    served: Served::ALL,
    api: "/mes/work-orders",
    title: "Work orders",
    nav: Some("Work orders"),
    list_key: "items",
    read: &[],
    write: PLANNER,
    columns: &[
        Field::new("part", "Part", Kind::Text),
        Field::new("quantity", "Quantity", Kind::Decimal),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("number", "Number", Kind::Text).required(),
        Field::new(
            "part",
            "Part id",
            Kind::Ref {
                path: "/mes/parts",
                list_key: "items",
            },
        )
        .required(),
        Field::new(
            "bom",
            "Bom",
            Kind::Ref {
                path: "/mes/boms",
                list_key: "items",
            },
        ),
        Field::new("quantity", "Quantity", Kind::Number).required(),
        Field::new("due", "Due", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const WIP: Resource = Resource {
    routes: routes!("/mes/wip"),
    served: Served {
        list: false,
        detail: true,
        save: false,
    },
    api: "/mes/wip",
    title: "Work in progress",
    nav: Some("Work in progress"),
    list_key: "items",
    read: &[],
    write: OPERATOR,
    columns: &[],
    fields: &[],
    // POST /mes/wip takes no body and makes a unit from nothing, which a form cannot send.
    create: false,
    actions: &[
        Action::with_fields(
            "Advance",
            "advance",
            OPERATOR,
            &[Field::new("to", "Next state", Kind::Choice(WIP_STATES)).required()],
        ),
        Action::with_fields(
            "Record defect",
            "defects",
            OPERATOR,
            &[
                Field::new("code", "Defect code", Kind::Text).required(),
                Field::new("severity", "Severity", Kind::Text),
                Field::new("note", "Note", Kind::Text),
            ],
        ),
        Action::new("Enter rework", "rework", INSPECTOR),
        Action::new("Finish", "finish", INSPECTOR),
        Action::new("Scrap", "scrap", INSPECTOR),
        Action::new("Quarantine", "quarantine", INSPECTOR),
    ],
};

const MRP: Resource = Resource {
    routes: routes!("/mes/mrp"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/mes/mrp/explode",
    title: "MRP",
    nav: None,
    list_key: "",
    read: &[],
    write: PLANNER,
    columns: &[],
    fields: &[
        Field::new("bom", "Bill of material (JSON)", Kind::Json).required(),
        Field::new("demand", "Demand", Kind::Number).required(),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[PARTS, BOMS, WORK_ORDERS, WIP, MRP];

/// The manufacturing module. Its id is `mes`.
pub fn module() -> Composite {
    Composite::new(
        "mes",
        vec![
            Box::new(ResourceModule::new("mes", RESOURCES)) as Box<dyn Module>,
            Box::new(board::BoardModule),
            Box::new(unit::UnitModule),
            Box::new(oee::OeeModule),
        ],
    )
}
