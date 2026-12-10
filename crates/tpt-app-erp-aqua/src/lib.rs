//! The aquaculture module (aqua, wave 6): units, stocking batches, feed, mortality, sampling, moves,
//! harvest and alarms.
//!
//! Built on [`tpt_app_erp_resource`]. Sensor readings reach the server over MQTT; the app reads
//! series and alarms, it never talks to a sensor. The live unit board and the growth and feed charts
//! are not built here. Alarms that must reach people when nobody has the app open are an open
//! design question (TODO.md, data-protection and notification items).

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// The farm manager owns units, moves, harvests and alarm rules.
const FARM_MANAGER: &[&str] = &["farm_manager", "admin"];
/// Technicians record the daily round: feed, mortality and samples.
const TECHNICIAN: &[&str] = &["technician", "farm_manager", "admin"];

const UNITS: Resource = Resource {
    routes: routes!("/aqua/units"),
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

const BATCHES: Resource = Resource {
    routes: routes!("/aqua/batches"),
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
        Field::new("unit", "Unit id", Kind::Text).required(),
        Field::new("species", "Species", Kind::Text).required(),
        Field::new("count", "Count", Kind::Number).required(),
        Field::new("weight", "Average weight", Kind::Decimal),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Record feed",
            "feed",
            TECHNICIAN,
            &[
                Field::new("feed_kg", "Feed (kg)", Kind::Decimal).required(),
                Field::new("feed_type", "Feed type", Kind::Text),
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
                Field::new("count", "Sampled", Kind::Number).required(),
                Field::new("weight", "Weight", Kind::Decimal).required(),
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
                Field::new("weight", "Harvest weight", Kind::Decimal).required(),
                Field::new("buyer", "Buyer", Kind::Text),
            ],
        ),
    ],
};

const ALARMS: Resource = Resource {
    routes: routes!("/aqua/alarms"),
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
        Field::new("unit", "Unit id", Kind::Text).required(),
        Field::new(
            "metric",
            "Metric",
            Kind::Choice(&["temperature", "oxygen", "ph"]),
        )
        .required(),
        Field::new("threshold", "Threshold", Kind::Decimal).required(),
        Field::new("direction", "Alarm when", Kind::Choice(&["above", "below"])),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[UNITS, BATCHES, ALARMS];

/// The aquaculture module. Its id is `aqua`.
pub fn module() -> ResourceModule {
    ResourceModule::new("aqua", RESOURCES)
}
