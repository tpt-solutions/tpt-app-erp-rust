//! The transport and fleet module (tms, wave 1): vehicles, drivers, stops, geofences and trips.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns routing, hours-of-service and positions. The
//! stop scorer is a form built in [`scorer`], the driver hours in [`hours`], the fleet overview with its
//! map and live position feed in [`overview`], and the trip detail with its optimise in [`trip`].

pub mod hours;
pub mod overview;
pub mod scorer;
pub mod trip;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Routes, Served,
};

/// Dispatchers plan trips; admins do everything (tms.md section 2).
const DISPATCH: &[&str] = &["dispatcher", "admin"];

const VEHICLES: Resource = Resource {
    routes: routes!("/tms/vehicles"),
    served: Served::ALL,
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
        Field::new("capacity_kg", "Capacity kg", Kind::Number).required(),
    ],
    create: true,
    actions: &[],
};

/// The driver edit form lives at `/tms/drivers/:id/edit`, so `/tms/drivers/:id` is the hours and duty screen built
/// in [`hours`].
const DRIVERS: Resource = Resource {
    routes: Routes {
        list: "/tms/drivers",
        new: "/tms/drivers/new",
        detail: "/tms/drivers/:id/edit",
    },
    served: Served::ALL,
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
        Field::new("licence_no", "Licence no", Kind::Text).required(),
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
    served: Served::ALL,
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
        Field::new("code", "Code", Kind::Text).required(),
        Field::new("lat", "Lat", Kind::Float).required(),
        Field::new("lng", "Lng", Kind::Float).required(),
    ],
    create: true,
    actions: &[],
};

const GEOFENCES: Resource = Resource {
    routes: routes!("/tms/geofences"),
    served: Served::ALL,
    api: "/tms/geofences",
    title: "Geofences",
    nav: None,
    list_key: "items",
    read: &[],
    write: DISPATCH,
    columns: &[Field::new("name", "Name", Kind::Text)],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new(
            "fence",
            "Fence (JSON: {\"Circle\": {...}} or {\"Polygon\": {...}})",
            Kind::Json,
        )
        .required(),
    ],
    create: true,
    actions: &[],
};

/// The trip detail is the bespoke screen in [`trip`], so the trip's edit form moves to `/tms/trips/:id/edit`.
const TRIPS: Resource = Resource {
    routes: Routes {
        list: "/tms/trips",
        new: "/tms/trips/new",
        detail: "/tms/trips/:id/edit",
    },
    served: Served::ALL,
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
        Field::new("name", "Name", Kind::Text).required(),
        Field::new(
            "vehicle",
            "Vehicle id",
            Kind::Ref {
                path: "/tms/vehicles",
                list_key: "items",
            },
        ),
        Field::new("stop_ids", "Stop ids", Kind::Json).required(),
    ],
    create: true,
    actions: &[Action::new("Optimise route", "optimise", DISPATCH)],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[VEHICLES, DRIVERS, STOPS, GEOFENCES, TRIPS];

/// The transport module. Its id is `tms`.
pub fn module() -> Composite {
    Composite::new(
        "tms",
        vec![
            Box::new(ResourceModule::new("tms", RESOURCES)) as Box<dyn Module>,
            Box::new(hours::HoursModule),
            Box::new(scorer::ScorerModule),
            Box::new(overview::OverviewModule),
            Box::new(trip::TripModule),
        ],
    )
}
