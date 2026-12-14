//! The fixed assets module (fa, wave 4): categories, assets, depreciation runs and disposals.
//!
//! Built on [`tpt_app_erp_resource`]. The server computes every depreciation period and posts the
//! journal. The asset register is a read-only summary, built in [`register`]; the monthly run form is in
//! [`depreciation`]. The asset schedule is in [`schedule`].

pub mod depreciation;
pub mod register;
pub mod schedule;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Accountants own the register and run depreciation.
const ACCOUNTANT: &[&str] = &["accountant", "admin"];

const CATEGORIES: Resource = Resource {
    routes: routes!("/fa/categories"),
    served: Served::ALL,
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
        Field::new("name", "Name", Kind::Text),
        Field::new("method", "Method", Kind::Text),
        Field::new("life_years", "Life years", Kind::Number),
        Field::new("residual_pct", "Residual pct", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const ASSETS: Resource = Resource {
    routes: routes!("/fa/assets"),
    served: Served::ALL,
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
        Field::new("tag", "Tag", Kind::Text),
        Field::new("description", "Description", Kind::Text),
        Field::new("category", "Category id", Kind::Text),
        Field::new("cost", "Cost", Kind::Money),
        Field::new("acquired", "Acquired (YYYY-MM-DD)", Kind::Text),
        Field::new("location", "Location", Kind::Text),
        Field::new("ap_bill", "Ap bill", Kind::Text),
        Field::new("cmms_asset", "Cmms asset", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Place in service",
            "place-in-service",
            ACCOUNTANT,
            &[Field::new("date", "Date", Kind::Text)],
        ),
        Action::with_fields(
            "Dispose",
            "dispose",
            ACCOUNTANT,
            &[
                Field::new("proceeds", "Proceeds", Kind::Money).required(),
                Field::new("date", "Date (YYYY-MM-DD)", Kind::Text).required(),
            ],
        ),
    ],
};

const DEPRECIATION_RUNS: Resource = Resource {
    routes: routes!("/fa/runs"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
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
pub fn module() -> Composite {
    Composite::new(
        "fa",
        vec![
            Box::new(ResourceModule::new("fa", RESOURCES)) as Box<dyn Module>,
            Box::new(register::RegisterModule),
            Box::new(depreciation::DepreciationModule),
            Box::new(schedule::ScheduleModule),
        ],
    )
}
