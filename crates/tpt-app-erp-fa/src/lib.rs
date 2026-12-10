//! The fixed assets module (fa, wave 4): categories, assets, depreciation runs and disposals.
//!
//! Built on [`tpt_app_erp_resource`]. The server computes every depreciation period and posts the
//! journal. The asset schedule and the register totals are read-only views and are not built here.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

/// Accountants own the register and run depreciation.
const ACCOUNTANT: &[&str] = &["accountant", "admin"];

const CATEGORIES: Resource = Resource {
    routes: routes!("/fa/categories"),
    api: "/fa/categories",
    title: "Asset categories",
    nav: Some("Categories"),
    list_key: "categories",
    read: &[],
    write: ACCOUNTANT,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("method", "Method", Kind::Text),
        Field::new("life_months", "Life (months)", Kind::Number),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new(
            "method",
            "Method",
            Kind::Choice(&["straight_line", "declining"]),
        )
        .required(),
        Field::new("life_months", "Life (months)", Kind::Number).required(),
        Field::new("residual_rule", "Residual value rule", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const ASSETS: Resource = Resource {
    routes: routes!("/fa/assets"),
    api: "/fa/assets",
    title: "Fixed assets",
    nav: Some("Assets"),
    list_key: "assets",
    read: &[],
    write: ACCOUNTANT,
    columns: &[
        Field::new("tag", "Tag", Kind::Text),
        Field::new("name", "Name", Kind::Text),
        Field::new("cost", "Cost", Kind::Money),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("tag", "Tag", Kind::Text).required(),
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("category", "Category id", Kind::Text).required(),
        Field::new("cost", "Cost", Kind::Money).required(),
        Field::new("acquired", "Acquired (YYYY-MM-DD)", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Place in service",
            "place-in-service",
            ACCOUNTANT,
            &[Field::new("in_service", "In service (YYYY-MM-DD)", Kind::Text).required()],
        ),
        Action::with_fields(
            "Dispose",
            "dispose",
            ACCOUNTANT,
            &[
                Field::new("proceeds", "Proceeds", Kind::Money),
                Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
            ],
        ),
    ],
};

const DEPRECIATION_RUNS: Resource = Resource {
    routes: routes!("/fa/runs"),
    api: "/fa/depreciation-runs",
    title: "Depreciation runs",
    nav: None,
    list_key: "",
    read: &[],
    write: ACCOUNTANT,
    columns: &[],
    fields: &[Field::new("period", "Period (YYYY-MM)", Kind::Text).required()],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[CATEGORIES, ASSETS, DEPRECIATION_RUNS];

/// The fixed assets module. Its id is `fa`.
pub fn module() -> ResourceModule {
    ResourceModule::new("fa", RESOURCES)
}
