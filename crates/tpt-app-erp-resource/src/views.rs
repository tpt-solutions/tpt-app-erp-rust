//! The generic resource screens: a list, a create form, and a detail with its edit form and actions.
//! Each is a function of the state. Buttons are shown only to the roles the resource declares; the
//! server still decides.

use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{AppState, Msg};
use tpt_app_erp_core::kit::conflict::conflict_view;
use tpt_app_erp_core::kit::csv::{export_link, ImportReport};
use tpt_app_erp_core::kit::filters::{FilterField, FilterKind};
use tpt_app_erp_core::kit::links::{link_to, mounted_routes};
use tpt_app_erp_core::kit::status::badge_text;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::state::{
    action_key, cell, check_form, create_key, edit_key, filter_key, import_key, picker_items,
    picker_key, record_id, resource_state, rows, Post, ResourceState, Slot,
};
use crate::{msg, Field, Kind, RelatedScreen, Resource, ResourceMsg, RELATED_RECORD_SCREENS};

/// Whether the signed-in session holds one of these roles. Writers must be named; an empty list
/// never admits anyone to a write.
fn allowed(state: &AppState, roles: &[&str]) -> bool {
    !roles.is_empty()
        && state
            .session
            .current()
            .is_some_and(|session| session.has_any_role(roles))
}

/// Whether an action shows: its roles, or any signed-in user when it names none.
fn permitted(state: &AppState, roles: &[&str]) -> bool {
    if roles.is_empty() {
        state.session.current().is_some()
    } else {
        allowed(state, roles)
    }
}

/// The list of one resource, with paging and a link to each record.
pub fn list(state: &AppState, resource: &Resource) -> UITree<Msg> {
    let res = resource_state(state);
    let slot = res
        .lists
        .get()
        .get(resource.api)
        .cloned()
        .unwrap_or(Slot::Idle);
    let page = res.pages.get().get(resource.api).copied().unwrap_or(1);
    let can_create = resource.can_create() && allowed(state, resource.write);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, resource.title.to_string());
        let filters = res
            .filters
            .get()
            .get(resource.api)
            .cloned()
            .unwrap_or_default();
        filter_bar(c, resource, &res, &filters);
        // Applying the filters loads from page 1, so a changed filter starts at the first page.
        let load = if filters.is_empty() {
            "Load"
        } else {
            "Apply filters"
        };
        c.button(load)
            .on_click(msg(ResourceMsg::Load { api: resource.api }));
        if can_create {
            c.button("New")
                .on_click(Msg::Navigate(resource.routes.new.to_string()));
        }
        match &slot {
            Slot::Ready(body) => {
                let shown = rows(body, resource.list_key);
                if shown.is_empty() {
                    c.text("Nothing here yet.".to_string());
                } else {
                    list_table(c, resource, &shown);
                    if resource.has_detail() {
                        for record in &shown {
                            let id = record_id(record);
                            c.button(format!("Open {id}")).on_click(Msg::Navigate(
                                resource.routes.detail.replace(":id", &id),
                            ));
                        }
                    }
                }
                if page > 1 {
                    c.button("Previous page").on_click(msg(ResourceMsg::Page {
                        api: resource.api,
                        page: page - 1,
                    }));
                }
                if shown.len() as u32 == crate::state::PAGE_SIZE {
                    c.button("Next page").on_click(msg(ResourceMsg::Page {
                        api: resource.api,
                        page: page + 1,
                    }));
                }
            }
            other => status(c, other),
        }
        transfer(c, state, resource, &res);
    })
}

