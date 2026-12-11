//! The e-commerce orders module (oms, wave 1): the product catalog and orders.
//!
//! Built on [`tpt_app_erp_resource`], with the checkout screen in [`checkout`]. The server owns every price check, stock reservation and
//! order transition; this crate only describes the screens.

pub mod checkout;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Staff write products and orders (docs/domains/oms.md section 2).
const STAFF: &[&str] = &["staff", "admin"];

/// Every order status, as the server's `OrderStatus` names them. A new order's status is one of these.
const ORDER_STATUSES: &[&str] = &[
    "Cart",
    "Reserved",
    "Paid",
    "Fulfilled",
    "Shipped",
    "Cancelled",
    "ReturnRequested",
    "ReturnAuthorized",
    "ReturnReceived",
    "ReturnRejected",
    "Refunded",
    "Backordered",
];

/// The order states the server accepts as a transition target (docs/domains/oms.md section 4).
/// `ReturnRequested` and `Cart` are not targets: the server refuses them with 422.
const ORDER_STATES: &[&str] = &[
    "Reserved",
    "Paid",
    "Fulfilled",
    "Shipped",
    "Cancelled",
    "Backordered",
    "ReturnAuthorized",
    "ReturnReceived",
    "ReturnRejected",
    "Refunded",
];

const PRODUCTS: Resource = Resource {
    routes: routes!("/oms/products"),
    served: Served::ALL,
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
        Field::new("stock_on_hand", "On hand", Kind::Number).required(),
    ],
    create: true,
    actions: &[],
};

const ORDERS: Resource = Resource {
    routes: routes!("/oms/orders"),
    served: Served::ALL,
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
        Field::new("customer", "Customer id", Kind::Text).required(),
        Field::new("status", "Status", Kind::Choice(ORDER_STATUSES)).required(),
        Field::new("lines", "Lines", Kind::Lines(ORDER_LINE_COLUMNS)).required(),
        Field::new("total", "Total", Kind::Money).required(),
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

/// The orders module, ready to add to a build's module list. Its id is `oms`. It is the generic
/// catalog and order screens plus the checkout.
pub fn module() -> Composite {
    Composite::new(
        "oms",
        vec![
            Box::new(ResourceModule::new("oms", RESOURCES)) as Box<dyn Module>,
            Box::new(checkout::CheckoutModule),
        ],
    )
}

/// The columns of an order line (the server's `OrderLine`).
const ORDER_LINE_COLUMNS: &[Field] = &[
    Field::new("product", "Product id", Kind::Text).required(),
    Field::new("sku", "SKU", Kind::Text).required(),
    Field::new("qty", "Qty", Kind::Number).required(),
    Field::new("unit_price", "Unit price", Kind::Money).required(),
];
