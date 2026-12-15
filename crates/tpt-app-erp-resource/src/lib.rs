//! Declarative resource modules: a domain module described as data.
//!
//! A [`Resource`] names a server collection (its path, its list shape, its columns, its create and
//! edit fields, and its actions). [`ResourceModule`] turns those descriptions into a list screen, a
//! create screen, and a detail screen with an edit form and action buttons. Each domain crate
//! declares its resources as constants and wraps them in a module. This is the shared-kit
//! extraction that docs/domains/shared-kit.md and TODO.md ask for after one real module (inv) was
//! built by hand.
//!
//! The server owns every value. The generic screens show what the server returned, send what the
//! form holds in the shape each [`Kind`] declares, and show the server's answer. A screen that
//! needs more than this (a register, a map, a line editor with totals) is written by hand.

use std::any::Any;
use std::rc::Rc;

use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};

pub mod state;
mod views;

pub use state::ResourceState;

/// The screen paths of one resource.
#[derive(Debug, Clone, Copy)]
pub struct Routes {
    /// The list screen, for example `/ar/invoices`.
    pub list: &'static str,
    /// The create screen, for example `/ar/invoices/new`.
    pub new: &'static str,
    /// The detail screen, for example `/ar/invoices/:id`.
    pub detail: &'static str,
}

/// Build the three screen paths of a resource from its base path. The base must be a literal.
#[macro_export]
macro_rules! routes {
    ($base:literal) => {
        $crate::Routes {
            list: $base,
            new: concat!($base, "/new"),
            detail: concat!($base, "/:id"),
        }
    };
}

/// How one field is typed, shown and sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Plain text.
    Text,
    /// A whole number, sent as a JSON number.
    Number,
    /// An exact decimal, sent as a JSON string (for example a quantity or a rate).
    Decimal,
    /// A money amount in USD, sent as the server's `{"amount": "<decimal>", "currency": "USD"}`.
    /// The server's money type rejects a bare string or number here.
    Money,
    /// A floating-point number (a coordinate, for example), sent as a JSON number.
    Float,
    /// One of the listed values. The server repeats the check.
    Choice(&'static [&'static str]),
    /// Raw JSON, for a value with its own shape. Checked as JSON.
    Json,
    /// A list of lines (K9): each line has the given columns, and each column is typed like a field.
    /// The form shows one row of inputs per line, with add and remove. Sent as a JSON array.
    Lines(&'static [Field]),
    /// A yes or no value, sent as a JSON boolean.
    Check,
    /// The id of a record in another list (K5). The form searches `path` by name, shows the matches
    /// as `code name`, and stores only the chosen id. `list_key` is the envelope the matches come in
    /// (empty for a bare array). Sent as a JSON string, as a text field is.
    Ref {
        path: &'static str,
        list_key: &'static str,
    },
}

/// One field: its key in the server's JSON, its label, and its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub required: bool,
}

impl Field {
    /// A field that may be left blank.
    pub const fn new(key: &'static str, label: &'static str, kind: Kind) -> Self {
        Self {
            key,
            label,
            kind,
            required: false,
        }
    }

    /// The same field, required before it is sent.
    pub const fn required(self) -> Self {
        Self {
            required: true,
            ..self
        }
    }
}

/// A server action on one record: `POST {api}/{id}/{path}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub label: &'static str,
    /// The path segment after the record id, for example `issue`.
    pub path: &'static str,
    /// The roles that see the button. Empty means any signed-in user. The server decides.
    pub roles: &'static [&'static str],
    /// The fields the action asks for before it is sent (for example a target state). Empty sends
    /// no body.
    pub fields: &'static [Field],
    /// The wire states the action applies from (K6), as the server spells them. Empty means any
    /// state. Set with struct update syntax: `Action { from: &["draft"], ..Action::new(..) }`.
    pub from: &'static [&'static str],
    /// A fixed JSON body sent with no form, for example `{"to":"Confirmed"}` on a booking's transition. None
    /// sends the form's fields, or no body when there are none.
    pub body: Option<&'static str>,
}

impl Action {
    /// Whether the action is offered for a record in this state (K6). A record with no status, or
    /// an action with no states listed, offers it as before. The server still decides.
    pub fn applies_to(&self, status: Option<&str>) -> bool {
        match status {
            Some(state) if !self.from.is_empty() => self.from.contains(&state),
            _ => true,
        }
    }
}