/// CSV export and import (K8), under the list. Export needs the list right; import needs the create
/// right. The server decides either way.
fn transfer(
    c: &mut ContainerBuilder<Msg>,
    state: &AppState,
    resource: &Resource,
    res: &ResourceState,
) {
    let api = resource.api;
    if resource.has_list() && permitted(state, resource.read) {
        c.button("Export CSV".to_string())
            .on_click(msg(ResourceMsg::Export { api }));
        match res.exports.get().get(api) {
            Some(Slot::Ready(Value::String(text))) => {
                let file_name = format!("{}.csv", api.trim_start_matches('/').replace('/', "-"));
                c.with(export_link(text, &file_name));
            }
            Some(Slot::Loading(_)) => {
                c.text("Preparing the export…".to_string());
            }
            Some(Slot::Failed(error)) => {
                c.with(ui::alert(&error.user_message()));
            }
            _ => {}
        }
    }
    if resource.can_create() && allowed(state, resource.write) {
        c.heading(3, "Import rows (CSV)".to_string());
        let key = import_key(api);
        let text = res.draft(&key, "csv");
        let blank = text.trim().is_empty();
        c.textarea(text)
            .aria("label", "CSV rows to import".to_string())
            .on_input(move |v| {
                msg(ResourceMsg::Draft {
                    api,
                    form: import_key(api),
                    key: "csv",
                    value: v,
                })
            });
        let post = res.posts.get().get(&key).cloned().unwrap_or(Post::Idle);
        let in_flight = matches!(post, Post::InFlight);
        let button = c
            .button("Import CSV".to_string())
            .on_click(msg(ResourceMsg::ImportCsv { api }));
        if in_flight || blank {
            button.attr("disabled", "disabled");
        }
        match post {
            Post::Done(value) => {
                let summary = ImportReport::parse(&value.to_string())
                    .map(|report| report.summary())
                    .unwrap_or_else(|_| "Imported.".to_string());
                c.with(ui::live_text(&summary));
            }
            Post::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            _ => {}
        }
    }
}

/// The filters a list accepts (K2), one input per filter. A choice is a select with an "Any" entry.
/// Each change is a filter message for this list; the values are sent when the user applies them.
fn filter_bar(
    c: &mut ContainerBuilder<Msg>,
    resource: &Resource,
    res: &ResourceState,
    filters: &[FilterField],
) {
    let api = resource.api;
    let values = res.form(&filter_key(api));
    for filter in filters {
        let value = values.get(&filter.name).cloned().unwrap_or_default();
        let mut label = filter.name.clone();
        if filter.required {
            label.push_str(" *");
        }
        let name = filter.name.clone();
        match &filter.kind {
            FilterKind::Choice(options) => {
                let mut choices = vec![(String::new(), "Any".to_string())];
                choices.extend(options.iter().map(|o| (o.clone(), o.clone())));
                c.select(choices, value)
                    .aria("label", label)
                    .on_input(move |v| {
                        msg(ResourceMsg::Filter {
                            api,
                            name: name.clone(),
                            value: v,
                        })
                    });
            }
            FilterKind::Text | FilterKind::Integer => {
                c.input(value).aria("label", label).on_input(move |v| {
                    msg(ResourceMsg::Filter {
                        api,
                        name: name.clone(),
                        value: v,
                    })
                });
            }
        }
    }
}

fn list_table(c: &mut ContainerBuilder<Msg>, resource: &Resource, records: &[serde_json::Value]) {
    let headers: Vec<String> = std::iter::once("Id".to_string())
        .chain(resource.columns.iter().map(|f| f.label.to_string()))
        .collect();
    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
        t.data_grid(
            headers,
            records.iter().map(|record| {
                let mut row = vec![record_id(record)];
                row.extend(resource.columns.iter().map(|f| cell(record, f.key)));
                row
            }),
        );
    }))
    .class("table-scroll");
}

/// The create form of one resource.
pub fn create(state: &AppState, resource: &Resource) -> UITree<Msg> {
    let res = resource_state(state);
    let key = create_key(resource.api);
    let post = res.posts.get().get(&key).cloned().unwrap_or(Post::Idle);
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, format!("New {}", resource.title.to_lowercase()));
        form_inputs(c, resource.fields, &res, &key, resource.api);
        let submit = c
            .button("Create")
            .on_click(msg(ResourceMsg::Create { api: resource.api }));
        if in_flight {
            submit.attr("disabled", "disabled");
        }
        post_status(c, &post);
    })
}

