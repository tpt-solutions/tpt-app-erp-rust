//! The procurement module (proc, wave 2): suppliers, requisitions, purchase orders and receipts.
//!
//! Built on [`tpt_app_erp_resource`]. The server runs the approval states, the over-receipt check
//! and the stock postings. The receiving screen (barcode or keyboard entry) is bespoke and is not
//! built here; the purchase order's receipt action covers the same entry. The requisition approval queue is
//! built in [`approvals`].

pub mod approvals;
pub mod order_approvals;
pub mod receive;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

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
        Field::new("lines", "Lines", Kind::Lines(REQUISITION_LINE_COLUMNS)).required(),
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
        Field::new(
            "supplier",
            "Supplier id",
            Kind::Ref {
                path: "/proc/suppliers",
                list_key: "items",
            },
        )
        .required(),
        Field::new("expected", "Expected (YYYY-MM-DD)", Kind::Text).required(),
        Field::new("lines", "Lines", Kind::Lines(ORDER_LINE_COLUMNS)).required(),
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
            &[Field::new("lines", "Received lines", Kind::Lines(RECEIPT_LINE_COLUMNS)).required()],
        ),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[SUPPLIERS, REQUISITIONS, ORDERS];

/// The procurement module. Its id is `proc`.
pub fn module() -> Composite {
    Composite::new(
        "proc",
        vec![
            Box::new(ResourceModule::new("proc", RESOURCES)) as Box<dyn Module>,
            Box::new(approvals::ApprovalModule),
            Box::new(order_approvals::OrderApprovalModule),
            Box::new(receive::ReceiveModule),
        ],
    )
}

/// The columns of a requisition line (the server's `RequisitionLine`). The estimate becomes the
/// price until a buyer changes it.
const REQUISITION_LINE_COLUMNS: &[Field] = &[
    Field::new("item", "Item", Kind::Text).required(),
    Field::new("qty", "Qty", Kind::Decimal).required(),
    Field::new("est_unit_cost", "Estimated unit cost", Kind::Money).required(),
];

/// The columns of an order line (the server's `OrderLineIn`).
const ORDER_LINE_COLUMNS: &[Field] = &[
    Field::new("item", "Item", Kind::Text).required(),
    Field::new("qty", "Qty", Kind::Decimal).required(),
    Field::new("unit_cost", "Unit cost", Kind::Money).required(),
];

/// The columns of a received line (the server's `ReceiptLineIn`): the order line it is against.
const RECEIPT_LINE_COLUMNS: &[Field] = &[
    Field::new("line", "Order line number", Kind::Number).required(),
    Field::new("qty", "Qty received", Kind::Decimal).required(),
    Field::new("lot", "Lot", Kind::Text),
];
