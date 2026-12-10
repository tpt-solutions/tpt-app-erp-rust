//! The transport and fleet module (tms, wave 1): vehicles, drivers, stops, geofences and trips.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns routing, hours-of-service and positions.
//! The map view, the stop scorer and the live position feed are not generic screens; they are not
//! built here.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// Dispatchers plan trips; admins do everything (tms.md section 2).
const DISPATCH: &[&str] = &["dispatcher", "admin"];

const VEHICLES: Resource = Resource {
    routes: routes!("/tms/vehicles"),
    api: "/tms/vehicles",
    title: "Vehicles",
    nav: Some("Vehicles"),
    list_key: "items",
    read: &[],
    write: DISPATCH,
    columns: &[
        Field::new("plate", "Plate", Kind::Text),
        Field::new("capacity", "Capacity", Kind::Decimal),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("plate", "Plate", Kind::Text).required(),
        Field::new("capacity", "Capacity", Kind::Decimal),
        Field::new(
            "status",
            "Status",
            Kind::Choice(&["available", "in_service", "maintenance", "retired"]),
        ),
    ],
    create: true,
    actions: &[],
};

const DRIVERS: Resource = Resource {
    routes: routes!("/tms/drivers"),
    api: "/tms/drivers",
    title: "Drivers",
    nav: Some("Drivers"),
    list_key: "items",
    read: &[],
    write: DISPATCH,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("licence_class", "Licence class", Kind::Text),
        Field::new("duty", "Duty", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("licence_class", "Licence class", Kind::Text),
    ],
    create: true,
    actions: &[Action::with_fields(
        "Set duty",
        "duty",
        &["driver", "dispatcher", "admin"],
        &[Field::new("state", "Duty state", Kind::Text).required()],
    )],
};

const STOPS: Resource = Resource {
    routes: routes!("/tms/stops"),
    api: "/tms/stops",
    title: "Stops",
    nav: Some("Stops"),
    list_key: "items",
    read: &[],
    write: DISPATCH,
    columns: &[
        Field::new("address", "Address", Kind::Text),
        Field::new("demand", "Demand", Kind::Decimal),
    ],
    fields: &[
        Field::new("address", "Address", Kind::Text).required(),
        Field::new("demand", "Demand", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const GEOFENCES: Resource = Resource {
    routes: routes!("/tms/geofences"),
    api: "/tms/geofences",
    title: "Geofences",
    nav: None,
    list_key: "items",
    read: &[],
    write: DISPATCH,
    columns: &[Field::new("name", "Name", Kind::Text)],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("shape", "Shape (JSON)", Kind::Json).required(),
    ],
    create: true,
    actions: &[],
};

const TRIPS: Resource = Resource {
    routes: routes!("/tms/trips"),
    api: "/tms/trips",
    title: "Trips",
    nav: Some("Trips"),
    list_key: "items",
    read: &[],
    write: DISPATCH,
    columns: &[
        Field::new("vehicle", "Vehicle", Kind::Text),
        Field::new("driver", "Driver", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("vehicle", "Vehicle id", Kind::Text).required(),
        Field::new("driver", "Driver id", Kind::Text),
        Field::new("stops", "Stops (JSON array of ids)", Kind::Json),
    ],
    create: true,
    actions: &[Action::new("Optimise route", "optimise", DISPATCH)],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[VEHICLES, DRIVERS, STOPS, GEOFENCES, TRIPS];

/// The transport module. Its id is `tms`.
pub fn module() -> ResourceModule {
    ResourceModule::new("tms", RESOURCES)
}