/// One record: its fields, its edit form, and its actions. The record loads when asked.
pub fn detail(state: &AppState, resource: &Resource, id: &str) -> UITree<Msg> {
    let res = resource_state(state);
    let record_key = edit_key(resource.api, id);
    let slot = res
        .records
        .get()
        .get(&record_key)
        .cloned()
        .unwrap_or(Slot::Idle);
    let can_write = allowed(state, resource.write);
    let id_text = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, format!("{} {}", resource.title, id_text));
        c.button("Load").on_click(msg(ResourceMsg::Open {
            api: resource.api,
            id: id_text.clone(),
        }));
        match &slot {
            Slot::Ready(record) => {
                for field in resource.columns {
                    c.text(format!("{}: {}", field.label, cell(record, field.key)));
                }
                reference_links(c, state, resource, record);
                related_record_links(c, state, resource.api, id);
                // The state, in words (K6), and the actions that apply from it.
                let status = Some(cell(record, "status")).filter(|s| !s.is_empty());
                if let Some(state) = &status {
                    c.text(badge_text(state));
                }
                if resource.can_edit() && can_write {
                    c.heading(3, "Edit".to_string());
                    let key = record_key.clone();
                    form_inputs(c, resource.fields, &res, &key, resource.api);
                    let save = c.button("Save").on_click(msg(ResourceMsg::Save {
                        api: resource.api,
                        id: id_text.clone(),
                    }));
                    if matches!(res.posts.get().get(&record_key), Some(Post::InFlight)) {
                        save.attr("disabled", "disabled");
                    }
                    // A version conflict (K7) offers a reload, and the edits above are kept.
                    let save_post = res
                        .posts
                        .get()
                        .get(&record_key)
                        .cloned()
                        .unwrap_or(Post::Idle);
                    if matches!(save_post, Post::Failed(ApiError::VersionChanged)) {
                        c.with(conflict_view(
                            msg(ResourceMsg::Reload {
                                api: resource.api,
                                id: id_text.clone(),
                            }),
                            msg(ResourceMsg::UseServer {
                                api: resource.api,
                                id: id_text.clone(),
                            }),
                        ));
                    } else {
                        post_status(c, &save_post);
                    }
                }
                for action in resource.actions {
                    if !permitted(state, action.roles) || !action.applies_to(status.as_deref()) {
                        continue;
                    }
                    let key = action_key(resource.api, id, action.path);
                    if !action.fields.is_empty() {
                        form_inputs(c, action.fields, &res, &key, resource.api);
                    }
                    let button = c.button(action.label).on_click(msg(ResourceMsg::Act {
                        api: resource.api,
                        id: id_text.clone(),
                        action: action.path,
                    }));
                    if matches!(res.posts.get().get(&key), Some(Post::InFlight)) {
                        button.attr("disabled", "disabled");
                    }
                    post_status(c, &res.posts.get().get(&key).cloned().unwrap_or(Post::Idle));
                }
            }
            other => status(c, other),
        }
    })
}

/// A link to each referenced record (K10), offered only when the screen it leads to is mounted. A
/// reference to a list that no module serves gets no link.
fn reference_links(
    c: &mut ContainerBuilder<Msg>,
    state: &AppState,
    resource: &Resource,
    record: &serde_json::Value,
) {
    let patterns = mounted_routes(state);
    for field in resource.fields {
        let Kind::Ref { path, .. } = field.kind else {
            continue;
        };
        let value = cell(record, field.key);
        if value.is_empty() {
            continue;
        }
        if let Some(href) = link_to(&patterns, &format!("{path}/:id"), &[("id", &value)]) {
            c.link(href, format!("View {}", field.label));
        }
    }
}

