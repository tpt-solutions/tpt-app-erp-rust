//! The real estate module (re, wave 5): properties, units, tenants, leases, charges, payments and
//! maintenance requests.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the lease states, the charge runs and the
//! trust accounting. The arrears report is a read-only summary, built in [`arrears`]. The occupancy
//! calendar is in [`occupancy`]. The owner statement is built in [`owner`]. Trust accounting is a regulated area: a legal
//! and accounting review is still open (TODO.md).

pub mod arrears;
pub mod occupancy;
pub mod owner;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Property managers run the portfolio, leases and charges.
const MANAGER: &[&str] = &["property_manager", "admin"];
/// Bookkeepers record payments.
const BOOKKEEPER: &[&str] = &["bookkeeper", "admin"];

const PROPERTIES: Resource = Resource {
    routes: routes!("/re/properties"),
    served: Served {
        list: true,
        detail: true,
        save: false,
    },
    api: "/re/properties",
    title: "Properties",
    nav: Some("Properties"),
    list_key: "properties",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("address", "Address", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("address", "Address", Kind::Text).required(),
    ],
    create: true,
    actions: &[],
};

const UNITS: Resource = Resource {
    routes: routes!("/re/units"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/re/units",
    title: "Units",
    nav: Some("Units"),
    list_key: "units",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("label", "Label", Kind::Text),
        Field::new("property", "Property", Kind::Text),
        Field::new("rent", "Rent", Kind::Money),
    ],
    fields: &[
        Field::new("property", "Property id", Kind::Text),
        Field::new("label", "Label", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const TENANTS: Resource = Resource {
    routes: routes!("/re/tenants"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/re/tenants",
    title: "Tenants",
    nav: Some("Tenants"),
    list_key: "tenants",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("email", "Email", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("email", "Email", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const LEASES: Resource = Resource {
    routes: routes!("/re/leases"),
    served: Served::ALL,
    api: "/re/leases",
    title: "Leases",
    nav: Some("Leases"),
    list_key: "leases",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("unit", "Unit", Kind::Text),
        Field::new("tenant", "Tenant", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("rent", "Rent", Kind::Money),
    ],
    fields: &[
        Field::new(
            "unit",
            "Unit id",
            Kind::Ref {
                path: "/re/units",
                list_key: "units",
            },
        ),
        Field::new(
            "tenant",
            "Tenant id",
            Kind::Ref {
                path: "/re/tenants",
                list_key: "tenants",
            },
        ),
        Field::new("start", "Start", Kind::Text),
        Field::new("end", "End", Kind::Text),
        Field::new("rent", "Rent", Kind::Money),
        Field::new("deposit", "Deposit", Kind::Money),
    ],
    create: true,
    actions: &[
        Action::new("Activate", "activate", MANAGER),
        Action::new("Terminate", "terminate", MANAGER),
        Action::new("Renew", "renew", MANAGER),
        Action::with_fields(
            "Record payment",
            "payments",
            BOOKKEEPER,
            &[
                Field::new("amount", "Amount", Kind::Money).required(),
                Field::new("date", "Date (YYYY-MM-DD)", Kind::Text),
            ],
        ),
    ],
};

const CHARGE_RUNS: Resource = Resource {
    routes: routes!("/re/charge-runs"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/re/charge-runs",
    title: "Charge runs",
    nav: None,
    list_key: "",
    read: &[],
    write: MANAGER,
    columns: &[],
    fields: &[Field::new("period", "Period (YYYY-MM)", Kind::Text).required()],
    create: true,
    actions: &[],
};

const MAINTENANCE: Resource = Resource {
    routes: routes!("/re/maintenance"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/re/maintenance",
    title: "Maintenance requests",
    nav: Some("Maintenance"),
    list_key: "maintenance",
    read: &[],
    write: MANAGER,
    columns: &[
        Field::new("subject", "Subject", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("property", "Property", Kind::Text),
        Field::new("description", "Description", Kind::Text),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[PROPERTIES, UNITS, TENANTS, LEASES, CHARGE_RUNS, MAINTENANCE];

/// The real estate module. Its id is `re`.
pub fn module() -> Composite {
    Composite::new(
        "re",
        vec![
            Box::new(ResourceModule::new("re", RESOURCES)) as Box<dyn Module>,
            Box::new(arrears::ArrearsModule),
            Box::new(occupancy::OccupancyModule),
            Box::new(owner::OwnerModule),
        ],
    )
}
