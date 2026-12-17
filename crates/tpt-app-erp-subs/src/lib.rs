//! The subscriptions module (subs, wave 4): plans, subscriptions, usage and billing runs.
//!
//! Built on [`tpt_app_erp_resource`]. The server runs the billing runs and the metrics. The metrics
//! summary is built in [`metrics`]. The billing run results are on the billing screen (`billing.rs`).

pub mod billing;
pub mod card;
pub mod metrics;
pub mod status;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Billing admins manage plans and run billing.
const INVOICING_ADMIN: &[&str] = &["invoicing_admin", "admin"];
/// Support staff manage subscriptions and record usage.
const SUPPORT: &[&str] = &["support", "admin"];

const PLANS: Resource = Resource {
    routes: routes!("/subs/plans"),
    served: Served::ALL,
    api: "/subs/plans",
    title: "Plans",
    nav: Some("Plans"),
    list_key: "plans",
    read: &[],
    write: INVOICING_ADMIN,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("price", "Price", Kind::Money),
        Field::new("interval", "Interval", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("price", "Price", Kind::Money).required(),
        Field::new("interval", "Interval", Kind::Choice(&["month", "year"])).required(),
    ],
    create: true,
    actions: &[],
};

const SUBSCRIPTIONS: Resource = Resource {
    routes: routes!("/subs/subscriptions"),
    served: Served::ALL,
    api: "/subs/subscriptions",
    title: "Subscriptions",
    nav: Some("Subscriptions"),
    list_key: "subscriptions",
    read: &[],
    write: SUPPORT,
    columns: &[
        Field::new("customer", "Customer", Kind::Text),
        Field::new("plan", "Plan", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("customer", "Customer id", Kind::Text).required(),
        Field::new(
            "plan",
            "Plan id",
            Kind::Ref {
                path: "/subs/plans",
                list_key: "plans",
            },
        )
        .required(),
        Field::new("start", "Start (YYYY-MM-DD)", Kind::Text),
    ],
    create: true,
    actions: &[
        Action::new("Pause", "pause", SUPPORT),
        Action::new("Resume", "resume", SUPPORT),
        Action::new("Cancel", "cancel", SUPPORT),
        Action::with_fields(
            "Change plan",
            "change-plan",
            SUPPORT,
            &[Field::new(
                "plan",
                "New plan id",
                Kind::Ref {
                    path: "/subs/plans",
                    list_key: "plans",
                },
            )
            .required()],
        ),
        Action::with_fields(
            "Move to status",
            "transition",
            INVOICING_ADMIN,
            &[Field::new(
                "to",
                "Status",
                Kind::Choice(&["Trial", "Active", "Paused", "PastDue", "Cancelled"]),
            )
            .required()],
        ),
    ],
};

const USAGE: Resource = Resource {
    routes: routes!("/subs/usage"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/subs/usage",
    title: "Usage",
    nav: None,
    list_key: "",
    read: &[],
    write: SUPPORT,
    columns: &[],
    fields: &[
        Field::new(
            "subscription",
            "Subscription id",
            Kind::Ref {
                path: "/subs/subscriptions",
                list_key: "subscriptions",
            },
        )
        .required(),
        Field::new("quantity", "Quantity", Kind::Number).required(),
        Field::new("at", "Taken at", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const BILLING_RUNS: Resource = Resource {
    routes: routes!("/subs/billing"),
    served: Served {
        list: false,
        detail: true,
        save: false,
    },
    api: "/subs/invoicing-runs",
    title: "Billing runs",
    nav: None,
    list_key: "",
    read: &[],
    write: INVOICING_ADMIN,
    columns: &[],
    fields: &[Field::new("as_of", "As of", Kind::Text)],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[PLANS, SUBSCRIPTIONS, USAGE, BILLING_RUNS];

/// The subscriptions module. Its id is `subs`.
pub fn module() -> Composite {
    Composite::new(
        "subs",
        vec![
            Box::new(ResourceModule::new("subs", RESOURCES)) as Box<dyn Module>,
            Box::new(metrics::MetricsModule),
            Box::new(billing::BillingModule),
            Box::new(status::StatusModule),
        ],
    )
}
