//! The real estate module (re, wave 5): properties, units, tenants, leases, charges, payments and
//! maintenance requests.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the lease states, the charge runs and the
//! trust accounting. The occupancy calendar, the arrears view and the owner statement are not built
//! here. Trust accounting is a regulated area: a legal and accounting review is still open (TODO.md).

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// Property managers run the portfolio, leases and charges.
const MANAGER: &[&str] = &["property_manager", "admin"];
/// Bookkeepers record payments.
const BOOKKEEPER: &[&str] = &["bookkeeper", "admin"];

const PROPERTIES: Resource = Resource {
    routes: routes!("/re/properties"),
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
        Field::new("property", "Property id", Kind::Text).required(),
        Field::new("label", "Label", Kind::Text).required(),
        Field::new("rent", "Rent", Kind::Money),
    ],
    create: true,
    actions: &[],
};

const TENANTS: Resource = Resource {
    routes: routes!("/re/tenants"),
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
        Field::new("unit", "Unit id", Kind::Text).required(),
        Field::new("tenant", "Tenant id", Kind::Text).required(),
        Field::new("starts", "Starts (YYYY-MM-DD)", Kind::Text),
        Field::new("ends", "Ends (YYYY-MM-DD)", Kind::Text),
        Field::new("rent", "Rent", Kind::Money).required(),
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
    api: "/re/maintenance",
    title: "Maintenance requests",
    nav: Some("Maintenance"),
    list_key: "maintenance",
    read: &[],
    write: &["tenant", "property_manager", "admin"],
    columns: &[
        Field::new("subject", "Subject", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("unit", "Unit id", Kind::Text).required(),
        Field::new("subject", "Subject", Kind::Text).required(),
        Field::new("description", "Description", Kind::Text),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[PROPERTIES, UNITS, TENANTS, LEASES, CHARGE_RUNS, MAINTENANCE];

/// The real estate module. Its id is `re`.
pub fn module() -> ResourceModule {
    ResourceModule::new("re", RESOURCES)
}
