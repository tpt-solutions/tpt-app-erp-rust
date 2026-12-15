//! The {{module_name}} module: one collection described as data, built on `tpt_app_erp_resource`.
//!
//! The screens (list, detail, create, edit, actions) come from the shared resource kit. Declare the
//! collection in [`ITEMS`] and the module's fields, roles and actions go with it. Add bespoke screens in
//! their own modules, as the domain crates do.

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{routes, Composite, Field, Kind, Resource, ResourceModule, Served};

/// Who may read and write. Mirror the server's roles for this module.
const EDITORS: &[&str] = &["editor", "admin"];

/// The items collection: `GET /{{module_name}}/items` on the server, shown at `/{{module_name}}/items`.
pub const ITEMS: Resource = Resource {
    routes: routes!("/{{module_name}}/items"),
    served: Served::ALL,
    api: "/{{module_name}}/items",
    title: "Items",
    nav: Some("Items"),
    list_key: "items",
    read: &[],
    write: EDITORS,
    columns: &[Field::new("name", "Name", Kind::Text)],
    fields: &[Field::new("name", "Name", Kind::Text).required()],
    create: true,
    actions: &[],
};

/// The collections this module declares, in nav order.
pub const RESOURCES: &[Resource] = &[ITEMS];

/// The module. Its id is `{{module_name}}`.
pub fn module() -> Composite {
    Composite::new(
        "{{module_name}}",
        vec![Box::new(ResourceModule::new("{{module_name}}", RESOURCES)) as Box<dyn Module>],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_collection_sits_under_the_module_path() {
        assert!(ITEMS.api.starts_with("/{{module_name}}/"));
        assert!(RESOURCES.iter().any(|resource| resource.api == ITEMS.api));
    }
}
