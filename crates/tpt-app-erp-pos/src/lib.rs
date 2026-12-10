//! The point-of-sale module (pos, wave 1): returns, exchanges and drawer reconciliation.
//!
//! Built on [`tpt_app_erp_resource`]. These are form-only resources: the server has no list of
//! sales to browse, so each resource is a create form. The register (ring a sale, tender it) is in
//! [`register`]: a bespoke screen the generic module does not cover.
//!
//! Money on the register is whole units until A32's decimal change; these forms follow the
//! design doc (docs/domains/pos.md section 4) and are confirmed by the contract test.

pub mod register;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{routes, Composite, Field, Kind, Resource, ResourceModule, Served};

/// Shift leads and admins make returns, exchanges and drawer reconciliations (pos.md section 2).
const LEAD: &[&str] = &["shift_lead", "admin"];

/// The return form: the sale being returned and what came back.
const RETURNS: Resource = Resource {
    routes: routes!("/pos/returns"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/pos/returns",
    title: "Returns",
    nav: None,
    list_key: "",
    read: &[],
    write: LEAD,
    columns: &[],
    fields: &[
        Field::new("txn_id", "Sale transaction id", Kind::Text).required(),
        Field::new("returns", "Returns", Kind::Json).required(),
    ],
    create: true,
    actions: &[],
};

/// The exchange form: the returned lines and the new sale that replaces them.
const EXCHANGES: Resource = Resource {
    routes: routes!("/pos/exchanges"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/pos/exchanges",
    title: "Exchanges",
    nav: None,
    list_key: "",
    read: &[],
    write: LEAD,
    columns: &[],
    fields: &[
        Field::new("original_txn_id", "Original txn id", Kind::Text).required(),
        Field::new("returns", "Returns", Kind::Json).required(),
        Field::new("lines", "Lines", Kind::Json).required(),
        Field::new("tenders", "Tenders", Kind::Json).required(),
        Field::new("customer", "Customer", Kind::Text),
    ],
    create: true,
    actions: &[],
};

/// The drawer reconciliation: the counted cash against what the till expects.
const DRAWER: Resource = Resource {
    routes: routes!("/pos/drawer"),
    served: Served {
        list: false,
        detail: false,
        save: false,
    },
    api: "/pos/drawer/reconcile",
    title: "Drawer",
    nav: None,
    list_key: "",
    read: &[],
    write: LEAD,
    columns: &[],
    fields: &[
        Field::new("expected_cash", "Expected cash", Kind::Money).required(),
        Field::new("counted_cash", "Counted cash", Kind::Money).required(),
    ],
    create: true,
    actions: &[],
};

/// The module's resources.
pub const RESOURCES: &[Resource] = &[RETURNS, EXCHANGES, DRAWER];

/// The point-of-sale module. Its id is `pos`.
pub fn module() -> Composite {
    Composite::new(
        "pos",
        vec![
            Box::new(ResourceModule::new("pos", RESOURCES)) as Box<dyn Module>,
            Box::new(register::RegisterModule),
        ],
    )
}
