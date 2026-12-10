//! The e-commerce orders module (oms, wave 1): the product catalog and orders.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns every price check, stock reservation and
//! order transition; this crate only describes the screens. Checkout (a bare JSON array body with
//! a plain-text error contract) and the customer basket are not built here yet.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// Staff write products and orders (docs/domains/oms.md section 2).
const STAFF: &[&str] = &["staff", "admin"];

/// The order states the server accepts as a transition target (docs/domains/oms.md section 4).
const ORDER_STATES: &[&str] = &[
    "Reserved",
    "Paid",
    "Fulfilled",
    "Shipped",
    "Cancelled",
    "Backordered",
    "ReturnRequested",
    "ReturnAuthorized",
    "ReturnReceived",
    "ReturnRejected",
    "Refunded",
];

const PRODUCTS: Resource = Resource {
    routes: routes!("/oms/products"),
    api: "/oms/products",
    title: "Products",
    nav: Some("Products"),
    list_key: "items",
    read: &[],
    write: STAFF,
    columns: &[
        Field::new("sku", "SKU", Kind::Text),
        Field::new("name", "Name", Kind::Text),
        Field::new("price", "Price", Kind::Money),
        Field::new("stock_on_hand", "On hand", Kind::Number),
    ],
    fields: &[
        Field::new("sku", "SKU", Kind::Text).required(),
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("price", "Price", Kind::Money).required(),
        Field::new("stock_on_hand", "On hand", Kind::Number),
    ],
    create: true,
    actions: &[],
};

const ORDERS: Resource = Resource {
    routes: routes!("/oms/orders"),
    api: "/oms/orders",
    title: "Orders",
    nav: Some("Orders"),
    list_key: "items",
    read: &[],
    write: STAFF,
    columns: &[
        Field::new("customer", "Customer", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("total", "Total", Kind::Money),
    ],
    fields: &[
        Field::new("customer", "Customer", Kind::Text).required(),
        Field::new("lines", "Lines", Kind::Json),
    ],
    create: true,
    actions: &[Action::with_fields(
        "Move to state",
        "transition",
        STAFF,
        &[Field::new("to", "New state", Kind::Choice(ORDER_STATES)).required()],
    )],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[PRODUCTS, ORDERS];

/// The orders module, ready to add to a build's module list. Its id is `oms`.
pub fn module() -> ResourceModule {
    ResourceModule::new("oms", RESOURCES)
}