/// Links to the screens reached from this record (see [`RelatedScreen`]), shown only when the
/// route is mounted and the viewer may open it.
fn related_record_links(c: &mut ContainerBuilder<Msg>, state: &AppState, api: &str, id: &str) {
    let patterns = mounted_routes(state);
    for screen in RELATED_RECORD_SCREENS
        .iter()
        .filter(|screen: &&RelatedScreen| screen.api == api)
    {
        if !allowed(state, screen.roles) {
            continue;
        }
        if let Some(href) = link_to(&patterns, screen.route, &[("id", id)]) {
            c.link(href, screen.label.to_string());
        }
    }
}

/// The label of a field, with its kind's hint, so the user knows what the server will accept.
fn label_for(field: &Field) -> String {
    let hint = match field.kind {
        Kind::Choice(options) => format!(" ({})", options.join(", ")),
        Kind::Check => " (yes or no)".to_string(),
        Kind::Json => " (JSON)".to_string(),
        _ => String::new(),
    };
    let required = if field.required { " *" } else { "" };
    format!("{}{hint}{required}", field.label)
}

/// One input per field. Each change is a draft message for this form. A field with a problem shows
/// its message under it, tied to the input with `aria-describedby` (spec 8.3). A bad value shows as
/// it is typed; a blank required field shows only once the user has pressed the button.
fn form_inputs(
    c: &mut ContainerBuilder<Msg>,
    fields: &[Field],
    res: &ResourceState,
    form: &str,
    api: &'static str,
) {
    // The problems as the form stands now, so a field the user has fixed shows no message. A blank
    // required field is reported only after a submit was refused.
    let current = check_form(fields, &res.form(form))
        .err()
        .unwrap_or_default();
    let submitted = matches!(res.posts.get().get(form), Some(Post::Refused(_)));
    for field in fields {
        let problem = current
            .iter()
            .find(|p| p.key == field.key && (submitted || !p.missing))
            .map(|p| p.message.clone());
        if let Kind::Lines(columns) = field.kind {
            lines_editor(c, res, api, form, field, columns, problem);
            continue;
        }
        if let Kind::Ref { path, list_key } = field.kind {
            ref_picker(c, res, api, form, field, path, list_key, problem);
            continue;
        }
        let value = res.draft(form, field.key);
        let form_key = form.to_string();
        let key = field.key;
        let id = error_id(form, field.key);
        let input = c
            .input(value)
            .aria("label", label_for(field))
            .on_input(move |v| {
                msg(ResourceMsg::Draft {
                    api,
                    form: form_key.clone(),
                    key,
                    value: v,
                })
            });
        if let Some(message) = &problem {
            input
                .aria("invalid", "true")
                .aria("describedby", id.clone());
            c.with(ui::field_error(&id, message));
        }
    }
}

/// A reference picker (K5): the chosen record's label, a search box with its button, and one button
/// per match. Only the chosen id is stored in the form; a changed id loses its label.
#[allow(clippy::too_many_arguments)]
fn ref_picker(
    c: &mut ContainerBuilder<Msg>,
    res: &ResourceState,
    api: &'static str,
    form: &str,
    field: &Field,
    path: &'static str,
    list_key: &'static str,
    problem: Option<String>,
) {
    let key = field.key;
    let picker = picker_key(form, key);
    let value = res.draft(form, key);
    let chosen = res
        .picked
        .get()
        .get(&picker)
        .cloned()
        .filter(|(id, _)| *id == value);
    let shown = match chosen {
        Some((_, label)) => label,
        None if value.is_empty() => "none chosen".to_string(),
        None => format!("id {value}"),
    };
    c.text(format!("{}: {shown}", field.label));
    let id = error_id(form, key);
    let (query_form, search_form) = (form.to_string(), form.to_string());
    let search = c
        .input(res.draft(&picker, "query"))
        .aria("label", format!("Search {}", field.label))
        .on_input(move |v| {
            msg(ResourceMsg::PickerQuery {
                api,
                form: query_form.clone(),
                key,
                value: v,
            })
        });
    if problem.is_some() {
        search
            .aria("invalid", "true")
            .aria("describedby", id.clone());
    }
    c.button(format!("Search {}", field.label))
        .on_click(msg(ResourceMsg::PickerSearch {
            api,
            form: search_form.clone(),
            key,
            path,
        }));
    match res.pickers.get().get(&picker) {
        Some(Slot::Loading(_)) => {
            c.text("Searching…".to_string());
        }
        Some(Slot::Failed(error)) => {
            c.with(ui::alert(&error.user_message()));
        }
        Some(Slot::Ready(_)) => {
            let items = picker_items(res, form, key, list_key);
            if items.is_empty() {
                c.text("No matches.".to_string());
            }
            for (index, item) in items.iter().enumerate() {
                c.button(format!("Choose {}", item.label())).on_click(msg(
                    ResourceMsg::PickerSelect {
                        api,
                        form: form.to_string(),
                        key,
                        list_key,
                        index,
                    },
                ));
            }
        }
        Some(Slot::Idle) | None => {}
    }
    if let Some(message) = problem {
        c.with(ui::field_error(&id, &message));
    }
}

