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
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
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
    /// Refused before it was sent: a field check failed. The text says which field.
    Refused(String),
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

/// Check a form and build the JSON body it sends. The first problem found is returned as text
/// naming the field. Blank optional fields are left out of the body.
pub fn build_body(fields: &[Field], form: &HashMap<String, String>) -> Result<Value, String> {
    let mut body = Map::new();
    for field in fields {
        let raw = form.get(field.key).map(|s| s.trim()).unwrap_or("");
        if raw.is_empty() {
            if field.required {
                return Err(format!("{} is required.", field.label));
            }
            continue;
        }
        let value = match field.kind {
            Kind::Text => Value::String(raw.to_string()),
            Kind::Number => match raw.parse::<i64>() {
                Ok(n) => json!(n),
                Err(_) => return Err(format!("{} must be a whole number.", field.label)),
            },
            Kind::Decimal => match raw.parse::<Decimal>() {
                Ok(_) => Value::String(raw.to_string()),
                Err(_) => return Err(format!("{} must be a number.", field.label)),
            },
            Kind::Money => match raw.parse::<Decimal>() {
                Ok(_) => json!({ "amount": raw, "currency": "USD" }),
                Err(_) => return Err(format!("{} must be a number.", field.label)),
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
        body.insert(field.key.to_string(), value);
    }
    Ok(Value::Object(body))
}

/// The `page` query for a list.
pub fn list_path(api: &str, page: u32) -> String {
    format!("{api}?page={page}&per_page={PAGE_SIZE}")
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
    let generation = res.next_generation();
    let mut lists = res.lists.get();
    lists.insert(key.clone(), Slot::Loading(generation));
    res.lists.set(lists);
    let mut pages = res.pages.get();
    pages.insert(key.clone(), page.max(1));
    res.pages.set(pages);
    let signal = res.lists.clone();
    request(
        state,
        Method::Get,
        list_path(resource.api, page.max(1)),
        None,
        None,
        move |result| {
            settle(
                &signal,
                &key,
                generation,
                result.and_then(|reply| decode(&reply.body)),
            );
        },
    );
}

/// Load one record (`GET {api}/{id}`) and start its edit form from it.
pub fn load_record(state: &AppState, res: &Rc<ResourceState>, resource: &Resource, id: &str) {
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
                let mut all = drafts.get();
                all.insert(form_key.clone(), draft_from(fields, record));
                drafts.set(all);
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
    let store_etag = matches!(method, Method::Put);
    set_post(res, &key, Post::InFlight);
    let posts = res.posts.clone();
    let etags = res.etags.clone();
    request(
        state,
        method,
        path,
        body.map(|b| b.to_string()),
        if_match,
        move |result| {
            let post = match result {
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
    match build_body(resource.fields, &res.form(&key)) {
        Ok(body) => send(
            state,
            res,
            key,
            Method::Post,
            resource.api.to_string(),
            Some(body),
            None,
        ),
        Err(problem) => set_post(res, &key, Post::Refused(problem)),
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
    match build_body(resource.fields, &res.form(&key)) {
        Ok(body) => send(
            state,
            res,
            key,
            Method::Put,
            format!("{}/{}", resource.api, percent_encode(id)),
            Some(body),
            if_match,
        ),
        Err(problem) => set_post(res, &key, Post::Refused(problem)),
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
    if action.fields.is_empty() {
        send(state, res, key, Method::Post, path, None, None);
        return;
    }
    match build_body(action.fields, &res.form(&key)) {
        Ok(body) => send(state, res, key, Method::Post, path, Some(body), None),
        Err(problem) => set_post(res, &key, Post::Refused(problem)),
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
