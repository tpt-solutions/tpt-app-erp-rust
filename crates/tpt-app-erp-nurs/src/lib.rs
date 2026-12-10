//! The nursery module (nurs, wave 6): varieties, locations, containers, batches, moves, losses,
//! health records and orders.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the stage changes, the live-count check on a
//! loss and the order allocations. The bench and bay map and the availability view by ready date are
//! bespoke and are not built here. The grower's round entry is a handheld layout, not built here.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// Managers write the catalogue: varieties, locations and containers.
const MANAGER: &[&str] = &["manager", "admin"];
/// Growers move batches, record losses and health.
const GROWER: &[&str] = &["grower", "manager", "admin"];
/// Sales staff take and dispatch orders.
const SALES: &[&str] = &["sales", "manager", "admin"];

/// The batch stages the server accepts (nurs.md section 4 gives sown to potted as the example).
const STAGES: &[&str] = &["Sown", "Potted", "Growing", "Ready", "Dispatched"];

const VARIETIES: Resource = Resource {
    routes: routes!("/nurs/varieties"),
    api: "/nurs/varieties",
    title: "Varieties",
    nav: Some("Varieties"),
    list_key: "items",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("family", "Family", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("family", "Family", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const LOCATIONS: Resource = Resource {
    routes: routes!("/nurs/locations"),
    api: "/nurs/locations",
    title: "Locations",
    nav: Some("Locations"),
    list_key: "items",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("code", "Code", Kind::Text),
        Field::new("name", "Name", Kind::Text),
    ],
    fields: &[
        Field::new("code", "Code", Kind::Text).required(),
        Field::new("name", "Name", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const CONTAINERS: Resource = Resource {
    routes: routes!("/nurs/containers"),
    api: "/nurs/containers",
    title: "Containers",
    nav: Some("Containers"),
    list_key: "items",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("size", "Size", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("size", "Size", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const BATCHES: Resource = Resource {
    routes: routes!("/nurs/batches"),
    api: "/nurs/batches",
    title: "Batches",
    nav: Some("Batches"),
    list_key: "items",
    read: &[],
    write: GROWER,
    columns: &[
        Field::new("variety", "Variety", Kind::Text),
        Field::new("stage", "Stage", Kind::Text),
        Field::new("quantity", "Quantity", Kind::Number),
    ],
    fields: &[
        Field::new("variety", "Variety id", Kind::Text).required(),
        Field::new("quantity", "Quantity", Kind::Number).required(),
        Field::new("location", "Location id", Kind::Text),
        Field::new("ready", "Ready date (YYYY-MM-DD)", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Move to stage",
            "transition",
            GROWER,
            &[Field::new("to", "New stage", Kind::Choice(STAGES)).required()],
        ),
        Action::with_fields(
            "Move location",
            "move",
            GROWER,
            &[
                Field::new("location", "Location id", Kind::Text).required(),
                Field::new("split", "Split off (quantity)", Kind::Number),
            ],
        ),
        Action::with_fields(
            "Record loss",
            "loss",
            GROWER,
            &[
                Field::new("count", "Lost", Kind::Number).required(),
                Field::new("reason", "Reason", Kind::Text).required(),
            ],
        ),
        Action::with_fields(
            "Record health check",
            "health-records",
            GROWER,
            &[
                Field::new("inspection", "Inspection", Kind::Text),
                Field::new("treatment", "Treatment", Kind::Text),
            ],
        ),
    ],
};

const ORDERS: Resource = Resource {
    routes: routes!("/nurs/orders"),
    api: "/nurs/orders",
    title: "Orders",
    nav: Some("Orders"),
    list_key: "items",
    read: &[],
    write: SALES,
    columns: &[
        Field::new("customer", "Customer", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("ready_date", "Ready date", Kind::Text),
    ],
    fields: &[
        Field::new("customer", "Customer", Kind::Text).required(),
        Field::new("ready_date", "Ready date (YYYY-MM-DD)", Kind::Text),
        Field::new("lines", "Lines (JSON)", Kind::Json).required(),
    ],
    create: true,
    actions: &[
        Action::new("Pick", "pick", SALES),
        Action::new("Dispatch", "dispatch", SALES),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[VARIETIES, LOCATIONS, CONTAINERS, BATCHES, ORDERS];

/// The nursery module. Its id is `nurs`.
pub fn module() -> ResourceModule {
    ResourceModule::new("nurs", RESOURCES)
}
