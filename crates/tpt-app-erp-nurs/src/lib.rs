//! The nursery module (nurs, wave 6): varieties, locations, batches, moves, losses, health records
//! and orders.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the stage changes, the live-count check on a
//! loss and the order allocations. The availability view by ready date is built in [`availability`]. The
//! bench and bay map is built in [`map`]. The grower round is in [`round`]. The containers
//! resource was removed: the server has no `/nurs/containers` route.

pub mod availability;
pub mod map;
pub mod round;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Managers write the catalogue: varieties and locations.
const MANAGER: &[&str] = &["manager", "admin"];
/// Growers move batches, record losses and health.
const GROWER: &[&str] = &["grower", "manager", "admin"];
/// Sales staff take and dispatch orders.
const SALES: &[&str] = &["sales", "manager", "admin"];

/// The batch stages the server accepts (nurs.md section 4 gives sown to potted as the example).
const STAGES: &[&str] = &["Sown", "Potted", "Growing", "Ready", "Dispatched"];

const VARIETIES: Resource = Resource {
    routes: routes!("/nurs/varieties"),
    served: Served {
        list: true,
        detail: false,
        save: true,
    },
    api: "/nurs/varieties",
    title: "Varieties",
    nav: Some("Varieties"),
    list_key: "varieties",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("family", "Family", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("botanical", "Botanical", Kind::Text),
        Field::new("unit_price", "Unit price", Kind::Money),
    ],
    create: true,
    actions: &[],
};

const LOCATIONS: Resource = Resource {
    routes: routes!("/nurs/locations"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/nurs/locations",
    title: "Locations",
    nav: Some("Locations"),
    list_key: "locations",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("code", "Code", Kind::Text),
        Field::new("name", "Name", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("capacity", "Capacity", Kind::Number),
    ],
    create: true,
    actions: &[],
};

const BATCHES: Resource = Resource {
    routes: routes!("/nurs/batches"),
    served: Served::ALL,
    api: "/nurs/batches",
    title: "Batches",
    nav: Some("Batches"),
    list_key: "batches",
    read: &[],
    write: GROWER,
    columns: &[
        Field::new("variety", "Variety", Kind::Text),
        Field::new("stage", "Stage", Kind::Text),
        Field::new("quantity", "Quantity", Kind::Number),
    ],
    fields: &[
        Field::new("variety", "Variety id", Kind::Text),
        Field::new("count", "Count", Kind::Number),
        Field::new(
            "location",
            "Location id",
            Kind::Ref {
                path: "/nurs/locations",
                list_key: "locations",
            },
        ),
        Field::new("source", "Source", Kind::Text),
        Field::new("ready_on", "Ready on", Kind::Text),
        Field::new("unit_cost", "Unit cost", Kind::Money),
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
                Field::new("to_location", "To location", Kind::Text),
                Field::new("count", "Count", Kind::Number),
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
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/nurs/orders",
    title: "Orders",
    nav: Some("Orders"),
    list_key: "orders",
    read: &[],
    write: SALES,
    columns: &[
        Field::new("customer", "Customer", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("ready_date", "Ready date", Kind::Text),
    ],
    fields: &[
        Field::new("customer", "Customer", Kind::Text),
        Field::new("variety", "Variety", Kind::Text),
        Field::new("quantity", "Quantity", Kind::Number),
        Field::new("needed_on", "Needed on", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::new("Pick", "pick", SALES),
        Action::new("Dispatch", "dispatch", SALES),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[VARIETIES, LOCATIONS, BATCHES, ORDERS];

/// The nursery module. Its id is `nurs`.
pub fn module() -> Composite {
    Composite::new(
        "nurs",
        vec![
            Box::new(ResourceModule::new("nurs", RESOURCES)) as Box<dyn Module>,
            Box::new(availability::AvailabilityModule),
            Box::new(map::MapModule),
            Box::new(round::RoundModule),
        ],
    )
}
