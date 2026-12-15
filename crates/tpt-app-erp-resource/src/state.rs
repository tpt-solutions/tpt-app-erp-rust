//! The data behind the generic resource screens: loaded lists and records, form drafts, the body
//! each form sends, and the requests behind the buttons.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use rust_decimal::Decimal;
use serde_json::{json, Map, Value};
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method, Reply};
use tpt_app_erp_core::app::{now_unix, AppState};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::config;
use tpt_app_erp_core::kit::csv::export_path_for;
use tpt_app_erp_core::kit::filters::{filter_fields, FilterField};
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::kit::picker::{Picker, PickerItem};
use tpt_appfront::prelude::Signal;

use crate::{Action, Field, Kind, Resource};

/// Rows per page on a list screen.
pub const PAGE_SIZE: u32 = 50;

/// One loaded value. `Loading` carries the request's generation, so a late answer to an old
/// request never overwrites a newer one.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading(u64),
    Ready(Value),
    Failed(ApiError),
}

/// Where a create, save or action stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    /// The server's answer.
    Done(Value),
    /// Refused before it was sent: one or more fields failed their check. Each problem names its
    /// field, so the form shows it next to that field.
    Refused(Vec<FieldProblem>),
    Failed(ApiError),
}

/// The loaded data for one resource screen, keyed by collection path or by `path#id`.
pub struct ResourceState {
    scope: RefCell<Option<String>>,
    generation: Cell<u64>,
    /// The first slot of each list, keyed by the collection path. Holds the whole list response.
    pub lists: Signal<HashMap<String, Slot>>,
    /// The current page of each list.
    pub pages: Signal<HashMap<String, u32>>,
    /// Each loaded record, keyed by `api#id`.
    pub records: Signal<HashMap<String, Slot>>,
    /// The text in each form field. A create form is keyed by the collection path, an edit form by
    /// `api#id`.
    pub drafts: Signal<HashMap<String, HashMap<String, String>>>,
    /// The state of each create, save and action, keyed as its form or `api#id!action`.
    pub posts: Signal<HashMap<String, Post>>,
    /// The `ETag` each record was read with, keyed by `api#id`. Sent back as `If-Match` on save so
    /// a save over a newer version is refused with a 412 rather than silently overwriting it.
    pub etags: Signal<HashMap<String, String>>,
    /// The filter fields of each list, read from its OpenAPI document (K2), keyed by collection path.
    /// A list whose document cannot be read has an empty entry and no filter bar.
    pub filters: Signal<HashMap<String, Vec<FilterField>>>,
    /// The last search of each reference picker (K5), keyed by `picker_key`. Holds the list response.
    pub pickers: Signal<HashMap<String, Slot>>,
    /// The chosen record of each reference picker: its id and label, keyed by `picker_key`. The label
    /// is shown only while the form still holds that id.
    pub picked: Signal<HashMap<String, (String, String)>>,
    /// The last CSV export of each list (K8), keyed by collection path. Holds the CSV text.
    pub exports: Signal<HashMap<String, Slot>>,
}

impl Default for ResourceState {
    fn default() -> Self {
        Self {
            scope: RefCell::new(None),
            generation: Cell::new(0),
            lists: Signal::new(HashMap::new()),
            pages: Signal::new(HashMap::new()),
            records: Signal::new(HashMap::new()),
            drafts: Signal::new(HashMap::new()),
            posts: Signal::new(HashMap::new()),
            etags: Signal::new(HashMap::new()),
            filters: Signal::new(HashMap::new()),
            pickers: Signal::new(HashMap::new()),
            picked: Signal::new(HashMap::new()),
            exports: Signal::new(HashMap::new()),
        }
    }
}

impl ResourceState {
    /// Drop everything loaded for another tenant, so one tenant never sees another's records.
    pub fn scope_to(&self, tenant: &str) {
        let mut scope = self.scope.borrow_mut();
        if scope.as_deref() != Some(tenant) {
            *scope = Some(tenant.to_string());
            self.lists.set(HashMap::new());
            self.pages.set(HashMap::new());
            self.records.set(HashMap::new());
            self.drafts.set(HashMap::new());
            self.posts.set(HashMap::new());
            self.etags.set(HashMap::new());
            self.filters.set(HashMap::new());
            self.pickers.set(HashMap::new());
            self.picked.set(HashMap::new());
            self.exports.set(HashMap::new());
        }
    }

    /// Change one field of a form.
    pub fn set_draft(&self, form: &str, key: &str, value: String) {
        let mut drafts = self.drafts.get();
        drafts
            .entry(form.to_string())
            .or_default()
            .insert(key.to_string(), value);
        self.drafts.set(drafts);
    }

    /// The text in one form field.
    pub fn draft(&self, form: &str, key: &str) -> String {
        self.drafts
            .get()
            .get(form)
            .and_then(|f| f.get(key))
            .cloned()
            .unwrap_or_default()
    }

    /// The whole draft of a form.
    pub fn form(&self, form: &str) -> HashMap<String, String> {
        self.drafts.get().get(form).cloned().unwrap_or_default()
    }

    fn next_generation(&self) -> u64 {
        let next = self.generation.get() + 1;
        self.generation.set(next);
        next
    }
}

/// The key of a collection's create form.
pub fn create_key(api: &str) -> String {
    api.to_string()
}

