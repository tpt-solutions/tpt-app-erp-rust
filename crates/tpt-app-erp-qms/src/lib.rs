//! The quality module (qms, wave 3): checklists, inspections, non-conformances, corrective and
//! preventive actions, and controlled documents.
//!
//! Built on [`tpt_app_erp_resource`]. The server owns the non-conformance states and the document
//! revisions. The lot trace is built in [`trace`] for this vertical's records only (no cross-domain
//! read). The inspection runner is in [`runner`]: an inspector answers each item and completes the inspection.

pub mod runner;
pub mod trace;

use tpt_app_erp_core::app::Module;
use tpt_app_erp_resource::{
    routes, Action, Composite, Field, Kind, Resource, ResourceModule, Served,
};

/// Quality managers own checklists, actions and controlled documents.
const QUALITY_MANAGER: &[&str] = &["quality_manager", "admin"];
/// Inspectors run inspections and raise non-conformances.
const INSPECTOR: &[&str] = &["inspector", "admin"];

const CHECKLISTS: Resource = Resource {
    routes: routes!("/qms/checklists"),
    served: Served::ALL,
    api: "/qms/checklists",
    title: "Checklists",
    nav: Some("Checklists"),
    list_key: "checklists",
    read: &[],
    write: QUALITY_MANAGER,
    columns: &[Field::new("name", "Name", Kind::Text)],
    fields: &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("items", "Items (JSON)", Kind::Json).required(),
    ],
    create: true,
    actions: &[],
};

const INSPECTIONS: Resource = Resource {
    routes: routes!("/qms/inspections"),
    served: Served::ALL,
    api: "/qms/inspections",
    title: "Inspections",
    nav: Some("Inspections"),
    list_key: "inspections",
    read: &[],
    write: INSPECTOR,
    columns: &[
        Field::new("subject", "Subject", Kind::Text),
        Field::new("checklist", "Checklist", Kind::Text),
        Field::new("result", "Result", Kind::Text),
    ],
    fields: &[
        Field::new(
            "checklist",
            "Checklist id",
            Kind::Ref {
                path: "/qms/checklists",
                list_key: "checklists",
            },
        )
        .required(),
        Field::new("subject", "Subject (lot, unit or asset)", Kind::Text).required(),
    ],
    create: true,
    actions: &[Action::new("Complete", "complete", INSPECTOR)],
};

const NON_CONFORMANCES: Resource = Resource {
    routes: routes!("/qms/nonconformances"),
    served: Served {
        list: true,
        detail: true,
        save: false,
    },
    api: "/qms/nonconformances",
    title: "Non-conformances",
    nav: Some("Non-conformances"),
    list_key: "nonconformances",
    read: &[],
    write: INSPECTOR,
    columns: &[
        Field::new("source", "Source", Kind::Text),
        Field::new("severity", "Severity", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new(
            "source",
            "Source",
            Kind::Choice(&["mes", "brew", "aqua", "manual"]),
        ),
        Field::new("subject", "Subject", Kind::Text).required(),
        Field::new(
            "severity",
            "Severity",
            Kind::Choice(&["minor", "major", "critical"]),
        ),
        Field::new("description", "Description", Kind::Text).required(),
    ],
    create: true,
    actions: &[Action::with_fields(
        "Move to state",
        "transition",
        QUALITY_MANAGER,
        &[Field::new(
            "to",
            "New state",
            Kind::Choice(&["UnderReview", "ActionRequired", "Verified", "Closed"]),
        )
        .required()],
    )],
};

const ACTIONS: Resource = Resource {
    routes: routes!("/qms/actions"),
    served: Served::ALL,
    api: "/qms/actions",
    title: "Corrective and preventive actions",
    nav: Some("Actions"),
    list_key: "actions",
    read: &[],
    write: QUALITY_MANAGER,
    columns: &[
        Field::new("description", "Description", Kind::Text),
        Field::new("kind", "Kind", Kind::Text),
        Field::new("due", "Due", Kind::Text),
    ],
    fields: &[
        Field::new("nc", "Nonconformance id", Kind::Text).required(),
        Field::new("kind", "Kind", Kind::Choice(&["corrective", "preventive"])).required(),
        Field::new("description", "Description", Kind::Text).required(),
        Field::new("owner", "Owner", Kind::Text),
    ],
    create: true,
    actions: &[],
};

const DOCUMENTS: Resource = Resource {
    routes: routes!("/qms/documents"),
    served: Served::ALL,
    api: "/qms/documents",
    title: "Controlled documents",
    nav: Some("Documents"),
    list_key: "documents",
    read: &[],
    write: QUALITY_MANAGER,
    columns: &[
        Field::new("title", "Title", Kind::Text),
        Field::new("revision", "Revision", Kind::Text),
        Field::new("status", "Status", Kind::Text),
    ],
    fields: &[
        Field::new("code", "Code", Kind::Text).required(),
        Field::new("title", "Title", Kind::Text).required(),
        Field::new("body", "Body", Kind::Text).required(),
    ],
    create: true,
    actions: &[Action::new("Approve revision", "approve", QUALITY_MANAGER)],
};

/// The module's resources, in nav order.
pub const RESOURCES: &[Resource] = &[
    CHECKLISTS,
    INSPECTIONS,
    NON_CONFORMANCES,
    ACTIONS,
    DOCUMENTS,
];

/// The quality module. Its id is `qms`.
pub fn module() -> Composite {
    Composite::new(
        "qms",
        vec![
            Box::new(ResourceModule::new("qms", RESOURCES)) as Box<dyn Module>,
            Box::new(trace::TraceModule),
            Box::new(runner::RunnerModule),
        ],
    )
}