/// The id of a field's error, unique on the page: the form and the field name, with characters an
/// id should not carry replaced.
fn error_id(form: &str, key: &str) -> String {
    let clean: String = format!("{form}-{key}")
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    format!("err-{clean}")
}

/// A line list (K9): one row of inputs per line, each with a remove button, and an add button. The
/// line total is a preview under the lines; the server's total is the one saved.
fn lines_editor(
    c: &mut ContainerBuilder<Msg>,
    res: &ResourceState,
    api: &'static str,
    form: &str,
    field: &Field,
    columns: &[Field],
    problem: Option<String>,
) {
    let draft = res.draft(form, field.key);
    let rows = crate::state::rows_of(&draft);
    c.text(field.label.to_string());
    if rows.is_empty() {
        c.text("No lines yet.".to_string());
    }
    for (index, row) in rows.iter().enumerate() {
        let number = index + 1;
        c.text(format!("Line {number}"));
        for column in columns {
            let value = row
                .get(column.key)
                .map(crate::state::cell_text)
                .unwrap_or_default();
            let (form_key, key, col) = (form.to_string(), field.key, column.key);
            c.input(value)
                .aria("label", format!("Line {number} {}", column.label))
                .on_input(move |v| {
                    msg(ResourceMsg::LineEdit {
                        api,
                        form: form_key.clone(),
                        key,
                        row: index,
                        column: col,
                        value: v,
                    })
                });
        }
        c.button(format!("Remove line {number}"))
            .on_click(msg(ResourceMsg::LineRemove {
                api,
                form: form.to_string(),
                key: field.key,
                row: index,
            }));
    }
    c.button("Add line".to_string())
        .on_click(msg(ResourceMsg::LineAdd {
            api,
            form: form.to_string(),
            key: field.key,
        }));
    if let Some(total) = crate::state::lines_total(columns, &draft) {
        c.text(format!(
            "Line total {total} (a preview; the server's total is the one saved)"
        ));
    }
    if let Some(message) = problem {
        c.with(ui::field_error(&error_id(form, field.key), &message));
    }
}

fn post_status(c: &mut ContainerBuilder<Msg>, post: &Post) {
    match post {
        Post::Idle | Post::InFlight => {}
        Post::Done(_) => {
            c.with(ui::live_text("Saved."));
        }
        Post::Refused(problems) => {
            if !problems.is_empty() {
                c.with(ui::alert(
                    "Nothing was sent. Check the fields marked above.",
                ));
            }
        }
        Post::Failed(error) => {
            c.with(ui::alert(&error.user_message()));
        }
    }
}

fn status(c: &mut ContainerBuilder<Msg>, slot: &Slot) {
    match slot {
        Slot::Idle | Slot::Ready(_) => {}
        Slot::Loading(_) => {
            c.text("Loading…".to_string());
        }
        Slot::Failed(error) => {
            c.with(ui::alert(&error.user_message()));
        }
    }
}