/// The key of one record's edit form, and of its loaded record.
pub fn edit_key(api: &str, id: &str) -> String {
    format!("{api}#{id}")
}

/// The key of a list's filter values, kept as a form in the drafts. The `?` keeps it apart from the
/// create key (the collection path) and the edit key (`path#id`).
pub fn filter_key(api: &str) -> String {
    format!("{api}?filters")
}

/// The key of one action's state on one record.
pub fn action_key(api: &str, id: &str, action: &str) -> String {
    format!("{api}#{id}!{action}")
}

/// The state for this session. Drops old tenant data first if the tenant has changed.
pub fn resource_state(state: &AppState) -> Rc<ResourceState> {
    let res = state.module_state::<ResourceState>();
    if let Some(session) = state.session.current() {
        res.scope_to(session.tenant());
    }
    res
}

/// Text for a JSON value as a table cell or a form field.
pub fn scalar_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => format!("{} item(s)", items.len()),
        Value::Object(map) => {
            if map.contains_key("amount") {
                money_text(value)
            } else {
                "…".to_string()
            }
        }
    }
}

/// The text for a money value in either wire shape, or the raw text if it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => scalar_text(value),
    }
}

/// The value at a dotted key (`customer.name`), as display text.
pub fn cell(record: &Value, key: &str) -> String {
    let mut current = record;
    for part in key.split('.') {
        match current.get(part) {
            Some(next) => current = next,
            None => return String::new(),
        }
    }
    scalar_text(current)
}

/// The rows of a list response: the array under `list_key`, or the whole body when it is an array.
pub fn rows(body: &Value, list_key: &str) -> Vec<Value> {
    let array = if list_key.is_empty() {
        Some(body)
    } else {
        body.get(list_key)
    };
    array.and_then(Value::as_array).cloned().unwrap_or_default()
}

/// The `id` of a record, as text. Ids may be strings or numbers on the wire.
pub fn record_id(record: &Value) -> String {
    cell(record, "id")
}

/// The draft a form starts from, read off a loaded record. Fields the record lacks start blank.
pub fn draft_from(fields: &[Field], record: &Value) -> HashMap<String, String> {
    fields
        .iter()
        .map(|field| {
            let text = match (field.kind, record.get(field.key)) {
                (Kind::Lines(columns), Some(Value::Array(rows))) => Value::Array(
                    rows.iter()
                        .map(|row| {
                            Value::Object(
                                columns
                                    .iter()
                                    .map(|c| {
                                        let cell =
                                            row.get(c.key).map(cell_text).unwrap_or_default();
                                        (c.key.to_string(), Value::String(cell))
                                    })
                                    .collect(),
                            )
                        })
                        .collect(),
                )
                .to_string(),
                (Kind::Json, Some(value)) if !value.is_null() => value.to_string(),
                (_, Some(Value::Object(map))) if map.contains_key("amount") => {
                    map.get("amount").map(scalar_text).unwrap_or_default()
                }
                (_, Some(value)) => scalar_text(value),
                (_, None) => String::new(),
            };
            (field.key.to_string(), text)
        })
        .collect()
}

/// The first problem's text, for the tests that check one message at a time.
#[cfg(test)]
fn build_body(fields: &[Field], form: &HashMap<String, String>) -> Result<Value, String> {
    check_form(fields, form).map_err(|problems| problems[0].message.clone())
}

/// One problem with one field of a form. `missing` is true for a required field left blank: that is
/// reported when the user submits, not while they are still filling the form in.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldProblem {
    pub key: &'static str,
    pub message: String,
    pub missing: bool,
}

/// Check every field of a form and build the JSON body it sends. Every problem is returned, each
/// tied to its field. Blank optional fields are left out of the body.
pub fn check_form(
    fields: &[Field],
    form: &HashMap<String, String>,
) -> Result<Value, Vec<FieldProblem>> {
    let mut body = Map::new();
    let mut problems = Vec::new();
    for field in fields {
        let raw = form.get(field.key).map(|s| s.trim()).unwrap_or("");
        if raw.is_empty() {
            if field.required {
                problems.push(FieldProblem {
                    key: field.key,
                    message: format!("{} is required.", field.label),
                    missing: true,
                });
            }
            continue;
        }
        match value_for(field, raw) {
            Ok(value) => {
                body.insert(field.key.to_string(), value);
            }
            Err(message) => problems.push(FieldProblem {
                key: field.key,
                message,
                missing: false,
            }),
        }
    }
    if problems.is_empty() {
        Ok(Value::Object(body))
    } else {
        Err(problems)
    }
}

