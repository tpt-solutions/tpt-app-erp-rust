//! The procurement module (proc, wave 2): suppliers, requisitions, purchase orders and receipts.
//!
//! Built on [`tpt_app_erp_resource`]. The server runs the approval states, the over-receipt check
//! and the stock postings. The receiving screen (barcode or keyboard entry) is bespoke and is not
//! built here; the purchase order's receipt action covers the same entry.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule, Served};

/// Buyers manage suppliers and purchase orders.
const BUYER: &[&str] = &["buyer", "admin"];
/// Requesters raise requisitions; approvers approve or reject them.
const REQUESTER: &[&str] = &["requester", "approver", "admin"];
const APPROVER: &[&str] = &["approver", "admin"];
/// Receivers record goods received against a purchase order.
const RECEIVER: &[&str] = &["receiver", "admin"];

const SUPPLIERS: Resource = Resource {
    routes: routes!("/proc/suppliers"),
    served: Served::ALL,
    api: "/proc/suppliers",
    title: "Suppliers",
    nav: Some("Suppliers"),
    list_key: "items",
    read: &[],
    write: BUYER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("terms", "Terms (days)", Kind::Number),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("terms_days", "Terms days", Kind::Number).required(),
        Field::new("active", "Active", Kind::Check).required(),
    ],
    create: true,
    actions: &[],
};

const REQUISITIONS: Resource = Resource {
    routes: routes!("/proc/requisitions"),
    served: Served::ALL,
    api: "/proc/requisitions",
    title: "Requisitions",
    nav: Some("Requisitions"),
    list_key: "requisitions",
    read: &[],
    write: REQUESTER,
    columns: &[
        Field::new("description", "Description", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("needed_by", "Needed by (YYYY-MM-DD)", Kind::Text).required(),
        Field::new("lines", "Lines (JSON)", Kind::Json).required(),
    ],
    create: true,
    actions: &[
        Action::new("Submit", "submit", REQUESTER),
        Action::new("Approve", "approve", APPROVER),
        Action::new("Reject", "reject", APPROVER),
        Action::new("Convert to purchase order", "to-po", BUYER),
    ],
};

const ORDERS: Resource = Resource {
    routes: routes!("/proc/orders"),
    served: Served::ALL,
    api: "/proc/orders",
    title: "Purchase orders",
    nav: Some("Purchase orders"),
    list_key: "orders",
    read: &[],
    write: BUYER,
    columns: &[
        Field::new("supplier", "Supplier", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("total", "Total", Kind::Money),
    ],
    fields: &[
        Field::new("supplier", "Supplier id", Kind::Text).required(),
        Field::new("expected", "Expected (YYYY-MM-DD)", Kind::Text).required(),
        Field::new("lines", "Lines (JSON)", Kind::Json).required(),
    ],
    create: true,
    actions: &[
        Action::new("Submit", "submit", BUYER),
        Action::new("Approve", "approve", APPROVER),
        Action::new("Cancel", "cancel", BUYER),
        Action::new("Close", "close", BUYER),
        Action::with_fields(
            "Record receipt",
            "receipts",
            RECEIVER,
            &[Field::new("lines", "Received lines (JSON)", Kind::Json).required()],
        ),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[SUPPLIERS, REQUISITIONS, ORDERS];

/// The procurement module. Its id is `proc`.
pub fn module() -> ResourceModule {
    ResourceModule::new("proc", RESOURCES)
}
