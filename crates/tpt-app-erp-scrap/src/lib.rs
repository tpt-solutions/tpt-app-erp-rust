//! The scrap and recycling module (scrap, wave 6): sellers, materials, prices, tickets, payouts and
//! loads.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the ticket states, the grading and the payout
//! amounts. The weigh station with its live scale reading is a bespoke screen and is not built here;
//! the scale feed reaches the server over MQTT, never the app. The stock view by material is built in
//! [`stock`].

pub mod outbound;
pub mod stock;
pub mod weigh;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Buyers manage sellers, materials, prices, lines and payouts.
const BUYER: &[&str] = &["buyer", "admin"];
/// Scale operators weigh tickets.
const SCALE: &[&str] = &["scale_operator", "buyer", "admin"];
/// Dispatchers build outbound loads.
const DISPATCHER: &[&str] = &["dispatcher", "admin"];

const SELLERS: Resource = Resource {
    routes: routes!("/scrap/sellers"),
    served: Served {
        list: true,
        detail: false,
        save: true,
    },
    api: "/scrap/sellers",
    title: "Sellers",
    nav: Some("Sellers"),
    list_key: "sellers",
    read: &[],
    write: BUYER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("tax_id", "Tax id", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("id_reference", "Id reference", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const MATERIALS: Resource = Resource {
    routes: routes!("/scrap/materials"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/scrap/materials",
    title: "Materials",
    nav: Some("Materials"),
    list_key: "materials",
    read: &[],
    write: BUYER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("unit", "Unit", Kind::Text),
    ],
    fields: &[Field::new("name", "Name", Kind::Text)],
    create: true,
    actions: &[],
};

const PRICES: Resource = Resource {
    routes: routes!("/scrap/prices"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/scrap/price-list",
    title: "Price list",
    nav: Some("Prices"),
    list_key: "prices",
    read: &[],
    write: BUYER,
    columns: &[
        Field::new("material", "Material", Kind::Text),
        Field::new("price", "Price", Kind::Decimal),
        Field::new("currency", "Currency", Kind::Text),
    ],
    fields: &[
        Field::new(
            "material",
            "Material id",
            Kind::Ref {
                path: "/scrap/materials",
                list_key: "materials",
            },
        ),
        Field::new("unit_price", "Unit price", Kind::Money),
    ],
    create: true,
    actions: &[],
};

const TICKETS: Resource = Resource {
    routes: routes!("/scrap/tickets"),
    served: Served {
        list: true,
        detail: true,
        save: false,
    },
    api: "/scrap/tickets",
    title: "Tickets",
    nav: Some("Tickets"),
    list_key: "tickets",
    read: &[],
    write: SCALE,
    columns: &[
        Field::new("seller", "Seller", Kind::Text),
        Field::new("direction", "Direction", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("amount", "Amount due", Kind::Money),
    ],
    fields: &[
        Field::new(
            "seller",
            "Seller id",
            Kind::Ref {
                path: "/scrap/sellers",
                list_key: "sellers",
            },
        )
        .required(),
        Field::new("direction", "Direction", Kind::Choice(&["in", "out"])).required(),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Record weight",
            "weigh",
            SCALE,
            &[
                Field::new("kind", "Gross or tare", Kind::Choice(&["gross", "tare"])),
                Field::new("kilograms", "Kilograms", Kind::Decimal),
                Field::new("source", "Source", Kind::Text),
                Field::new("reason", "Reason", Kind::Text),
            ],
        ),
        Action::with_fields(
            "Add graded line",
            "lines",
            BUYER,
            &[
                Field::new(
                    "material",
                    "Material id",
                    Kind::Ref {
                        path: "/scrap/materials",
                        list_key: "materials",
                    },
                ),
                Field::new("kilograms", "Kilograms", Kind::Decimal),
                Field::new("unit_price", "Unit price", Kind::Money),
                Field::new("deduction_pct", "Deduction pct", Kind::Decimal),
            ],
        ),
        Action::new("Close ticket", "close", BUYER),
        Action::new("Void ticket", "void", &["admin"]),
    ],
};

const PAYOUTS: Resource = Resource {
    routes: routes!("/scrap/payouts"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/scrap/payouts",
    title: "Payouts",
    nav: None,
    list_key: "",
    read: &[],
    write: BUYER,
    columns: &[],
    fields: &[
        Field::new(
            "ticket",
            "Ticket id",
            Kind::Ref {
                path: "/scrap/tickets",
                list_key: "tickets",
            },
        ),
        Field::new("method", "Method", Kind::Choice(&["cash", "transfer"])),
        Field::new("reference", "Reference", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const LOADS: Resource = Resource {
    routes: routes!("/scrap/loads"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/scrap/loads",
    title: "Outbound loads",
    nav: Some("Loads"),
    list_key: "loads",
    read: &[],
    write: DISPATCHER,
    columns: &[
        Field::new("destination", "Destination", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "material",
            "Material id",
            Kind::Ref {
                path: "/scrap/materials",
                list_key: "materials",
            },
        ),
        Field::new("kilograms", "Kilograms", Kind::Decimal),
        Field::new("buyer", "Buyer", Kind::Text),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[SELLERS, MATERIALS, PRICES, TICKETS, PAYOUTS, LOADS];

/// The scrap and recycling module. Its id is `scrap`.
pub fn module() -> Composite {
    Composite::new(
        "scrap",
        vec![
            Box::new(ResourceModule::new("scrap", RESOURCES)) as Box<dyn Module>,
            Box::new(stock::StockModule),
            Box::new(weigh::WeighModule),
            Box::new(outbound::OutboundModule),
        ],
    )
}