/// The JSON value of one non-blank field, checked against its kind.
fn value_for(field: &Field, raw: &str) -> Result<Value, String> {
    let value = match field.kind {
        Kind::Text | Kind::Ref { .. } => Value::String(raw.to_string()),
        Kind::Number => match raw.parse::<i64>() {
            Ok(n) => json!(n),
            Err(_) => return Err(format!("{} must be a whole number.", field.label)),
        },
        Kind::Decimal => match raw.parse::<Decimal>() {
            Ok(_) => Value::String(raw.to_string()),
            Err(_) => return Err(format!("{} must be a number.", field.label)),
        },
        Kind::Money => match tpt_app_erp_core::money::check_amount(raw) {
            Ok(amount) => json!({ "amount": amount.to_string(), "currency": "USD" }),
            Err(reason) => return Err(format!("{}: {reason}.", field.label)),
        },
        Kind::Float => match raw.parse::<f64>() {
            Ok(n) => json!(n),
            Err(_) => return Err(format!("{} must be a number.", field.label)),
        },
        Kind::Choice(options) => {
            if options.contains(&raw) {
                Value::String(raw.to_string())
            } else {
                return Err(format!(
                    "{} must be one of: {}.",
                    field.label,
                    options.join(", ")
                ));
            }
        }
        Kind::Lines(columns) => lines_value(field, columns, raw)?,
        Kind::Json => match serde_json::from_str::<Value>(raw) {
            Ok(value) => value,
            Err(_) => return Err(format!("{} must be valid JSON.", field.label)),
        },
        Kind::Check => match raw.to_ascii_lowercase().as_str() {
            "yes" | "true" => Value::Bool(true),
            "no" | "false" => Value::Bool(false),
            _ => return Err(format!("{} must be yes or no.", field.label)),
        },
    };
    Ok(value)
}

/// A `Lines` field's draft (a JSON array of objects whose cells are text) as the typed JSON array
/// the server takes. Each line is checked against the columns, and a problem names its line.
fn lines_value(field: &Field, columns: &[Field], raw: &str) -> Result<Value, String> {
    let rows: Vec<Value> = serde_json::from_str(raw)
        .map_err(|_| format!("{} must be a list of lines.", field.label))?;
    if rows.is_empty() && field.required {
        return Err(format!("{} needs at least one line.", field.label));
    }
    let mut out = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let number = index + 1;
        let Value::Object(cells) = row else {
            return Err(format!("{} line {number} must be a line.", field.label));
        };
        let mut line = Map::new();
        for column in columns {
            let text = cells.get(column.key).map(cell_text).unwrap_or_default();
            let text = text.trim();
            if text.is_empty() {
                if column.required {
                    return Err(format!(
                        "{} line {number}: {} is required.",
                        field.label, column.label
                    ));
                }
                continue;
            }
            let value = value_for(column, text)
                .map_err(|problem| format!("{} line {number}: {problem}", field.label))?;
            line.insert(column.key.to_string(), value);
        }
        out.push(Value::Object(line));
    }
    Ok(Value::Array(out))
}

/// A cell as the text a line's input shows: a money object gives its amount, anything else its
/// scalar text.
pub fn cell_text(value: &Value) -> String {
    match value {
        Value::Object(map) if map.contains_key("amount") => {
            map.get("amount").map(scalar_text).unwrap_or_default()
        }
        other => scalar_text(other),
    }
}

/// The lines of a `Lines` draft. A draft that is not a list of objects shows no lines.
pub fn rows_of(draft: &str) -> Vec<Value> {
    serde_json::from_str::<Vec<Value>>(draft)
        .unwrap_or_default()
        .into_iter()
        .filter(Value::is_object)
        .collect()
}

fn store_rows(res: &ResourceState, form: &str, key: &str, rows: Vec<Value>) {
    res.set_draft(form, key, Value::Array(rows).to_string());
}

/// Add an empty line, with every column blank.
pub fn line_add(res: &ResourceState, form: &str, field: &Field) {
    let Kind::Lines(columns) = field.kind else {
        return;
    };
    let mut rows = rows_of(&res.draft(form, field.key));
    let blank: Map<String, Value> = columns
        .iter()
        .map(|c| (c.key.to_string(), Value::String(String::new())))
        .collect();
    rows.push(Value::Object(blank));
    store_rows(res, form, field.key, rows);
}

/// Remove one line. A line that is not there changes nothing.
pub fn line_remove(res: &ResourceState, form: &str, key: &str, row: usize) {
    let mut rows = rows_of(&res.draft(form, key));
    if row < rows.len() {
        rows.remove(row);
        store_rows(res, form, key, rows);
    }
}

/// Set one cell of one line. A line that is not there changes nothing.
pub fn line_edit(
    res: &ResourceState,
    form: &str,
    key: &str,
    row: usize,
    column: &str,
    value: String,
) {
    let mut rows = rows_of(&res.draft(form, key));
    if let Some(Value::Object(cells)) = rows.get_mut(row) {
        cells.insert(column.to_string(), Value::String(value));
        store_rows(res, form, key, rows);
    }
}

/// The preview total of a `Lines` draft: the sum of quantity times unit price, plus tax where the
/// columns have it. Only shown when the columns include `qty` and `unit_price`. A preview; the
/// server's total is the one saved. Lines whose cells do not parse count as zero.
pub fn lines_total(columns: &[Field], draft: &str) -> Option<Decimal> {
    let has = |name: &str| columns.iter().any(|c| c.key == name);
    if !(has("qty") && has("unit_price")) {
        return None;
    }
    let total = rows_of(draft)
        .iter()
        .map(|row| {
            let cell = |name: &str| -> Decimal {
                row.get(name)
                    .map(cell_text)
                    .and_then(|t| t.trim().parse::<Decimal>().ok())
                    .unwrap_or(Decimal::ZERO)
            };
            let tax = if has("tax") {
                cell("tax")
            } else {
                Decimal::ZERO
            };
            cell("qty") * cell("unit_price") + tax
        })
        .sum();
    Some(total)
}