impl Action {
    /// An action with no body.
    pub const fn new(
        label: &'static str,
        path: &'static str,
        roles: &'static [&'static str],
    ) -> Self {
        Self {
            label,
            path,
            roles,
            fields: &[],
            from: &[],
            body: None,
        }
    }

    /// An action that sends this fixed JSON body and asks for no fields.
    pub const fn with_body(
        label: &'static str,
        path: &'static str,
        roles: &'static [&'static str],
        body: &'static str,
    ) -> Self {
        Self {
            label,
            path,
            roles,
            fields: &[],
            from: &[],
            body: Some(body),
        }
    }

    /// An action that asks for these fields and sends them as its body.
    pub const fn with_fields(
        label: &'static str,
        path: &'static str,
        roles: &'static [&'static str],
        fields: &'static [Field],
    ) -> Self {
        Self {
            label,
            path,
            roles,
            fields,
            from: &[],
            body: None,
        }
    }
}

/// The access rule for a list or detail: the listed roles, or any signed-in user when none are
/// listed.
pub fn read_access(roles: &'static [&'static str]) -> Access {
    if roles.is_empty() {
        Access::SignedIn
    } else {
        Access::Roles(roles)
    }
}

/// Which of a resource's read and update routes the server has. A route the server does not have
/// is not offered on screen, so the generic screens never call it.
#[derive(Debug, Clone, Copy)]
pub struct Served {
    /// `GET {api}`: the list screen and its nav link.
    pub list: bool,
    /// `GET {api}/{id}`: the detail screen and the list's open links.
    pub detail: bool,
    /// `PUT {api}/{id}`: the edit form.
    pub save: bool,
}

impl Served {
    /// The list, the detail and the save all exist.
    pub const ALL: Served = Served {
        list: true,
        detail: true,
        save: true,
    };
}

/// One server collection, described as data.
#[derive(Debug, Clone, Copy)]
pub struct Resource {
    pub routes: Routes,
    /// The server routes this resource has.
    pub served: Served,
    /// The server path of the collection, for example `/ar/invoices`.
    pub api: &'static str,
    /// The heading on each screen.
    pub title: &'static str,
    /// The header link label, if the resource has one. Its target is `routes.list`.
    pub nav: Option<&'static str>,
    /// The key of the rows in a list response (for example `items`). Empty when the response is a
    /// bare JSON array.
    pub list_key: &'static str,
    /// Who may read the list and the detail.
    pub read: &'static [&'static str],
    /// Who may create and edit.
    pub write: &'static [&'static str],
    /// The list columns and the detail's rows.
    pub columns: &'static [Field],
    /// The create and edit fields. Empty means the resource is read-only.
    pub fields: &'static [Field],
    /// Whether the create screen is offered (needs `fields` and `write`).
    pub create: bool,
    /// Actions on one record.
    pub actions: &'static [Action],
}

/// A screen reached from one record of a resource, such as a customer's statement from the
/// customer record. The record screen offers it only when its route is mounted (K10) and the
/// viewer holds one of `roles`, which must be the roles the screen itself checks.
#[derive(Debug, Clone, Copy)]
pub struct RelatedScreen {
    /// The collection the record belongs to, for example `/ar/customers`.
    pub api: &'static str,
    /// The route with `:id` for the record, for example `/ar/customers/:id/statement`.
    pub route: &'static str,
    /// The button or link label.
    pub label: &'static str,
    /// Who may open the screen.
    pub roles: &'static [&'static str],
}

/// The screens reached from a record. Each entry is offered on that record's screen.
pub const RELATED_RECORD_SCREENS: &[RelatedScreen] = &[
    RelatedScreen {
        api: "/ar/customers",
        route: "/ar/customers/:id/statement",
        label: "Statement",
        roles: &["viewer", "biller", "collector", "admin"],
    },
    RelatedScreen {
        api: "/con/jobs",
        route: "/con/jobs/:id/costing",
        label: "Costing",
        roles: &["viewer", "foreman", "project_manager", "accounts", "admin"],
    },
];

impl Resource {
    /// Whether the resource has a collection to list and records to open. A resource with no
    /// columns is form-only: it has a create screen and nothing to browse.
    pub fn is_browsable(&self) -> bool {
        !self.columns.is_empty()
    }

