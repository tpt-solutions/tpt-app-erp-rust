//! The craft brewing module (brew, wave 6): recipes, vessels, batches, readings, transfers and
//! packaging.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the batch states, the volume checks, the lot
//! trace and the duty figures (a plugin). Excise is a regulated area: a legal and accounting review
//! is still open (TODO.md). The transfer form is in [`transfers`] and the packaging run form in
//! [`packaging`]. The vessel board is in [`board`] (read only). The batch readings chart is in [`batch_chart`].

pub mod batch_chart;
pub mod board;
pub mod packaging;
pub mod trace;
pub mod transfers;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Brewmasters write recipes and vessels.
const BREWMASTER: &[&str] = &["brewmaster", "admin"];
/// The cellar moves, measures and packages batches.
const CELLAR: &[&str] = &["cellar", "brewmaster", "admin"];

/// The batch states (brew.md section 4).
const BATCH_STATES: &[&str] = &[
    "Brewing",
    "Fermenting",
    "Conditioning",
    "Packaged",
    "Closed",
];

const RECIPES: Resource = Resource {
    routes: routes!("/brew/recipes"),
    served: Served::ALL,
    api: "/brew/recipes",
    title: "Recipes",
    nav: Some("Recipes"),
    list_key: "recipes",
    read: &[],
    write: BREWMASTER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("style", "Style", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("style", "Style", Kind::Text),
        Field::new("ingredients", "Ingredients", Kind::Json),
        Field::new("target_gravity", "Target gravity", Kind::Decimal),
        Field::new("target_strength_pct", "Target strength pct", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const VESSELS: Resource = Resource {
    routes: routes!("/brew/vessels"),
    served: Served {
        list: true,
        detail: true,
        save: false,
    },
    api: "/brew/vessels",
    title: "Vessels",
    nav: Some("Vessels"),
    list_key: "vessels",
    read: &[],
    write: BREWMASTER,
    columns: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("capacity", "Capacity", Kind::Decimal),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("name", "Name", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("capacity_litres", "Capacity litres", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const BATCHES: Resource = Resource {
    routes: routes!("/brew/batches"),
    served: Served::ALL,
    api: "/brew/batches",
    title: "Batches",
    nav: Some("Batches"),
    list_key: "batches",
    read: &[],
    write: CELLAR,
    columns: &[
        Field::new("recipe", "Recipe", Kind::Text),
        Field::new("status", "Status", Kind::Text),
        Field::new("volume", "Volume", Kind::Decimal),
    ],
    fields: &[
        Field::new(
            "recipe",
            "Recipe id",
            Kind::Ref {
                path: "/brew/recipes",
                list_key: "recipes",
            },
        ),
        Field::new("planned_litres", "Planned litres", Kind::Decimal),
        Field::new("cost", "Cost", Kind::Money),
    ],
    create: true,
    actions: &[
        Action::with_fields(
            "Move to state",
            "transition",
            CELLAR,
            &[Field::new("to", "New state", Kind::Choice(BATCH_STATES)).required()],
        ),
        Action::with_fields(
            "Record reading",
            "readings",
            CELLAR,
            &[
                Field::new("gravity", "Gravity", Kind::Decimal),
                Field::new("ph", "pH", Kind::Decimal),
                Field::new("temperature", "Temperature", Kind::Decimal),
            ],
        ),
    ],
};

const TRANSFERS: Resource = Resource {
    routes: routes!("/brew/transfers"),
    served: Served {
        list: true,
        detail: false,
        save: false,
    },
    api: "/brew/transfers",
    title: "Transfers",
    nav: None,
    list_key: "",
    read: &[],
    write: CELLAR,
    columns: &[],
    fields: &[
        Field::new("from", "From", Kind::Text),
        Field::new("to", "To", Kind::Text),
        Field::new("litres", "Litres", Kind::Decimal),
    ],
    // The form is the bespoke screen in `transfers`, at /brew/transfers/new.
    create: false,
    actions: &[],
};

const PACKAGING: Resource = Resource {
    routes: routes!("/brew/packaging"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/brew/packaging-runs",
    title: "Packaging runs",
    nav: None,
    list_key: "",
    read: &[],
    write: CELLAR,
    columns: &[],
    fields: &[
        Field::new(
            "batch",
            "Batch id",
            Kind::Ref {
                path: "/brew/batches",
                list_key: "batches",
            },
        ),
        Field::new(
            "vessel",
            "Vessel",
            Kind::Ref {
                path: "/brew/vessels",
                list_key: "vessels",
            },
        ),
        Field::new("format", "Format", Kind::Text),
        Field::new("count", "Count", Kind::Number),
        Field::new("litres", "Litres", Kind::Decimal),
    ],
    // The run is the bespoke screen in `packaging`, at /brew/packaging.
    create: false,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[RECIPES, VESSELS, BATCHES, TRANSFERS, PACKAGING];

/// The craft brewing module. Its id is `brew`.
pub fn module() -> Composite {
    Composite::new(
        "brew",
        vec![
            Box::new(ResourceModule::new("brew", RESOURCES)) as Box<dyn Module>,
            Box::new(board::BoardModule),
            Box::new(batch_chart::BatchChartModule),
            Box::new(trace::TraceModule),
            Box::new(transfers::TransferModule),
            Box::new(packaging::PackagingModule),
        ],
    )
}