/// The `page` query for a list.
pub fn list_path(api: &str, page: u32) -> String {
    list_path_with(api, page, &[])
}

/// A list path with the filter values that are set, as query parameters (K2).
pub fn list_path_with(api: &str, page: u32, filters: &[(String, String)]) -> String {
    let mut path = format!("{api}?page={page}&per_page={PAGE_SIZE}");
    for (name, value) in filters {
        path.push_str(&format!(
            "&{}={}",
            percent_encode(name),
            percent_encode(value)
        ));
    }
    path
}

/// The filter values a list is asked for: each declared filter that has a non-blank value.
pub fn filter_pairs(res: &ResourceState, api: &str) -> Vec<(String, String)> {
    let fields = res.filters.get().get(api).cloned().unwrap_or_default();
    let values = res.form(&filter_key(api));
    fields
        .iter()
        .filter_map(|field| {
            let value = values.get(&field.name)?.trim();
            (!value.is_empty()).then(|| (field.name.clone(), value.to_string()))
        })
        .collect()
}

/// The key of one reference picker on one form field (K5). Its search text is kept in the drafts
/// under the `query` key, and its results in `pickers`.
pub fn picker_key(form: &str, field: &str) -> String {
    format!("{form}?pick:{field}")
}

/// Search the referenced list for the picker's text (K5). A blank search sends nothing and clears the
/// matches. The answer is kept only if no newer search has started.
pub fn picker_search(
    state: &AppState,
    res: &Rc<ResourceState>,
    form: &str,
    field: &str,
    path: &str,
) {
    let key = picker_key(form, field);
    let mut picker = Picker::new();
    picker.set_query(&res.draft(&key, "query"));
    let Some(query) = picker.search_path(path) else {
        let mut all = res.pickers.get();
        all.insert(key, Slot::Ready(json!([])));
        res.pickers.set(all);
        return;
    };
    let generation = res.next_generation();
    let mut all = res.pickers.get();
    all.insert(key.clone(), Slot::Loading(generation));
    res.pickers.set(all);
    let signal = res.pickers.clone();
    request(state, Method::Get, query, None, None, move |result| {
        settle(
            &signal,
            &key,
            generation,
            result.and_then(|reply| decode(&reply.body)),
        );
    });
}

/// The matches of the picker's last search, as picker items.
pub fn picker_items(
    res: &ResourceState,
    form: &str,
    field: &str,
    list_key: &str,
) -> Vec<PickerItem> {
    match res.pickers.get().get(&picker_key(form, field)) {
        Some(Slot::Ready(body)) => rows(body, list_key)
            .iter()
            .filter_map(PickerItem::from_record)
            .collect(),
        _ => Vec::new(),
    }
}

/// Choose one match: the form stores its id, and the picker remembers its label (K5).
pub fn picker_select(res: &ResourceState, form: &str, field: &str, list_key: &str, index: usize) {
    let key = picker_key(form, field);
    let mut picker = Picker::new();
    picker.set_results(picker_items(res, form, field, list_key));
    let Some(item) = picker.select(index).cloned() else {
        return;
    };
    res.set_draft(form, field, item.id.clone());
    let mut picked = res.picked.get();
    picked.insert(key, (item.id.clone(), item.label()));
    res.picked.set(picked);
}

/// The key of a collection's CSV import: its pasted text is a draft under `csv`, and its answer is a
/// post under this key (K8).
pub fn import_key(api: &str) -> String {
    format!("{api}?import")
}

/// Export a list as CSV (K8): `GET {api}/export.csv` with the filters that are set. Every page is read
/// by the server, so paging is not sent.
pub fn export(state: &AppState, res: &Rc<ResourceState>, resource: &Resource) {
    let key = resource.api.to_string();
    let generation = res.next_generation();
    let mut all = res.exports.get();
    all.insert(key.clone(), Slot::Loading(generation));
    res.exports.set(all);
    let signal = res.exports.clone();
    let path = export_path_for(resource.api, &filter_pairs(res, resource.api));
    request(state, Method::Get, path, None, None, move |result| {
        settle(
            &signal,
            &key,
            generation,
            result.map(|reply| Value::String(reply.body)),
        );
    });
}

/// Import the pasted rows (K8): `POST {api}/import.csv` with the text as the body. The server checks
/// every row before it writes, and answers `{"created": n}` or one 400 message.
pub fn import_csv(state: &AppState, res: &Rc<ResourceState>, resource: &Resource) {
    let key = import_key(resource.api);
    if in_flight(res, &key) {
        return;
    }
    let text = res.draft(&key, "csv");
    if text.trim().is_empty() {
        return;
    }
    set_post(res, &key, Post::InFlight);
    let posts = res.posts.clone();
    request(
        state,
        Method::Post,
        format!("{}/import.csv", resource.api),
        Some(text),
        None,
        move |result| {
            let post = match result.and_then(|reply| decode(&reply.body)) {
                Ok(value) => Post::Done(value),
                Err(error) => Post::Failed(error),
            };
            let mut all = posts.get();
            all.insert(key, post);
            posts.set(all);
        },
    );
}