    /// Whether the list screen is offered: it needs columns and the server's list route.
    pub fn has_list(&self) -> bool {
        self.is_browsable() && self.served.list
    }

    /// Whether the detail screen is offered: it needs columns and the server's detail route.
    pub fn has_detail(&self) -> bool {
        self.is_browsable() && self.served.detail
    }

    /// Whether the create screen is offered to this resource's writers.
    pub fn can_create(&self) -> bool {
        self.create && !self.fields.is_empty() && !self.write.is_empty()
    }

    /// Whether the edit form is offered to this resource's writers: it needs fields and the
    /// server's update route.
    pub fn can_edit(&self) -> bool {
        !self.fields.is_empty() && self.served.save
    }
}

/// A module made of resources. Its id is the id it was given (for example `ar`).
pub struct ResourceModule {
    id: &'static str,
    resources: &'static [Resource],
}

impl ResourceModule {
    /// A module with these resources. The id must be unique in the build.
    pub const fn new(id: &'static str, resources: &'static [Resource]) -> Self {
        Self { id, resources }
    }

    /// The resource whose collection path `api` is, if this module has one.
    fn resource(&self, api: &str) -> Option<&'static Resource> {
        self.resources.iter().find(|r| r.api == api)
    }
}

/// A change a resource screen asks for. Sent as [`Msg::Module`] and applied in [`Module::update`].
#[derive(Debug, Clone)]
pub enum ResourceMsg {
    /// Load the first page of a collection, with the filters that are set.
    Load { api: &'static str },
    /// A filter's value changed. The list reloads from page 1 when the user applies the filters.
    Filter {
        api: &'static str,
        name: String,
        value: String,
    },
    /// Load one page of a collection.
    Page { api: &'static str, page: u32 },
    /// The search text of a reference picker (K5) changed.
    PickerQuery {
        api: &'static str,
        form: String,
        key: &'static str,
        value: String,
    },
    /// Search the referenced list (K5). `path` comes from the field's `Kind::Ref`.
    PickerSearch {
        api: &'static str,
        form: String,
        key: &'static str,
        path: &'static str,
    },
    /// Choose one of the last search's matches (K5): the form stores its id. `list_key` is the
    /// envelope of the matches, from the field's `Kind::Ref`.
    PickerSelect {
        api: &'static str,
        form: String,
        key: &'static str,
        list_key: &'static str,
        index: usize,
    },
    /// Load one record and seed its edit form from it.
    Open { api: &'static str, id: String },
    /// Re-read a record after a version conflict (K7), keeping the user's edits in the form.
    Reload { api: &'static str, id: String },
    /// Re-read a record after a version conflict and replace the edits with the server's values (K7).
    UseServer { api: &'static str, id: String },
    /// Export the list as CSV (K8), with the filters that are set.
    Export { api: &'static str },
    /// Import the CSV text pasted for this collection (K8).
    ImportCsv { api: &'static str },
    /// A form field changed. `form` is the create key (the collection path) or the edit key.
    Draft {
        api: &'static str,
        form: String,
        key: &'static str,
        value: String,
    },
    /// Create a record from the create form.
    Create { api: &'static str },
    /// Save the edit form of one record.
    Save { api: &'static str, id: String },
    /// Change one cell of one line of a `Lines` field. `row` is the zero-based line.
    LineEdit {
        api: &'static str,
        form: String,
        key: &'static str,
        row: usize,
        column: &'static str,
        value: String,
    },
    /// Add an empty line to a `Lines` field.
    LineAdd {
        api: &'static str,
        form: String,
        key: &'static str,
    },
    /// Remove one line of a `Lines` field.
    LineRemove {
        api: &'static str,
        form: String,
        key: &'static str,
        row: usize,
    },
    /// Run one action on one record. The action is the whole one, not its path: several actions can share a path
    /// with different bodies (a booking's confirm and cancel both use `transition`).
    Act {
        api: &'static str,
        id: String,
        action: Action,
    },
}

/// Wrap a resource message for the shell.
pub(crate) fn msg(message: ResourceMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

impl Module for ResourceModule {
    fn id(&self) -> &'static str {
        self.id
    }

    fn nav(&self) -> Vec<NavLink> {
        // A resource with a list links to it. One with no list but a create route (an action the
        // server offers only as a POST, such as a fulfilment) links to its form instead, for the
        // roles that may create.
        self.resources
            .iter()
            .filter_map(|r| {
                let label = r.nav?;
                if r.has_list() {
                    Some(NavLink::new(label, r.routes.list, read_access(r.read)))
                } else if r.can_create() {
                    Some(NavLink::new(label, r.routes.new, Access::Roles(r.write)))
                } else {
                    None
                }
            })
            .collect()
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let mut screens = Vec::new();
        for resource in self.resources {
            if resource.has_list() {
                let list_state = state.clone();
                screens.push(Screen::new(
                    resource.routes.list,
                    read_access(resource.read),
                    move |_: &Params| views::list(&list_state, resource),
                ));
            }
            if resource.can_create() {
                let new_state = state.clone();
                screens.push(Screen::new(
                    resource.routes.new,
                    Access::Roles(resource.write),
                    move |_: &Params| views::create(&new_state, resource),
                ));
            }
            if resource.has_detail() {
                let detail_state = state.clone();
                screens.push(Screen::new(
                    resource.routes.detail,
                    read_access(resource.read),
                    move |params: &Params| {
                        let id = params.get("id").cloned().unwrap_or_default();
                        views::detail(&detail_state, resource, &id)
                    },
                ));
            }
        }
        screens
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ResourceMsg>() else {
            return Update::Ignored;
        };
        let api = match message {
            ResourceMsg::Load { api }
            | ResourceMsg::Filter { api, .. }
            | ResourceMsg::PickerQuery { api, .. }
            | ResourceMsg::PickerSearch { api, .. }
            | ResourceMsg::PickerSelect { api, .. }
            | ResourceMsg::Page { api, .. }
            | ResourceMsg::Open { api, .. }
            | ResourceMsg::Reload { api, .. }
            | ResourceMsg::UseServer { api, .. }
            | ResourceMsg::Export { api }
            | ResourceMsg::ImportCsv { api }
            | ResourceMsg::Draft { api, .. }
            | ResourceMsg::LineEdit { api, .. }
            | ResourceMsg::LineAdd { api, .. }
            | ResourceMsg::LineRemove { api, .. }
            | ResourceMsg::Create { api }
            | ResourceMsg::Save { api, .. }
            | ResourceMsg::Act { api, .. } => *api,
        };
        let Some(resource) = self.resource(api) else {
            return Update::Ignored;
        };
        let res = state::resource_state(state);
        match message.clone() {
            ResourceMsg::Load { .. } => state::load_list(state, &res, resource, 1),
            ResourceMsg::Filter { name, value, .. } => {
                res.set_draft(&state::filter_key(resource.api), &name, value)
            }
            ResourceMsg::PickerQuery {
                form, key, value, ..
            } => res.set_draft(&state::picker_key(&form, key), "query", value),
            ResourceMsg::PickerSearch {
                form, key, path, ..
            } => state::picker_search(state, &res, &form, key, path),
            ResourceMsg::PickerSelect {
                form,
                key,
                list_key,
                index,
                ..
            } => state::picker_select(&res, &form, key, list_key, index),
            ResourceMsg::Page { page, .. } => state::load_list(state, &res, resource, page),
            ResourceMsg::Open { id, .. } => state::load_record(state, &res, resource, &id),
            ResourceMsg::Reload { id, .. } => state::reload_record(state, &res, resource, &id),
            ResourceMsg::UseServer { id, .. } => {
                state::use_server_record(state, &res, resource, &id)
            }
            ResourceMsg::Export { .. } => state::export(state, &res, resource),
            ResourceMsg::ImportCsv { .. } => state::import_csv(state, &res, resource),
            ResourceMsg::Draft {
                form, key, value, ..
            } => res.set_draft(&form, key, value),
            ResourceMsg::LineEdit {
                form,
                key,
                row,
                column,
                value,
                ..
            } => state::line_edit(&res, &form, key, row, column, value),
            ResourceMsg::LineAdd { form, key, .. } => {
                if let Some(field) = resource.fields.iter().find(|f| f.key == key) {
                    state::line_add(&res, &form, field);
                }
            }
            ResourceMsg::LineRemove { form, key, row, .. } => {
                state::line_remove(&res, &form, key, row)
            }
            ResourceMsg::Create { .. } => state::create(state, &res, resource),
            ResourceMsg::Save { id, .. } => state::save(state, &res, resource, &id),
            ResourceMsg::Act { id, action, .. } => {
                // Only the resource's own actions run; the server still decides whether this one may.
                if resource.actions.contains(&action) {
                    state::act(state, &res, resource, &id, &action);
                }
            }
        }
        Update::Stay
    }
}

/// A domain module made of parts: its generic resource screens, and any bespoke screens (for
/// example a checkout or a register) that the generic description cannot express. Nav links and
/// screens are joined in order. A message goes to the first part that handles it.
pub struct Composite {
    id: &'static str,
    parts: Vec<Box<dyn Module>>,
}

impl Composite {
    /// A module with these parts. The id is the module's id in the build.
    pub fn new(id: &'static str, parts: Vec<Box<dyn Module>>) -> Self {
        Self { id, parts }
    }
}

impl Module for Composite {
    fn id(&self) -> &'static str {
        self.id
    }

    fn nav(&self) -> Vec<NavLink> {
        self.parts.iter().flat_map(|p| p.nav()).collect()
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        self.parts.iter().flat_map(|p| p.screens(state)).collect()
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        for part in &self.parts {
            let update = part.update(state, payload);
            if !matches!(update, Update::Ignored) {
                return update;
            }
        }
        Update::Ignored
    }
}

/// Send one request as the signed-in session, for bespoke screens the generic resource screens
/// cannot express. `done` gets the body text, or the failure, when the answer arrives. A failure is
/// also recorded in diagnostics.
pub fn call_server(
    state: &AppState,
    method: tpt_app_erp_core::api::Method,
    path: String,
    body: Option<String>,
    done: impl FnOnce(Result<String, tpt_app_erp_core::api::ApiError>) + 'static,
) {
    let api = tpt_app_erp_core::api::ApiClient::new(
        tpt_app_erp_core::config::API_BASE,
        state.transport.clone(),
    );
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = tpt_app_erp_core::app::now_unix();
    tpt_app_erp_core::api::spawn(async move {
        let result = api.call_session(&session, now, method, &path, body).await;
        if let Err(error) = &result {
            tpt_app_erp_core::api::diagnostics::record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

#[cfg(test)]
mod served_tests {
    use super::*;

    const THINGS: Resource = Resource {
        routes: crate::routes!("/x/things"),
        served: Served {
            list: false,
            detail: true,
            save: false,
        },
        api: "/x/things",
        title: "Things",
        nav: Some("Things"),
        list_key: "items",
        read: &[],
        write: &["admin"],
        columns: &[Field::new("name", "Name", Kind::Text)],
        fields: &[Field::new("name", "Name", Kind::Text)],
        create: true,
        actions: &[],
    };

    #[test]
    fn a_create_only_resource_links_to_its_form_for_its_writers() {
        let module = ResourceModule::new("x", std::slice::from_ref(&THINGS));
        let nav = module.nav();
        assert_eq!(nav.len(), 1, "one link, to the form");
        assert_eq!(nav[0].label, "Things");
        assert_eq!(nav[0].path, "/x/things/new");
        assert!(matches!(nav[0].access, Access::Roles(roles) if roles == ["admin"]));
    }

    #[test]
    fn a_route_the_server_lacks_is_not_offered() {
        assert!(
            !THINGS.has_list(),
            "no list route, so no list screen or nav link"
        );
        assert!(THINGS.has_detail(), "the detail route is served");
        assert!(!THINGS.can_edit(), "no update route, so no edit form");
        assert!(
            THINGS.can_create(),
            "create is unaffected by the list and save routes"
        );
    }
}

#[cfg(test)]
mod action_state_tests {
    use super::*;

    #[test]
    fn an_action_with_no_states_applies_everywhere_and_one_with_states_only_there() {
        let any = Action::new("Any", "any", &[]);
        let gated = Action {
            from: &["draft"],
            ..Action::new("Submit", "submit", &[])
        };
        assert!(any.applies_to(Some("paid")));
        assert!(gated.applies_to(Some("draft")));
        assert!(!gated.applies_to(Some("issued")));
        assert!(
            gated.applies_to(None),
            "a record with no status keeps every action"
        );
    }
}
