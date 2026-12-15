//! The rentals module (rent, wave 5): resources, customers, bookings and their check-out, check-in
//! and charges.
//!
//! Built on [`tpt_app_erp_resource`]. The server checks availability, computes the deposit and fees
//! and posts the charges. The availability check on its own is built in [`availability`], and the due-back
//! list in [`returns`]. The booking calendar grid is in [`calendar`], and the new-booking form with its live
//! availability check is in [`book`].

pub mod availability;
pub mod book;
pub mod calendar;
pub mod returns;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Rental managers write resources and their rates.
const RENTAL_MANAGER: &[&str] = &["rental_manager", "admin"];
/// Agents write customers and bookings. Mirrors the server's `AGENT_ROLES` in tpt-erp-rust
/// (`examples/rent/src/lib.rs`): a rental manager is an agent too.
const AGENT: &[&str] = &["agent", "rental_manager", "admin"];

const RESOURCES_RES: Resource = Resource {
    routes: routes!("/rent/resources"),
    served: Served::ALL,
    api: "/rent/resources",
    title: "Rentable resources",
    nav: Some("Resources"),
    list_key: "resources",
    read: &[],
    write: RENTAL_MANAGER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("rate", "Rate", Kind::Decimal),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("capacity", "Capacity", Kind::Number),
        Field::new("rates", "Rates", Kind::Json),
        Field::new("out_of_service", "Out of service", Kind::Check),
    ],
    create: true,
    actions: &[],
};

const CUSTOMERS: Resource = Resource {
    routes: routes!("/rent/customers"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/rent/customers",
    title: "Customers",
    nav: Some("Customers"),
    list_key: "customers",
    read: &[],
    write: AGENT,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("email", "Email", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("contact", "Contact", Kind::Text),
        Field::new("id_check_ref", "Id check ref", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const BOOKINGS: Resource = Resource {
    routes: routes!("/rent/bookings"),
    served: Served::ALL,
    api: "/rent/bookings",
    title: "Bookings",
    nav: Some("Bookings"),
    list_key: "bookings",
    read: &[],
    write: AGENT,
    columns: &[
        Field::new("resource", "Resource", Kind::Text),
        Field::new("customer", "Customer", Kind::Text),
        Field::new("starts", "Starts", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "resource",
            "Resource id",
            Kind::Ref {
                path: "/rent/resources",
                list_key: "resources",
            },
        ),
        Field::new(
            "customer",
            "Customer id",
            Kind::Ref {
                path: "/rent/customers",
                list_key: "customers",
            },
        ),
        Field::new("start", "Start", Kind::Json),
        Field::new("end", "End", Kind::Json),
    ],
    create: true,
    actions: &[
        Action::new("Confirm", "confirm", AGENT),
        Action::new("Cancel", "cancel", AGENT),
        Action::new("Check out", "checkout", AGENT),
        Action::new("Check in", "checkin", AGENT),
        Action::with_fields(
            "Add charge",
            "charges",
            &["agent", "rental_manager", "admin"],
            &[
                Field::new("amount", "Amount", Kind::Money).required(),
                Field::new("description", "Description", Kind::Text).required(),
            ],
        ),
    ],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[RESOURCES_RES, CUSTOMERS, BOOKINGS];

/// The rentals module. Its id is `rent`.
pub fn module() -> Composite {
    Composite::new(
        "rent",
        vec![
            Box::new(ResourceModule::new("rent", RESOURCES)) as Box<dyn Module>,
            Box::new(availability::AvailabilityModule),
            Box::new(book::BookModule),
            Box::new(calendar::CalendarModule),
            Box::new(returns::ReturnsModule),
        ],
    )
}