/// Read a list's filter fields from `{api}/openapi.json` (K2). A list whose document cannot be
/// read gets an empty filter bar, and the list still loads without filters.
fn load_filters(state: &AppState, res: &Rc<ResourceState>, resource: &Resource) {
    let api = resource.api.to_string();
    let filters = res.filters.clone();
    request(
        state,
        Method::Get,
        format!("{}/openapi.json", resource.api),
        None,
        None,
        move |result| {
            let fields = result
                .ok()
                .and_then(|reply| filter_fields(&reply.body, &api).ok())
                .unwrap_or_default();
            let mut all = filters.get();
            all.insert(api, fields);
            filters.set(all);
        },
    );
}

fn request(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    if_match: Option<String>,
    done: impl FnOnce(Result<Reply, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api
            .call_session_with(&session, now, method, &path, body, if_match.as_deref())
            .await;
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

fn decode(text: &str) -> Result<Value, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Set a slot to its answer, but only if it is still the request that set it loading.
fn settle(
    slot: &Signal<HashMap<String, Slot>>,
    key: &str,
    generation: u64,
    result: Result<Value, ApiError>,
) {
    let mut map = slot.get();
    let waiting = matches!(map.get(key), Some(Slot::Loading(g)) if *g == generation);
    if waiting {
        map.insert(
            key.to_string(),
            match result {
                Ok(value) => Slot::Ready(value),
                Err(error) => Slot::Failed(error),
            },
        );
        slot.set(map);
    }
}

/// Load one page of a collection (`GET {api}?page=&per_page=`).
pub fn load_list(state: &AppState, res: &Rc<ResourceState>, resource: &Resource, page: u32) {
    let key = resource.api.to_string();
    if !res.filters.get().contains_key(resource.api) {
        load_filters(state, res, resource);
    }
    let query = list_path_with(resource.api, page.max(1), &filter_pairs(res, resource.api));
    let generation = res.next_generation();
    let mut lists = res.lists.get();
    lists.insert(key.clone(), Slot::Loading(generation));
    res.lists.set(lists);
    let mut pages = res.pages.get();
    pages.insert(key.clone(), page.max(1));
    res.pages.set(pages);
    let signal = res.lists.clone();
    request(state, Method::Get, query, None, None, move |result| {
        settle(
            &signal,
            &key,
            generation,
            result.and_then(|reply| decode(&reply.body)),
        );
    });
}

/// Load one record (`GET {api}/{id}`) and start its edit form from it.
pub fn load_record(state: &AppState, res: &Rc<ResourceState>, resource: &Resource, id: &str) {
    fetch_record(state, res, resource, id, true);
}

/// Re-read a record after a version conflict (K7). The server's current values and version replace
/// the record and its version, but the user's edits stay in the form, so they can compare.
pub fn reload_record(state: &AppState, res: &Rc<ResourceState>, resource: &Resource, id: &str) {
    fetch_record(state, res, resource, id, false);
}

/// Re-read a record after a version conflict and replace the user's edits with the server's values
/// (K7, "use the server's version"). The next save carries the new version.
pub fn use_server_record(state: &AppState, res: &Rc<ResourceState>, resource: &Resource, id: &str) {
    fetch_record(state, res, resource, id, true);
}

fn fetch_record(
    state: &AppState,
    res: &Rc<ResourceState>,
    resource: &Resource,
    id: &str,
    reseed: bool,
) {
    let key = edit_key(resource.api, id);
    let generation = res.next_generation();
    let mut records = res.records.get();
    records.insert(key.clone(), Slot::Loading(generation));
    res.records.set(records);
    let signal = res.records.clone();
    let drafts = res.drafts.clone();
    let fields = resource.fields;
    let form_key = key.clone();
    let etags = res.etags.clone();
    let posts = res.posts.clone();
    request(
        state,
        Method::Get,
        format!("{}/{}", resource.api, percent_encode(id)),
        None,
        None,
        move |result| {
            let result = result.and_then(|reply| {
                if let Some(tag) = &reply.etag {
                    let mut all = etags.get();
                    all.insert(form_key.clone(), tag.clone());
                    etags.set(all);
                }
                decode(&reply.body)
            });
            if let Ok(record) = &result {
                if reseed {
                    // The server's values replace the edits (K7, "use the server's version").
                    let mut all = drafts.get();
                    all.insert(form_key.clone(), draft_from(fields, record));
                    drafts.set(all);
                }
                if matches!(posts.get().get(&form_key), Some(Post::Failed(_))) {
                    // The conflict is answered: the next save goes out with the new version.
                    let mut all = posts.get();
                    all.insert(form_key.clone(), Post::Idle);
                    posts.set(all);
                }
            }
            settle(&signal, &key, generation, result);
        },
    );
}

fn set_post(res: &ResourceState, key: &str, post: Post) {
    let mut posts = res.posts.get();
    posts.insert(key.to_string(), post);
    res.posts.set(posts);
}

fn in_flight(res: &ResourceState, key: &str) -> bool {
    matches!(res.posts.get().get(key), Some(Post::InFlight))
}

/// Send a body and record the answer under `key`. `if_match` is the version the record was read
/// with. A save (PUT) stores the version in the answer, so the next save sends that one.
fn send(
    state: &AppState,
    res: &Rc<ResourceState>,
    key: String,
    method: Method,
    path: String,
    body: Option<Value>,
    if_match: Option<String>,
) {
    send_with(state, res, key, method, path, body, if_match, None);
}

/// Like [`send`]. `idempotent` names the record and resource of an action that is safe to repeat: for it a 409
/// means the action already happened (an invoice issued twice). The record is then reloaded and the post reads as
/// done, rather than as an error.
#[allow(clippy::too_many_arguments)]
fn send_with(
    state: &AppState,
    res: &Rc<ResourceState>,
    key: String,
    method: Method,
    path: String,
    body: Option<Value>,
    if_match: Option<String>,
    idempotent: Option<(Resource, String)>,
) {
    let store_etag = matches!(method, Method::Put);
    set_post(res, &key, Post::InFlight);
    let posts = res.posts.clone();
    let etags = res.etags.clone();
    let reload_state = state.clone();
    let reload_res = Rc::clone(res);
    request(
        state,
        method,
        path,
        body.map(|b| b.to_string()),
        if_match,
        move |result| {
            let post = match result {
                Err(ApiError::PeriodClosed(_)) if idempotent.is_some() => {
                    if let Some((resource, id)) = &idempotent {
                        reload_record(&reload_state, &reload_res, resource, id);
                    }
                    Post::Done(Value::Null)
                }
                Ok(reply) => {
                    if store_etag {
                        if let Some(tag) = &reply.etag {
                            let mut all = etags.get();
                            all.insert(key.clone(), tag.clone());
                            etags.set(all);
                        }
                    }
                    match decode(&reply.body) {
                        Ok(value) => Post::Done(value),
                        Err(error) => Post::Failed(error),
                    }
                }
                Err(error) => Post::Failed(error),
            };
            let mut all = posts.get();
            all.insert(key, post);
            posts.set(all);
        },
    );
}

/// Create from the create form (`POST {api}`).
pub fn create(state: &AppState, res: &Rc<ResourceState>, resource: &Resource) {
    let key = create_key(resource.api);
    if in_flight(res, &key) {
        return;
    }
    match check_form(resource.fields, &res.form(&key)) {
        Ok(body) => send(
            state,
            res,
            key,
            Method::Post,
            resource.api.to_string(),
            Some(body),
            None,
        ),
        Err(problems) => set_post(res, &key, Post::Refused(problems)),
    }
}

/// Save the edit form of one record (`PUT {api}/{id}`).
pub fn save(state: &AppState, res: &Rc<ResourceState>, resource: &Resource, id: &str) {
    let key = edit_key(resource.api, id);
    if in_flight(res, &key) {
        return;
    }
    // The version the form was opened with. A stale one is refused by the server with a 412.
    let if_match = res.etags.get().get(&key).cloned();
    match check_form(resource.fields, &res.form(&key)) {
        Ok(body) => send(
            state,
            res,
            key,
            Method::Put,
            format!("{}/{}", resource.api, percent_encode(id)),
            Some(body),
            if_match,
        ),
        Err(problems) => set_post(res, &key, Post::Refused(problems)),
    }
}

/// Run one action on one record (`POST {api}/{id}/{path}`). An action with fields sends the body
/// its own form builds; an action without fields sends none.
pub fn act(
    state: &AppState,
    res: &Rc<ResourceState>,
    resource: &Resource,
    id: &str,
    action: &Action,
) {
    let key = action_key(resource.api, id, action.path);
    if in_flight(res, &key) {
        return;
    }
    let path = format!("{}/{}/{}", resource.api, percent_encode(id), action.path);
    if let Some(body) = action.body {
        // The fixed bodies are checked by a test; a body that does not parse sends nothing.
        let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
            return;
        };
        send(state, res, key, Method::Post, path, Some(value), None);
        return;
    }
    if action.fields.is_empty() {
        // Issuing an AR invoice is idempotent on the server: a repeat answers 409, which means it is issued.
        let idempotent = (resource.api == "/ar/invoices" && action.path == "issue")
            .then(|| (*resource, id.to_string()));
        send_with(state, res, key, Method::Post, path, None, None, idempotent);
        return;
    }
    match check_form(action.fields, &res.form(&key)) {
        Ok(body) => send(state, res, key, Method::Post, path, Some(body), None),
        Err(problems) => set_post(res, &key, Post::Refused(problems)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    const FIELDS: &[Field] = &[
        Field::new("name", "Name", Kind::Text).required(),
        Field::new("qty", "Quantity", Kind::Decimal),
        Field::new("count", "Count", Kind::Number),
        Field::new("status", "Status", Kind::Choice(&["draft", "open"])),
        Field::new("lines", "Lines", Kind::Json),
        Field::new("paid", "Paid", Kind::Check),
    ];

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_complete_form_is_sent_in_the_shape_each_kind_declares() {
        let body = build_body(
            FIELDS,
            &form(&[
                ("name", "Ada"),
                ("qty", "2.50"),
                ("count", "3"),
                ("status", "open"),
                ("lines", "[1,2]"),
                ("paid", "yes"),
            ]),
        )
        .unwrap();
        assert_eq!(body["name"], "Ada");
        assert_eq!(body["qty"], "2.50");
        assert_eq!(body["count"], 3);
        assert_eq!(body["status"], "open");
        assert_eq!(body["lines"], json!([1, 2]));
        assert_eq!(body["paid"], true);
    }

    #[test]
    fn every_bad_field_is_reported_against_its_own_key() {
        let problems = check_form(
            FIELDS,
            &form(&[("qty", "abc"), ("count", "1.5"), ("name", "")]),
        )
        .unwrap_err();
        let keys: Vec<&str> = problems.iter().map(|p| p.key).collect();
        assert_eq!(keys, ["name", "qty", "count"]);
        assert!(problems[0].missing, "a blank required field is missing");
        assert!(problems[1..].iter().all(|p| !p.missing));
    }

    #[test]
    fn a_required_field_left_blank_is_refused_by_name() {
        let problem = build_body(FIELDS, &form(&[("qty", "1")])).unwrap_err();
        assert_eq!(problem, "Name is required.");
    }

    #[test]
    fn each_kind_refuses_a_value_of_the_wrong_shape() {
        for (pairs, message) in [
            (
                vec![("name", "x"), ("qty", "abc")],
                "Quantity must be a number.",
            ),
            (
                vec![("name", "x"), ("count", "1.5")],
                "Count must be a whole number.",
            ),
            (
                vec![("name", "x"), ("status", "closed")],
                "Status must be one of: draft, open.",
            ),
            (
                vec![("name", "x"), ("lines", "{")],
                "Lines must be valid JSON.",
            ),
            (
                vec![("name", "x"), ("paid", "maybe")],
                "Paid must be yes or no.",
            ),
        ] {
            assert_eq!(build_body(FIELDS, &form(&pairs)).unwrap_err(), message);
        }
    }

    #[test]
    fn blank_optional_fields_are_left_out() {
        let body = build_body(FIELDS, &form(&[("name", "x"), ("qty", "  ")])).unwrap();
        assert!(body.get("qty").is_none());
    }

    #[test]
    fn a_record_seeds_its_edit_form_and_money_shows_its_amount() {
        let record = json!({
            "name": "Ada",
            "qty": "4",
            "count": 9,
            "status": "draft",
            "lines": [1],
            "paid": false,
            "total": {"amount": "12.50", "currency": "USD"}
        });
        let draft = draft_from(FIELDS, &record);
        assert_eq!(draft["name"], "Ada");
        assert_eq!(draft["count"], "9");
        assert_eq!(draft["paid"], "false");
        assert_eq!(draft["lines"], "[1]");
        assert_eq!(cell(&record, "total"), "12.50 USD");
    }

    #[test]
    fn dotted_keys_reach_nested_values() {
        let record = json!({"customer": {"name": "Ada"}});
        assert_eq!(cell(&record, "customer.name"), "Ada");
        assert_eq!(cell(&record, "customer.missing"), "");
    }

    #[test]
    fn rows_come_from_the_list_key_or_a_bare_array() {
        assert_eq!(rows(&json!({"items": [1, 2]}), "items").len(), 2);
        assert_eq!(rows(&json!([1, 2, 3]), "").len(), 3);
        assert!(rows(&json!({}), "items").is_empty());
    }

    #[test]
    fn keys_separate_the_create_form_from_each_record() {
        assert_eq!(create_key("/ar/invoices"), "/ar/invoices");
        assert_eq!(edit_key("/ar/invoices", "7"), "/ar/invoices#7");
        assert_eq!(
            action_key("/ar/invoices", "7", "issue"),
            "/ar/invoices#7!issue"
        );
        assert_eq!(
            list_path("/ar/invoices", 2),
            "/ar/invoices?page=2&per_page=50"
        );
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    use crate::{Field, Kind};

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn money_is_sent_in_the_servers_object_form() {
        let fields = [Field::new("price", "Price", Kind::Money).required()];
        let body = build_body(&fields, &form(&[("price", "1.50")])).unwrap();
        assert_eq!(
            body["price"],
            serde_json::json!({"amount": "1.50", "currency": "USD"})
        );
    }

    #[test]
    fn a_float_is_sent_as_a_json_number() {
        let fields = [Field::new("lat", "Lat", Kind::Float).required()];
        let body = build_body(&fields, &form(&[("lat", "51.5")])).unwrap();
        assert_eq!(body["lat"], serde_json::json!(51.5));
        assert!(build_body(&fields, &form(&[("lat", "north")])).is_err());
    }
}

#[cfg(test)]
mod money_input_tests {
    use super::*;
    use crate::Kind;

    const MONEY: Field = Field::new("price", "Price", Kind::Money);

    #[test]
    fn money_input_accepts_plain_amounts_and_wraps_them_as_money() {
        assert_eq!(
            value_for(&MONEY, "1234.5").unwrap(),
            json!({ "amount": "1234.5", "currency": "USD" })
        );
        assert_eq!(
            value_for(&MONEY, " 0.00 ").unwrap(),
            json!({ "amount": "0.00", "currency": "USD" })
        );
    }

    #[test]
    fn money_input_rejects_exponents_signs_and_extra_places_with_the_field_name() {
        for (bad, reason) in [
            ("1e3", "Enter a number such as 100.00"),
            ("-5", "Enter a number such as 100.00"),
            ("5.001", "At most two decimal places"),
        ] {
            let error = value_for(&MONEY, bad).unwrap_err();
            assert!(error.starts_with("Price: "), "{error}");
            assert!(error.contains(reason), "{error}");
        }
    }
}

#[cfg(test)]
mod lines_tests {
    use super::*;
    use crate::Kind;

    const COLUMNS: &[Field] = &[
        Field::new("item", "Item", Kind::Text).required(),
        Field::new("qty", "Qty", Kind::Number).required(),
        Field::new("unit_price", "Unit price", Kind::Money),
        Field::new("tax", "Tax", Kind::Money),
    ];
    const LINES: Field = Field::new("lines", "Lines", Kind::Lines(COLUMNS)).required();

    fn form(text: &str) -> HashMap<String, String> {
        HashMap::from([("lines".to_string(), text.to_string())])
    }

    #[test]
    fn a_line_list_is_sent_as_typed_lines() {
        let body = build_body(
            &[LINES],
            &form(r#"[{"item":"A","qty":"2","unit_price":"5.00","tax":""}]"#),
        )
        .unwrap();
        assert_eq!(
            body["lines"],
            json!([{"item": "A", "qty": 2, "unit_price": {"amount": "5.00", "currency": "USD"}}])
        );
    }

    #[test]
    fn a_bad_cell_names_its_line_and_column() {
        let problem = build_body(
            &[LINES],
            &form(r#"[{"item":"A","qty":"2"},{"item":"B","qty":"x"}]"#),
        )
        .unwrap_err();
        assert_eq!(problem, "Lines line 2: Qty must be a whole number.");
        let blank = build_body(&[LINES], &form(r#"[{"item":"","qty":"1"}]"#)).unwrap_err();
        assert_eq!(blank, "Lines line 1: Item is required.");
    }

    #[test]
    fn a_required_line_list_needs_a_line() {
        assert_eq!(
            build_body(&[LINES], &form("[]")).unwrap_err(),
            "Lines needs at least one line."
        );
        assert_eq!(
            build_body(&[LINES], &form("")).unwrap_err(),
            "Lines is required."
        );
    }

    #[test]
    fn lines_can_be_added_edited_and_removed() {
        let res = ResourceState::default();
        line_add(&res, "new", &LINES);
        line_add(&res, "new", &LINES);
        assert_eq!(rows_of(&res.draft("new", "lines")).len(), 2);
        line_edit(&res, "new", "lines", 1, "qty", "7".to_string());
        assert_eq!(rows_of(&res.draft("new", "lines"))[1]["qty"], "7");
        line_remove(&res, "new", "lines", 0);
        let rows = rows_of(&res.draft("new", "lines"));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["qty"], "7");
        // An index that is not there changes nothing.
        line_remove(&res, "new", "lines", 9);
        line_edit(&res, "new", "lines", 9, "qty", "1".to_string());
        assert_eq!(rows_of(&res.draft("new", "lines")).len(), 1);
    }

    #[test]
    fn the_preview_total_is_quantity_times_price_plus_tax() {
        let draft = r#"[{"qty":"2","unit_price":"5.00","tax":"1.00"},{"qty":"1","unit_price":"10","tax":""}]"#;
        assert_eq!(
            lines_total(COLUMNS, draft),
            Some("21".parse::<Decimal>().unwrap())
        );
        assert_eq!(lines_total(&COLUMNS[..1], draft), None);
    }

    #[test]
    fn a_record_loads_into_text_rows() {
        let record = json!({"lines": [{"item": "A", "qty": 2, "unit_price": {"amount": "5.00", "currency": "USD"}}]});
        let draft = draft_from(&[LINES], &record);
        let rows = rows_of(&draft["lines"]);
        assert_eq!(rows[0]["qty"], "2");
        assert_eq!(rows[0]["unit_price"], "5.00");
        assert_eq!(rows[0]["tax"], "");
    }
}

#[cfg(test)]
mod filter_tests {
    use super::*;
    use tpt_app_erp_core::kit::filters::FilterKind;

    const API: &str = "/ar/customers";

    fn filter(name: &str, kind: FilterKind) -> FilterField {
        FilterField {
            name: name.to_string(),
            kind,
            required: false,
        }
    }

    #[test]
    fn set_filters_are_sent_as_encoded_query_parameters() {
        let filters = [
            ("name_contains".to_string(), "Ada & Co".to_string()),
            ("status".to_string(), "open".to_string()),
        ];
        assert_eq!(
            list_path_with(API, 2, &filters),
            "/ar/customers?page=2&per_page=50&name_contains=Ada%20%26%20Co&status=open"
        );
        assert_eq!(list_path_with(API, 1, &[]), list_path(API, 1));
    }

    #[test]
    fn blank_and_undeclared_filters_are_not_sent() {
        let res = ResourceState::default();
        res.filters.set(HashMap::from([(
            API.to_string(),
            vec![
                filter("status", FilterKind::Text),
                filter("name_contains", FilterKind::Text),
            ],
        )]));
        res.set_draft(&filter_key(API), "status", "  open ".into());
        res.set_draft(&filter_key(API), "name_contains", "   ".into());
        res.set_draft(&filter_key(API), "not_declared", "x".into());
        assert_eq!(
            filter_pairs(&res, API),
            vec![("status".to_string(), "open".to_string())]
        );
    }

    #[test]
    fn a_list_with_no_document_has_no_filters() {
        let res = ResourceState::default();
        res.set_draft(&filter_key(API), "status", "open".into());
        assert!(filter_pairs(&res, API).is_empty());
    }
}
