//! The craft brewing module (brew, wave 6): recipes, vessels, batches, readings, transfers and
//! packaging.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the batch states, the volume checks, the lot
//! trace and the duty figures (a plugin). Excise is a regulated area: a legal and accounting review
//! is still open (TODO.md). The vessel board and the batch readings chart are not built here.

use tpt_app_erp_resource::{routes, Action, Field, Kind, Resource, ResourceModule};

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
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("style", "Style", Kind::Text),
        Field::new("original_gravity", "Original gravity", Kind::Decimal),
        Field::new("final_gravity", "Final gravity", Kind::Decimal),
    ],
    create: true,
    actions: &[],
};

const VESSELS: Resource = Resource {
    routes: routes!("/brew/vessels"),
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
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("capacity", "Capacity", Kind::Decimal).required(),
        Field::new(
            "status",
            "Status",
            Kind::Choice(&["empty", "filling", "fermenting", "conditioning", "cleaning"]),
        ),
    ],
    create: true,
    actions: &[],
};

const BATCHES: Resource = Resource {
    routes: routes!("/brew/batches"),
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
        Field::new("recipe", "Recipe id", Kind::Text).required(),
        Field::new("volume", "Volume", Kind::Decimal).required(),
        Field::new("vessel", "Vessel id", Kind::Text),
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
    api: "/brew/transfers",
    title: "Transfers",
    nav: None,
    list_key: "",
    read: &[],
    write: CELLAR,
    columns: &[],
    fields: &[
        Field::new("from_vessel", "From vessel id", Kind::Text).required(),
        Field::new("to_vessel", "To vessel id", Kind::Text).required(),
        Field::new("volume", "Volume", Kind::Decimal).required(),
    ],
    create: true,
    actions: &[],
};

const PACKAGING: Resource = Resource {
    routes: routes!("/brew/packaging"),
    api: "/brew/packaging-runs",
    title: "Packaging runs",
    nav: None,
    list_key: "",
    read: &[],
    write: CELLAR,
    columns: &[],
    fields: &[
        Field::new("batch", "Batch id", Kind::Text).required(),
        Field::new("format", "Format", Kind::Text),
        Field::new("units", "Units", Kind::Number).required(),
    ],
    create: true,
    actions: &[],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[RECIPES, VESSELS, BATCHES, TRANSFERS, PACKAGING];

/// The craft brewing module. Its id is `brew`.
pub fn module() -> ResourceModule {
    ResourceModule::new("brew", RESOURCES)
}
