//! The payables module (ap, wave 2): vendors, bills, approvals and payments.
//!
//! Built on [`tpt_app_erp_resource`]. The server runs the three-way match, the approval rules and
//! the ledger posting. The bill match panel is in [`bill`], the payment screen in [`payment`], and
//! the approval queue in [`approvals`]; the generic bill editor and its actions cover the lines and
//! the flow. The payables ageing report is a read-only summary, built in [`ageing`].

pub mod ageing;
pub mod approvals;
pub mod bank_changes;
pub mod bill;
pub mod payment;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Routes, Served,
};

/// AP clerks prepare vendors and bills.
const CLERK: &[&str] = &["ap_clerk", "admin"];
/// Approvers approve or reject bills and vendor bank changes. The server refuses a clerk approving
/// their own bill.
const APPROVER: &[&str] = &["approver", "admin"];
/// Treasurers pay bills.
const TREASURER: &[&str] = &["treasurer", "admin"];

const VENDORS: Resource = Resource {
    routes: routes!("/ap/vendors"),
    served: Served::ALL,
    api: "/ap/vendors",
    title: "Vendors",
    nav: Some("Vendors"),
    list_key: "items",
    read: &[],
    write: CLERK,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("terms", "Terms (days)", Kind::Number),
        Field::new("active", "Active", Kind::Check),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("terms_days", "Terms days", Kind::Number).required(),
        Field::new("tax_id", "Tax id", Kind::Text),
        Field::new("active", "Active", Kind::Check).required(),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Request bank change",
            "bank-change",
            CLERK,
            &[Field::new("account", "New bank account", Kind::Text).required()],
        ),
        Action::new("Approve bank change", "bank-change/approve", APPROVER),
    ],
};

/// The bill detail is the match panel in [`bill`], so the bill's editor (lines and actions) moves to `/ap/bills/:id/edit`.
const BILLS: Resource = Resource {
    routes: Routes {
        list: "/ap/bills",
        new: "/ap/bills/new",
        detail: "/ap/bills/:id/edit",
    },
    served: Served::ALL,
    api: "/ap/bills",
    title: "Bills",
    nav: Some("Bills"),
    list_key: "bills",
    read: &[],
    write: CLERK,
    columns: &[
        Field::new("vendor", "Vendor", Kind::Text),
        Field::new("vendor_ref", "Vendor reference", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("total", "Total", Kind::Money),
    ],
    fields: &[
        Field::new(
            "vendor",
            "Vendor id",
            Kind::Ref {
                path: "/ap/vendors",
                list_key: "items",
            },
        )
        .required(),
        Field::new("vendor_ref", "Vendor reference", Kind::Text).required(),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
        Field::new("due", "Due (YYYY-MM-DD)", Kind::Text),
        Field::new("po", "Purchase order id", Kind::Text),
        Field::new("lines", "Lines", Kind::Lines(BILL_LINE_COLUMNS)).required(),
    ],
    create: true,
    actions: &[
        Action {
            from: &["draft"],
            ..Action::new("Submit for approval", "submit", CLERK)
        },
        Action {
            from: &["pending_approval"],
            ..Action::new("Approve", "approve", APPROVER)
        },
        Action {
            from: &["pending_approval"],
            ..Action::new("Reject", "reject", APPROVER)
        },
    ],
};

const PAYMENTS: Resource = Resource {
    routes: routes!("/ap/payments"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/ap/payments",
    title: "Payments",
    nav: None,
    list_key: "",
    read: &[],
    write: TREASURER,
    columns: &[],
    fields: &[
        Field::new("allocations", "Allocations", Kind::Json).required(),
        Field::new("method", "Method", Kind::Text).required(),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
    ],
    // The form is the bespoke screen in `payment`, at /ap/payments/new.
    create: false,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[VENDORS, BILLS, PAYMENTS];

/// The payables module. Its id is `ap`.
pub fn module() -> Composite {
    Composite::new(
        "ap",
        vec![
            Box::new(ResourceModule::new("ap", RESOURCES)) as Box<dyn Module>,
            Box::new(ageing::AgeingModule),
            Box::new(approvals::ApprovalModule),
            Box::new(bill::BillModule),
            Box::new(bank_changes::BankChangesModule),
            Box::new(payment::PaymentModule),
        ],
    )
}

/// The columns of a bill line (the server's `BillLine`).
const BILL_LINE_COLUMNS: &[Field] = &[
    Field::new("description", "Description", Kind::Text),
    Field::new("qty", "Qty", Kind::Decimal).required(),
    Field::new("unit_cost", "Unit cost", Kind::Money).required(),
    Field::new("tax_code", "Tax code", Kind::Text).required(),
];
