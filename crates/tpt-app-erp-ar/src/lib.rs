//! The receivables module (ar, wave 2): customers, invoices, payments and credit notes.
//!
//! Built on [`tpt_app_erp_resource`]. The server computes tax, totals and the ledger posting; this
//! crate describes the screens. The ageing report is a read-only summary, built in [`ageing`], and
//! a customer's statement is built in [`statement`].

pub mod ageing;
pub mod statement;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Billers write invoices and customers; admins do everything (ar.md section 3).
const BILLER: &[&str] = &["biller", "admin"];
/// Collectors record payments.
const COLLECTOR: &[&str] = &["collector", "admin"];

const CUSTOMERS: Resource = Resource {
    routes: routes!("/ar/customers"),
    served: Served::ALL,
    api: "/ar/customers",
    title: "Customers",
    nav: Some("Customers"),
    list_key: "items",
    read: &[],
    write: BILLER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("terms", "Terms (days)", Kind::Number),
        Field::new("credit_limit", "Credit limit", Kind::Money),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("terms_days", "Terms days", Kind::Number).required(),
        Field::new("credit_limit", "Credit limit", Kind::Money).required(),
        Field::new("tax_id", "Tax id", Kind::Text),
        Field::new("active", "Active", Kind::Check).required(),
    ],
    create: true,
    actions: &[],
};

const INVOICES: Resource = Resource {
    routes: routes!("/ar/invoices"),
    served: Served::ALL,
    api: "/ar/invoices",
    title: "Invoices",
    nav: Some("Invoices"),
    list_key: "invoices",
    read: &[],
    write: BILLER,
    columns: &[
        Field::new("number", "Number", Kind::Text),
        Field::new("customer", "Customer", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("total", "Total", Kind::Money),
        Field::new("balance", "Balance", Kind::Money),
    ],
    fields: &[
        Field::new(
            "customer",
            "Customer id",
            Kind::Ref {
                path: "/ar/customers",
                list_key: "items",
            },
        )
        .required(),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
        Field::new("due", "Due (YYYY-MM-DD)", Kind::Text),
        Field::new("lines", "Lines", Kind::Lines(INVOICE_LINE_COLUMNS)).required(),
    ],
    create: true,
    actions: &[
        Action {
            from: &["draft"],
            ..Action::new("Issue", "issue", BILLER)
        },
        Action {
            from: &["issued"],
            ..Action::new("Void", "void", &["admin"])
        },
        Action {
            from: &["issued", "partially_paid"],
            ..Action::with_fields(
                "Record payment",
                "payments",
                COLLECTOR,
                &[
                    Field::new("amount", "Amount", Kind::Money).required(),
                    Field::new("method", "Method", Kind::Text).required(),
                    Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
                    Field::new("reference", "Reference", Kind::Text),
                ],
            )
        },
    ],
};

const CREDIT_NOTES: Resource = Resource {
    routes: routes!("/ar/credit-notes"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/ar/credit-notes",
    title: "Credit notes",
    nav: None,
    list_key: "",
    read: &[],
    write: BILLER,
    columns: &[],
    fields: &[
        Field::new(
            "invoice",
            "Against invoice id",
            Kind::Ref {
                path: "/ar/invoices",
                list_key: "items",
            },
        )
        .required(),
        Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
        Field::new("lines", "Lines", Kind::Lines(INVOICE_LINE_COLUMNS)).required(),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[CUSTOMERS, INVOICES, CREDIT_NOTES];

/// The receivables module. Its id is `ar`.
pub fn module() -> Composite {
    Composite::new(
        "ar",
        vec![
            Box::new(ResourceModule::new("ar", RESOURCES)) as Box<dyn Module>,
            Box::new(ageing::AgeingModule),
            Box::new(statement::StatementModule),
        ],
    )
}

/// The columns of an invoice or credit note line (the server's `InvoiceLine`). Tax is worked out by
/// the server from the tax code.
const INVOICE_LINE_COLUMNS: &[Field] = &[
    Field::new("description", "Description", Kind::Text),
    Field::new("qty", "Qty", Kind::Decimal).required(),
    Field::new("unit_price", "Unit price", Kind::Money).required(),
    Field::new("tax_code", "Tax code", Kind::Text).required(),
];
