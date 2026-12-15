//! The marina module (marina, wave 6): berths, vessels, owners, bookings, haul-outs, yard work orders,
//! meter readings and billing runs.
//!
//! Built on [`tpt_app_erp_resource`]. The server checks berth fit and availability, computes the
//! quote and runs the seasonal billing. The berth map by dock is in [`map`] and the yard calendar
//! of haul-outs in [`yard`]; both place records with the K13 booking grid over the shared [`calendar`].
//! The booking form's live fit check is not built here. Liens are a regulated area: a legal and
//! accounting review is still open (TODO.md).

pub mod calendar;
pub mod map;
pub mod yard;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Dockmasters run berths, vessels, owners and bookings.
const DOCKMASTER: &[&str] = &["dockmaster", "admin"];
/// Yard managers run haul-outs and yard work orders.
const YARD: &[&str] = &["yard_manager", "admin"];
/// The office runs billing.
const OFFICE: &[&str] = &["office", "admin"];

const BERTHS: Resource = Resource {
    routes: routes!("/marina/berths"),
    served: Served {
        list: true,
        detail: false,
        save: true,
    },
    api: "/marina/berths",
    title: "Berths",
    nav: Some("Berths"),
    list_key: "berths",
    read: &[],
    write: DOCKMASTER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("dock", "Dock", Kind::Text),
        Field::new("max_loa", "Max length", Kind::Decimal),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("dock", "Dock", Kind::Text),
        Field::new("length", "Length", Kind::Decimal),
        Field::new("max_beam", "Max beam", Kind::Decimal),
        Field::new("max_draft", "Max draft", Kind::Decimal),
        Field::new("monthly_rate", "Monthly rate", Kind::Money),
        Field::new("nightly_rate", "Nightly rate", Kind::Money),
    ],
    create: true,
    actions: &[],
};

const VESSELS: Resource = Resource {
    routes: routes!("/marina/vessels"),
    served: Served {
        list: true,
        detail: false,
        save: true,
    },
    api: "/marina/vessels",
    title: "Vessels",
    nav: Some("Vessels"),
    list_key: "vessels",
    read: &[],
    write: DOCKMASTER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("loa", "Length", Kind::Decimal),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("registration", "Registration", Kind::Text),
        Field::new("length", "Length", Kind::Decimal),
        Field::new("beam", "Beam", Kind::Decimal),
        Field::new("draft", "Draft", Kind::Decimal),
        Field::new(
            "owner",
            "Owner id",
            Kind::Ref {
                path: "/marina/owners",
                list_key: "owners",
            },
        ),
    ],
    create: true,
    actions: &[],
};

const OWNERS: Resource = Resource {
    routes: routes!("/marina/owners"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/marina/owners",
    title: "Owners",
    nav: Some("Owners"),
    list_key: "owners",
    read: &[],
    write: DOCKMASTER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("email", "Email", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("contact", "Contact", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const BOOKINGS: Resource = Resource {
    routes: routes!("/marina/bookings"),
    served: Served::ALL,
    api: "/marina/bookings",
    title: "Bookings",
    nav: Some("Bookings"),
    list_key: "bookings",
    read: &[],
    write: DOCKMASTER,
    columns: &[
        Field::new("vessel", "Vessel", Kind::Text),
        Field::new("berth", "Berth", Kind::Text),
        Field::new("starts", "Starts", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "berth",
            "Berth id",
            Kind::Ref {
                path: "/marina/berths",
                list_key: "berths",
            },
        ),
        Field::new(
            "vessel",
            "Vessel id",
            Kind::Ref {
                path: "/marina/vessels",
                list_key: "vessels",
            },
        ),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("start", "Start", Kind::Text),
        Field::new("end", "End", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::new("Arrive", "arrive", DOCKMASTER),
        Action::new("Depart", "depart", DOCKMASTER),
    ],
};

const HAULOUTS: Resource = Resource {
    routes: routes!("/marina/haulouts"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/marina/haulouts",
    title: "Haul-outs",
    nav: Some("Haul-outs"),
    list_key: "haulouts",
    read: &[],
    write: YARD,
    columns: &[
        Field::new("vessel", "Vessel", Kind::Text),
        Field::new("lift_date", "Lift date", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "vessel",
            "Vessel id",
            Kind::Ref {
                path: "/marina/vessels",
                list_key: "vessels",
            },
        ),
        Field::new("scheduled_on", "Scheduled on", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const YARD_WORK: Resource = Resource {
    routes: routes!("/marina/work-orders"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/marina/work-orders",
    title: "Yard work orders",
    nav: Some("Yard work"),
    list_key: "work_orders",
    read: &[],
    write: YARD,
    columns: &[
        Field::new("vessel", "Vessel", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("total", "Total", Kind::Money),
    ],
    fields: &[
        Field::new(
            "vessel",
            "Vessel id",
            Kind::Ref {
                path: "/marina/vessels",
                list_key: "vessels",
            },
        )
        .required(),
        Field::new("description", "Description", Kind::Text).required(),
    ],
    create: true,
    actions: &[],
};

const METERS: Resource = Resource {
    routes: routes!("/marina/meters"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/marina/meters/readings",
    title: "Meter readings",
    nav: None,
    list_key: "",
    read: &[],
    write: DOCKMASTER,
    columns: &[],
    fields: &[
        Field::new(
            "berth",
            "Berth id",
            Kind::Ref {
                path: "/marina/berths",
                list_key: "berths",
            },
        ),
        Field::new("meter", "Meter", Kind::Text),
        Field::new("reading", "Reading", Kind::Decimal),
        Field::new("taken_on", "Taken on", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const BILLING_RUNS: Resource = Resource {
    routes: routes!("/marina/billing"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/marina/billing-runs",
    title: "Billing runs",
    nav: None,
    list_key: "",
    read: &[],
    write: OFFICE,
    columns: &[],
    fields: &[Field::new("period", "Period (YYYY-MM)", Kind::Text).required()],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[
    BERTHS,
    VESSELS,
    OWNERS,
    BOOKINGS,
    HAULOUTS,
    YARD_WORK,
    METERS,
    BILLING_RUNS,
];

/// The marina module. Its id is `marina`: the generic resource screens plus the berth map and the yard calendar.
pub fn module() -> Composite {
    Composite::new(
        "marina",
        vec![
            Box::new(ResourceModule::new("marina", RESOURCES)) as Box<dyn Module>,
            Box::new(map::MapModule),
            Box::new(yard::YardModule),
        ],
    )
}
