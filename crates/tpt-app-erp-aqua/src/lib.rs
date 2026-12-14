//! The aquaculture module (aqua, wave 6): units, stocking batches, feed, mortality, sampling, moves,
//! harvest and alarms.
//!
//! Built on [`tpt_app_erp_resource`]. Sensor readings reach the server over MQTT; the app reads
//! series and alarms, it never talks to a sensor. The unit board with its alarms and readings chart
//! is in [`board`], and the batch detail with its growth and feed charts and performance ratios is in
//! [`batch`]. Alarms that must reach people when nobody has the
//! app open are an open design question (TODO.md, data-protection and notification items).

pub mod batch;
pub mod board;
pub mod daily;
pub mod handheld;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Routes, Served,
};

/// The farm manager owns units, moves, harvests and alarm rules.
const FARM_MANAGER: &[&str] = &["farm_manager", "admin"];
/// Technicians record the daily round: feed, mortality and samples.
const TECHNICIAN: &[&str] = &["technician", "farm_manager", "admin"];

/// The unit list is the bespoke board in [`board`], so the generic list is off. The unit detail stays generic.
const UNITS: Resource = Resource {
    routes: routes!("/aqua/units"),
    served: Served {
        list: false,
        detail: true,
        save: true,
    },
    api: "/aqua/units",
    title: "Units",
    nav: Some("Units"),
    list_key: "units",
    read: &[],
    write: FARM_MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("kind", "Kind", Kind::Choice(&["tank", "pond", "raceway"])).required(),
    ],
    create: true,
    actions: &[],
};

/// The batch detail is the bespoke screen in [`batch`], so the batch's edit form moves to `/aqua/batches/:id/edit`.
const BATCHES: Resource = Resource {
    routes: Routes {
        list: "/aqua/batches",
        new: "/aqua/batches/new",
        detail: "/aqua/batches/:id/edit",
    },
    served: Served::ALL,
    api: "/aqua/batches",
    title: "Stocking batches",
    nav: Some("Batches"),
    list_key: "batches",
    read: &[],
    write: TECHNICIAN,
    columns: &[
        Field::new("species", "Species", Kind::Text),
        Field::new("count", "Count", Kind::Number),
        Field::new("unit", "Unit", Kind::Text),
    ],
    fields: &[
        Field::new("species", "Species", Kind::Text),
        Field::new("source", "Source", Kind::Text),
        Field::new("stocked_on", "Stocked on", Kind::Text),
        Field::new("unit", "Unit id", Kind::Text),
        Field::new("count", "Count", Kind::Number),
        Field::new("mean_weight_g", "Mean weight g", Kind::Decimal),
        Field::new("cost", "Cost", Kind::Money),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Record feed",
            "feed",
            TECHNICIAN,
            &[
                Field::new("kilograms", "Kilograms", Kind::Decimal),
                Field::new("feed_type", "Feed type", Kind::Text),
                Field::new("cost", "Cost", Kind::Money),
            ],
        ),
        Action::with_fields(
            "Record mortality",
            "mortality",
            TECHNICIAN,
            &[
                Field::new("count", "Dead", Kind::Number).required(),
                Field::new("cause", "Cause", Kind::Text),
            ],
        ),
        Action::with_fields(
            "Record sample",
            "sample",
            TECHNICIAN,
            &[
                Field::new("count", "Sampled", Kind::Number),
                Field::new("mean_weight_g", "Mean weight g", Kind::Decimal),
            ],
        ),
        Action::with_fields(
            "Move or split",
            "move",
            FARM_MANAGER,
            &[Field::new("to_unit", "To unit id", Kind::Text).required()],
        ),
        Action::with_fields(
            "Harvest",
            "harvest",
            FARM_MANAGER,
            &[
                Field::new("count", "Count", Kind::Number),
                Field::new("weight_kg", "Weight kg", Kind::Decimal),
            ],
        ),
    ],
};

const ALARMS: Resource = Resource {
    routes: routes!("/aqua/alarms"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/aqua/alarms",
    title: "Alarm rules",
    nav: Some("Alarms"),
    list_key: "alarms",
    read: &[],
    write: FARM_MANAGER,
    columns: &[
        Field::new("unit", "Unit", Kind::Text),
        Field::new("metric", "Metric", Kind::Text),
        Field::new("threshold", "Threshold", Kind::Decimal),
    ],
    fields: &[
        Field::new("unit", "Unit id", Kind::Text),
        Field::new("metric", "Metric", Kind::Text),
        Field::new("min", "Min", Kind::Decimal),
        Field::new("max", "Max", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[UNITS, BATCHES, ALARMS];

/// The aquaculture module. Its id is `aqua`.
pub fn module() -> Composite {
    Composite::new(
        "aqua",
        vec![
            Box::new(ResourceModule::new("aqua", RESOURCES)) as Box<dyn Module>,
            Box::new(daily::DailyModule),
            Box::new(handheld::RoundModule),
            Box::new(board::BoardModule),
            Box::new(batch::BatchModule),
        ],
    )
}
