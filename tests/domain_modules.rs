//! Every domain module built on the resource module, mounted together against a fake erp-server.
//! Proves that the route table builds with all of them, that every declared screen renders and is
//! accessible, that a viewer is refused the write screens, and that a create is sent in the shape
//! the form declares. Each module's own declarations are the subject; the server is replaced.
#![cfg(all(
    feature = "oms",
    feature = "pos",
    feature = "tms",
    feature = "ar",
    feature = "ap",
    feature = "proc",
    feature = "mes",
    feature = "qms",
    feature = "cmms",
    feature = "crm",
    feature = "subs",
    feature = "fa",
    feature = "psa",
    feature = "fsm",
    feature = "con",
    feature = "re",
    feature = "rent",
    feature = "brew",
    feature = "scrap",
    feature = "aqua",
    feature = "marina",
    feature = "nurs",
))]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_core::api::{ApiError, Request, Response, Transport};
use tpt_app_erp_core::app::{apply, route_table, AppState, Module, Msg};
use tpt_app_erp_resource::{Resource, ResourceMsg};
use tpt_appfront::core::UITree;
use tpt_appfront::test::{assert_accessible, text_of, walk};

/// Every resource of every domain, with the module that owns it.
fn domains() -> Vec<(&'static str, &'static [Resource])> {
    vec![
        ("oms", tpt_app_erp_oms::RESOURCES),
        ("pos", tpt_app_erp_pos::RESOURCES),
        ("tms", tpt_app_erp_tms::RESOURCES),
        ("ar", tpt_app_erp_ar::RESOURCES),
        ("ap", tpt_app_erp_ap::RESOURCES),
        ("proc", tpt_app_erp_proc::RESOURCES),
        ("mes", tpt_app_erp_mes::RESOURCES),
        ("qms", tpt_app_erp_qms::RESOURCES),
        ("cmms", tpt_app_erp_cmms::RESOURCES),
        ("crm", tpt_app_erp_crm::RESOURCES),
        ("subs", tpt_app_erp_subs::RESOURCES),
        ("fa", tpt_app_erp_fa::RESOURCES),
        ("psa", tpt_app_erp_psa::RESOURCES),
        ("fsm", tpt_app_erp_fsm::RESOURCES),
        ("con", tpt_app_erp_con::RESOURCES),
        ("re", tpt_app_erp_re::RESOURCES),
        ("rent", tpt_app_erp_rent::RESOURCES),
        ("brew", tpt_app_erp_brew::RESOURCES),
        ("scrap", tpt_app_erp_scrap::RESOURCES),
        ("aqua", tpt_app_erp_aqua::RESOURCES),
        ("marina", tpt_app_erp_marina::RESOURCES),
        ("nurs", tpt_app_erp_nurs::RESOURCES),
    ]
}

fn modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(tpt_app_erp_oms::module()),
        Box::new(tpt_app_erp_pos::module()),
        Box::new(tpt_app_erp_tms::module()),
        Box::new(tpt_app_erp_ar::module()),
        Box::new(tpt_app_erp_ap::module()),
        Box::new(tpt_app_erp_proc::module()),
        Box::new(tpt_app_erp_mes::module()),
        Box::new(tpt_app_erp_qms::module()),
        Box::new(tpt_app_erp_cmms::module()),
        Box::new(tpt_app_erp_crm::module()),
        Box::new(tpt_app_erp_subs::module()),
        Box::new(tpt_app_erp_fa::module()),
        Box::new(tpt_app_erp_psa::module()),
        Box::new(tpt_app_erp_fsm::module()),
        Box::new(tpt_app_erp_con::module()),
        Box::new(tpt_app_erp_re::module()),
        Box::new(tpt_app_erp_rent::module()),
        Box::new(tpt_app_erp_brew::module()),
        Box::new(tpt_app_erp_scrap::module()),
        Box::new(tpt_app_erp_aqua::module()),
        Box::new(tpt_app_erp_marina::module()),
        Box::new(tpt_app_erp_nurs::module()),
    ]
}

/// A fake erp-server. Answers by "METHOD /path" and records every request it receives.
#[derive(Default)]
struct FakeServer {
    routes: RefCell<HashMap<String, (u16, String)>>,
    etags: RefCell<HashMap<String, String>>,
    seen: RefCell<Vec<Seen>>,
}

#[derive(Clone)]
struct Seen {
    line: String,
    body: Option<String>,
    if_match: Option<String>,
}

impl FakeServer {
    fn new() -> Rc<Self> {
        let server = Rc::new(Self::default());
        server.answer("POST /api/ar/customers", 201, r#"{"id":"c9","name":"Ada"}"#);
        server
    }

    fn answer(&self, key: &str, status: u16, body: &str) {
        self.routes
            .borrow_mut()
            .insert(key.to_string(), (status, body.to_string()));
    }

    fn requests(&self, key: &str) -> Vec<Seen> {
        self.seen
            .borrow()
            .iter()
            .filter(|s| s.line == key)
            .cloned()
            .collect()
    }
}

impl Transport for FakeServer {
    async fn send(&self, request: Request) -> Result<Response, ApiError> {
        let line = format!("{} {}", request.method.as_str(), request.path);
        self.seen.borrow_mut().push(Seen {
            line: line.clone(),
            body: request.body.clone(),
            if_match: request.if_match.clone(),
        });
        let (status, body) = self.routes.borrow().get(&line).cloned().unwrap_or((
            200,
            r#"{"items":[],"page":1,"per_page":50,"total":0}"#.to_string(),
        ));
        let mut response = Response::new(status, body);
        if let Some(tag) = self.etags.borrow().get(&line) {
            response = response.with_etag(tag.clone());
        }
        Ok(response)
    }
}

fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

fn signed_in(server: &Rc<FakeServer>, claims: &str) -> AppState {
    let state = AppState::new().with_transport(server.clone());
    state.token_draft.set(token(claims));
    apply(&state, &modules(), Msg::SignIn);
    state
}

fn render(state: &AppState, path: &str) -> UITree<Msg> {
    route_table(state.clone(), &modules())
        .unwrap()
        .resolve(path)
}

fn all_text(ui: &UITree<Msg>) -> String {
    walk(ui)
        .into_iter()
        .filter_map(text_of)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The cells of every data grid in the tree, one vector per row. `all_text` does not read grid cells.
fn grid_rows(ui: &UITree<Msg>) -> Vec<Vec<String>> {
    walk(ui)
        .into_iter()
        .filter_map(|node| match &node.kind {
            tpt_appfront::core::NodeKind::DataGrid { rows, .. } => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .map(|row| row.iter().map(|cell| cell.to_string()).collect())
        .collect()
}

/// Whether a node in the tree carries this accessible label.
fn has_label(ui: &UITree<Msg>, label: &str) -> bool {
    walk(ui).into_iter().any(|node| {
        node.meta
            .attrs
            .iter()
            .any(|(name, value)| name == "aria-label" && value == label)
    })
}

fn module_message(state: &AppState, message: ResourceMsg) {
    apply(state, &modules(), Msg::Module(Rc::new(message)));
}

#[test]
fn every_domain_route_table_builds_together() {
    let state = AppState::new();
    assert!(
        route_table(state, &modules()).is_ok(),
        "route conflict between domains"
    );
}

#[test]
fn every_declared_screen_renders_and_is_accessible_for_an_admin() {
    let server = FakeServer::new();
    let state = signed_in(
        &server,
        r#"{"sub":"root","tenant":"acme","roles":["admin"]}"#,
    );
    let mut rendered = 0;
    for (module, resources) in domains() {
        for resource in resources {
            let mut paths = Vec::new();
            if resource.can_create() {
                paths.push(resource.routes.new.to_string());
            }
            if resource.has_list() {
                paths.push(resource.routes.list.to_string());
            }
            if resource.has_detail() {
                paths.push(resource.routes.detail.replace(":id", "1"));
            }
            for path in paths {
                let ui = render(&state, &path);
                let text = all_text(&ui);
                assert!(
                    !text.contains("not found") && !text.contains("Not allowed"),
                    "{module} {path} did not render for an admin: {text}"
                );
                assert_accessible(&ui);
                rendered += 1;
            }
        }
    }
    assert!(
        rendered > 100,
        "expected every domain screen to render, got {rendered}"
    );
}

#[test]
fn a_viewer_is_refused_the_write_screens_of_each_domain() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    for (module, resources) in domains() {
        for resource in resources {
            if !resource.can_create() {
                continue;
            }
            let text = all_text(&render(&state, resource.routes.new));
            assert!(
                text.contains("Not allowed"),
                "{module} {} should refuse a viewer: {text}",
                resource.routes.new
            );
        }
    }
}

#[test]
fn a_customer_create_is_sent_in_the_shape_its_form_declares() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    // A required field left blank is refused before anything is sent.
    module_message(&state, ResourceMsg::Create { api: resource.api });
    assert!(server.requests("POST /api/ar/customers").is_empty());
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: resource.api.to_string(),
            key: "name",
            value: "Ada".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: resource.api.to_string(),
            key: "terms_days",
            value: "30".into(),
        },
    );
    for (key, value) in [("credit_limit", "1000"), ("active", "yes")] {
        module_message(
            &state,
            ResourceMsg::Draft {
                api: resource.api,
                form: resource.api.to_string(),
                key,
                value: value.into(),
            },
        );
    }
    module_message(&state, ResourceMsg::Create { api: resource.api });
    let sent = server.requests("POST /api/ar/customers");
    assert_eq!(sent.len(), 1, "the create is sent once");
    let body: serde_json::Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["name"], "Ada");
    assert_eq!(
        body["terms_days"], 30,
        "a number field is sent as a JSON number"
    );
}

#[test]
fn issuing_an_invoice_that_is_already_issued_reads_as_issued_not_as_an_error() {
    let server = FakeServer::new();
    let invoice = |status: &str| {
        format!(
            r#"{{"id":"i1","number":"INV-1","status":"{status}","lines":[],"total":{{"amount":"10","currency":"USD"}},"balance":{{"amount":"10","currency":"USD"}}}}"#
        )
    };
    server.routes.borrow_mut().insert(
        "GET /api/ar/invoices/i1".to_string(),
        (200, invoice("draft")),
    );
    server.routes.borrow_mut().insert(
        "POST /api/ar/invoices/i1/issue".to_string(),
        (
            409,
            r#"{"error":"invoice i1 is already issued"}"#.to_string(),
        ),
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    module_message(
        &state,
        ResourceMsg::Open {
            api: "/ar/invoices",
            id: "i1".into(),
        },
    );
    assert!(all_text(&render(&state, "/ar/invoices/i1")).contains("Status: draft"));

    // The first issue went through on the server, so the record now reads as issued.
    server.routes.borrow_mut().insert(
        "GET /api/ar/invoices/i1".to_string(),
        (200, invoice("issued")),
    );
    module_message(
        &state,
        ResourceMsg::Act {
            api: "/ar/invoices",
            id: "i1".into(),
            action: *tpt_app_erp_ar::RESOURCES
                .iter()
                .find(|r| r.api == "/ar/invoices")
                .expect("ar declares invoices")
                .actions
                .iter()
                .find(|a| a.path == "issue")
                .expect("the issue action is declared"),
        },
    );
    let text = all_text(&render(&state, "/ar/invoices/i1"));
    assert!(text.contains("Status: issued"), "{text}");
    assert!(
        !text.contains("already issued"),
        "a repeat issue is not shown as an error: {text}"
    );
    assert_eq!(
        server.requests("POST /api/ar/invoices/i1/issue").len(),
        1,
        "the action is sent once"
    );
}

#[test]
fn a_credit_note_picks_its_invoice_from_a_search_and_stores_only_the_id() {
    use tpt_app_erp_resource::Kind;
    let server = FakeServer::new();
    server.answer(
        "GET /api/ar/invoices?name_contains=in",
        200,
        r#"{"items":[{"id":"i1","code":"INV-7","name":"Ada"}]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/credit-notes")
        .expect("ar declares credit notes");
    let invoice = resource
        .fields
        .iter()
        .find(|f| f.key == "invoice")
        .expect("a credit note names its invoice");
    assert!(
        matches!(
            invoice.kind,
            Kind::Ref {
                path: "/ar/invoices",
                ..
            }
        ),
        "the invoice is a search, not a typed id"
    );
    let form = resource.api.to_string();
    module_message(
        &state,
        ResourceMsg::PickerQuery {
            api: resource.api,
            form: form.clone(),
            key: "invoice",
            value: "in".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::PickerSearch {
            api: resource.api,
            form: form.clone(),
            key: "invoice",
            path: "/ar/invoices",
        },
    );
    let ui = render(&state, resource.routes.new);
    assert!(
        all_text(&ui).contains("Choose INV-7 Ada"),
        "the match is offered"
    );
    assert_accessible(&ui);
    module_message(
        &state,
        ResourceMsg::PickerSelect {
            api: resource.api,
            form: form.clone(),
            key: "invoice",
            list_key: "items",
            index: 0,
        },
    );
    assert!(
        all_text(&render(&state, resource.routes.new)).contains("Against invoice id: INV-7 Ada"),
        "the chosen invoice is shown"
    );
}

#[test]
fn use_the_servers_version_replaces_the_edits_and_the_next_save_carries_the_new_version() {
    let server = FakeServer::new();
    server
        .etags
        .borrow_mut()
        .insert("GET /api/ar/customers/c9".to_string(), "\"v3\"".to_string());
    server.routes.borrow_mut().insert(
        "GET /api/ar/customers/c9".to_string(),
        (
            200,
            r#"{"id":"c9","name":"Ada","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#
                .to_string(),
        ),
    );
    server.routes.borrow_mut().insert(
        "PUT /api/ar/customers/c9".to_string(),
        (412, r#"{"error":"changed"}"#.to_string()),
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "c9".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: "/ar/customers#c9".into(),
            key: "name",
            value: "Grace".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::Save {
            api: resource.api,
            id: "c9".into(),
        },
    );
    assert!(all_text(&render(&state, "/ar/customers/c9"))
        .contains(tpt_app_erp_core::kit::conflict::CONFLICT_MESSAGE));

    // Someone else saved the record: the server now has version v4 with another name.
    server
        .etags
        .borrow_mut()
        .insert("GET /api/ar/customers/c9".to_string(), "\"v4\"".to_string());
    server.routes.borrow_mut().insert(
        "GET /api/ar/customers/c9".to_string(),
        (
            200,
            r#"{"id":"c9","name":"Ada Server","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#
                .to_string(),
        ),
    );
    server.routes.borrow_mut().insert(
        "PUT /api/ar/customers/c9".to_string(),
        (
            200,
            r#"{"id":"c9","name":"Ada Server","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#
                .to_string(),
        ),
    );
    module_message(
        &state,
        ResourceMsg::UseServer {
            api: resource.api,
            id: "c9".into(),
        },
    );
    assert!(
        !all_text(&render(&state, "/ar/customers/c9"))
            .contains(tpt_app_erp_core::kit::conflict::CONFLICT_MESSAGE),
        "taking the server's version answers the conflict"
    );

    module_message(
        &state,
        ResourceMsg::Save {
            api: resource.api,
            id: "c9".into(),
        },
    );
    let sent = server.requests("PUT /api/ar/customers/c9");
    let last = sent.last().expect("a save was sent");
    assert_eq!(
        last.if_match.as_deref(),
        Some("\"v4\""),
        "the next save carries the new version"
    );
    let body = last.body.clone().unwrap_or_default();
    assert!(
        body.contains("Ada Server") && !body.contains("Grace"),
        "the server's values are saved, not the replaced edit: {body}"
    );
}

#[test]
fn a_customer_record_links_to_its_statement_only_for_roles_that_may_open_it() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/ar/customers/c1",
        200,
        r#"{"id":"c1","name":"Ada Ltd","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#,
    );
    let statement_href = "/ar/customers/c1/statement";

    let billing = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    module_message(
        &billing,
        ResourceMsg::Open {
            api: "/ar/customers",
            id: "c1".into(),
        },
    );
    let record = render(&billing, "/ar/customers/c1");
    assert!(all_text(&record).contains("Name: Ada Ltd"), "record loaded");
    assert!(
        has_link(&record, statement_href),
        "a biller sees the statement link"
    );

    let rental = signed_in(
        &server,
        r#"{"sub":"r","tenant":"acme","roles":["rental_manager"]}"#,
    );
    module_message(
        &rental,
        ResourceMsg::Open {
            api: "/ar/customers",
            id: "c1".into(),
        },
    );
    let record = render(&rental, "/ar/customers/c1");
    assert!(all_text(&record).contains("Name: Ada Ltd"), "record loaded");
    assert!(
        !has_link(&record, statement_href),
        "a role outside the statement's roles sees no link"
    );

    let related = tpt_app_erp_resource::RELATED_RECORD_SCREENS
        .iter()
        .find(|screen| screen.route == "/ar/customers/:id/statement")
        .expect("the statement is declared as a related screen");
    assert_eq!(
        related.roles,
        tpt_app_erp_ar::ageing::AGEING_ROLES,
        "the link's roles match the statement screen's roles"
    );
}

#[test]
fn a_save_sends_the_version_the_record_was_read_with_and_shows_a_stale_refusal() {
    let server = FakeServer::new();
    server
        .etags
        .borrow_mut()
        .insert("GET /api/ar/customers/c9".to_string(), "\"v3\"".to_string());
    server.routes.borrow_mut().insert(
        "GET /api/ar/customers/c9".to_string(),
        (
            200,
            r#"{"id":"c9","name":"Ada","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#
                .to_string(),
        ),
    );
    server.routes.borrow_mut().insert(
        "PUT /api/ar/customers/c9".to_string(),
        (412, r#"{"error":"changed"}"#.to_string()),
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "c9".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: "/ar/customers#c9".into(),
            key: "name",
            value: "Grace".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::Save {
            api: resource.api,
            id: "c9".into(),
        },
    );
    let sent = server.requests("PUT /api/ar/customers/c9");
    assert_eq!(sent.len(), 1, "the save is sent once");
    assert_eq!(
        sent[0].if_match.as_deref(),
        Some("\"v3\""),
        "the save carries the version it was read with"
    );
    let text = all_text(&render(&state, "/ar/customers/c9"));
    assert!(
        text.contains(tpt_app_erp_core::kit::conflict::CONFLICT_MESSAGE),
        "a stale save shows the conflict to the user: {text}"
    );
    assert!(
        text.contains("Reload the record"),
        "the conflict offers a reload"
    );
}

#[test]
fn a_reload_after_a_conflict_keeps_the_edits_and_the_next_save_carries_the_new_version() {
    let server = FakeServer::new();
    server
        .etags
        .borrow_mut()
        .insert("GET /api/ar/customers/c9".to_string(), "\"v3\"".to_string());
    let record = r#"{"id":"c9","name":"Ada","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#;
    server.answer("GET /api/ar/customers/c9", 200, record);
    server.answer("PUT /api/ar/customers/c9", 412, r#"{"error":"changed"}"#);
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    let save = || ResourceMsg::Save {
        api: resource.api,
        id: "c9".into(),
    };
    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "c9".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: "/ar/customers#c9".into(),
            key: "name",
            value: "Grace".into(),
        },
    );
    module_message(&state, save());
    assert!(all_text(&render(&state, "/ar/customers/c9"))
        .contains(tpt_app_erp_core::kit::conflict::CONFLICT_MESSAGE));

    // The server moves on to a newer version; the user reloads and saves again.
    server
        .etags
        .borrow_mut()
        .insert("GET /api/ar/customers/c9".to_string(), "\"v4\"".to_string());
    server.answer(
        "GET /api/ar/customers/c9",
        200,
        r#"{"id":"c9","name":"Ada Lovelace","terms_days":30,"credit_limit":{"amount":"1000","currency":"USD"},"active":true}"#,
    );
    module_message(
        &state,
        ResourceMsg::Reload {
            api: resource.api,
            id: "c9".into(),
        },
    );
    let after_reload = all_text(&render(&state, "/ar/customers/c9"));
    assert!(!after_reload.contains(tpt_app_erp_core::kit::conflict::CONFLICT_MESSAGE));
    assert!(
        after_reload.contains("Ada Lovelace"),
        "the server's current values are shown"
    );

    server.answer("PUT /api/ar/customers/c9", 200, record);
    module_message(&state, save());
    let sent = server.requests("PUT /api/ar/customers/c9");
    assert_eq!(sent.len(), 2, "the save is sent again after the reload");
    assert_eq!(
        sent[1].if_match.as_deref(),
        Some("\"v4\""),
        "the new version is sent"
    );
    let body: serde_json::Value = serde_json::from_str(sent[1].body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body["name"], "Grace",
        "the user's edit was kept through the reload"
    );
}

#[test]
fn a_bad_field_shows_its_message_by_the_field_and_clears_when_fixed() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    let draft = |key: &'static str, value: &str| {
        module_message(
            &state,
            ResourceMsg::Draft {
                api: resource.api,
                form: resource.api.to_string(),
                key,
                value: value.into(),
            },
        );
    };
    // A required field is not reported while the form is being filled in.
    let blank = render(&state, resource.routes.new);
    assert!(!all_text(&blank).contains("Name is required."));
    draft("terms_days", "abc");
    let bad = render(&state, resource.routes.new);
    assert!(
        all_text(&bad).contains("Terms days must be a whole number."),
        "the bad value is named by its field: {}",
        all_text(&bad)
    );
    assert_accessible(&bad);
    // Submitting with the name still blank refuses, and reports the blank field too.
    module_message(&state, ResourceMsg::Create { api: resource.api });
    assert!(server.requests("POST /api/ar/customers").is_empty());
    assert!(all_text(&render(&state, resource.routes.new)).contains("Name is required."));
    // Fixing the value removes its message.
    draft("terms_days", "30");
    assert!(!all_text(&render(&state, resource.routes.new)).contains("must be a whole number"));
}

#[test]
fn a_list_builds_its_filters_from_the_openapi_document_and_sends_the_ones_set() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/ar/customers/openapi.json",
        200,
        r#"{"paths":{"/ar/customers":{"get":{"parameters":[
            {"name":"status","in":"query","required":false,"schema":{"type":"string","enum":["open","closed"]}},
            {"name":"name_contains","in":"query","required":false,"schema":{"type":"string"}},
            {"name":"page","in":"query","required":false,"schema":{"type":"integer"}}
        ]}}}}"#,
    );
    server.answer(
        "GET /api/ar/customers?page=1&per_page=50",
        200,
        r#"{"items":[]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    module_message(&state, ResourceMsg::Load { api: resource.api });
    let ui = render(&state, resource.routes.list);
    let text = all_text(&ui);
    assert!(has_label(&ui, "status"), "the choice filter is shown");
    assert!(has_label(&ui, "name_contains"), "the text filter is shown");
    assert!(!has_label(&ui, "page"), "paging is not a filter");
    assert!(
        text.contains("Apply filters"),
        "the filters are applied with a button: {text}"
    );
    assert_accessible(&ui);
    module_message(
        &state,
        ResourceMsg::Filter {
            api: resource.api,
            name: "status".into(),
            value: "open".into(),
        },
    );
    module_message(&state, ResourceMsg::Load { api: resource.api });
    assert_eq!(
        server
            .requests("GET /api/ar/customers?page=1&per_page=50&status=open")
            .len(),
        1,
        "the set filter is sent and the blank one is not"
    );
}

#[test]
fn a_reference_is_chosen_from_a_search_and_only_its_id_is_sent() {
    use tpt_app_erp_resource::Kind;
    let server = FakeServer::new();
    server.answer(
        "GET /api/ar/customers?name_contains=ac",
        200,
        r#"{"items":[{"id":"c9","code":"C9","name":"Acme"},{"id":"c10","code":"C10","name":"Acorn"}]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/invoices")
        .expect("ar declares invoices");
    let form = resource.api.to_string();
    let customer = resource
        .fields
        .iter()
        .find(|f| f.key == "customer")
        .expect("invoices has a customer");
    assert!(matches!(customer.kind, Kind::Ref { .. }));
    module_message(
        &state,
        ResourceMsg::PickerQuery {
            api: resource.api,
            form: form.clone(),
            key: "customer",
            value: "ac".into(),
        },
    );
    module_message(
        &state,
        ResourceMsg::PickerSearch {
            api: resource.api,
            form: form.clone(),
            key: "customer",
            path: "/ar/customers",
        },
    );
    let ui = render(&state, resource.routes.new);
    assert!(
        all_text(&ui).contains("Choose C9 Acme"),
        "the match is offered"
    );
    assert_accessible(&ui);
    module_message(
        &state,
        ResourceMsg::PickerSelect {
            api: resource.api,
            form: form.clone(),
            key: "customer",
            list_key: "items",
            index: 0,
        },
    );
    assert!(
        all_text(&render(&state, resource.routes.new)).contains("Customer id: C9 Acme"),
        "the chosen label is shown"
    );
    // The rest of a valid invoice: a date and one line.
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: form.clone(),
            key: "date",
            value: "2026-12-12".into(),
        },
    );
    let (lines_key, columns) = resource
        .fields
        .iter()
        .find_map(|f| match f.kind {
            Kind::Lines(columns) => Some((f.key, columns)),
            _ => None,
        })
        .expect("invoices has a line list");
    module_message(
        &state,
        ResourceMsg::LineAdd {
            api: resource.api,
            form: form.clone(),
            key: lines_key,
        },
    );
    for column in columns {
        let value = match column.key {
            "description" => "Consulting",
            "qty" => "1",
            "unit_price" => "10.00",
            _ => "T",
        };
        module_message(
            &state,
            ResourceMsg::LineEdit {
                api: resource.api,
                form: form.clone(),
                key: lines_key,
                row: 0,
                column: column.key,
                value: value.into(),
            },
        );
    }
    module_message(&state, ResourceMsg::Create { api: resource.api });
    let sent = server.requests("POST /api/ar/invoices");
    assert_eq!(sent.len(), 1, "the invoice is sent once");
    let body: serde_json::Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["customer"], "c9", "only the chosen id is sent");
}

#[test]
fn a_record_offers_only_the_actions_that_apply_to_its_status() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/ap/bills/b1",
        200,
        r#"{"id":"b1","status":"draft","vendor":"v1","vendor_ref":"x","date":"2026-12-01"}"#,
    );
    server.answer(
        "GET /api/ap/bills/b2",
        200,
        r#"{"id":"b2","status":"pending_approval","vendor":"v1","vendor_ref":"y","date":"2026-12-01"}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"a","tenant":"acme","roles":["ap_clerk","approver"]}"#,
    );
    let resource = tpt_app_erp_ap::RESOURCES
        .iter()
        .find(|r| r.api == "/ap/bills")
        .expect("ap declares bills");
    let detail = |id: &str| resource.routes.detail.replace(":id", id);

    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "b1".into(),
        },
    );
    let draft = all_text(&render(&state, &detail("b1")));
    assert!(
        draft.contains("Status: draft"),
        "the state is named: {draft}"
    );
    assert!(
        draft.contains("Submit for approval"),
        "a draft can be submitted"
    );
    assert!(!draft.contains("Approve"), "a draft cannot be approved yet");
    assert!(!draft.contains("Reject"), "a draft cannot be rejected yet");

    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "b2".into(),
        },
    );
    let pending = all_text(&render(&state, &detail("b2")));
    assert!(pending.contains("Status: pending_approval"));
    assert!(
        !pending.contains("Submit for approval"),
        "a pending bill is not submitted again"
    );
    assert!(pending.contains("Approve") && pending.contains("Reject"));
}

#[test]
fn a_return_offers_only_the_steps_its_state_allows() {
    let server = FakeServer::new();
    for (id, status) in [
        ("r1", "Requested"),
        ("r2", "Authorized"),
        ("r3", "Received"),
        ("r4", "Refunded"),
    ] {
        server.answer(
            &format!("GET /api/oms/returns/{id}"),
            200,
            &format!(
                r#"{{"id":"{id}","order":"o1","status":"{status}","lines":[],"refund_total":{{"amount":"10.00","currency":"USD"}}}}"#
            ),
        );
    }
    let state = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["staff"]}"#);
    let resource = tpt_app_erp_oms::RESOURCES
        .iter()
        .find(|r| r.api == "/oms/returns")
        .expect("oms declares returns");
    let detail = |id: &str| resource.routes.detail.replace(":id", id);
    let page_for = |id: &str| {
        module_message(
            &state,
            ResourceMsg::Open {
                api: resource.api,
                id: id.into(),
            },
        );
        let tree = render(&state, &detail(id));
        assert_accessible(&tree);
        all_text(&tree)
    };

    let requested = page_for("r1");
    assert!(requested.contains("Status: Requested"), "{requested}");
    assert!(
        requested.contains("Authorise"),
        "a requested return can be authorised"
    );
    assert!(
        requested.contains("Reject"),
        "a requested return can be rejected"
    );
    assert!(
        !requested.contains("Record received"),
        "nothing is received before it is authorised"
    );
    assert!(
        !requested.contains("Issue refund"),
        "nothing is refunded before it is received"
    );

    let authorized = page_for("r2");
    assert!(authorized.contains("Record received"));
    assert!(
        !authorized.contains("Authorise"),
        "an authorised return is not authorised again"
    );
    assert!(
        !authorized.contains("Reject"),
        "an authorised return cannot be rejected"
    );

    let received = page_for("r3");
    assert!(
        received.contains("Issue refund"),
        "a received return can be refunded"
    );
    assert!(!received.contains("Record received"));

    let refunded = page_for("r4");
    assert!(refunded.contains("Status: Refunded"));
    for step in ["Authorise", "Reject", "Record received", "Issue refund"] {
        assert!(
            !refunded.contains(step),
            "a refunded return offers no {step}"
        );
    }
}

#[test]
fn a_shipped_order_offers_a_return_and_a_cart_does_not() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/oms/orders/o1",
        200,
        r#"{"id":"o1","customer":"c1","status":"Shipped","lines":[],"total":{"amount":"30","currency":"USD"}}"#,
    );
    server.answer(
        "GET /api/oms/orders/o2",
        200,
        r#"{"id":"o2","customer":"c1","status":"Cart","lines":[],"total":{"amount":"0","currency":"USD"}}"#,
    );
    let state = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["staff"]}"#);
    let resource = tpt_app_erp_oms::RESOURCES
        .iter()
        .find(|r| r.api == "/oms/orders")
        .expect("oms declares orders");
    let detail = |id: &str| resource.routes.detail.replace(":id", id);
    let page_for = |id: &str| {
        module_message(
            &state,
            ResourceMsg::Open {
                api: resource.api,
                id: id.into(),
            },
        );
        all_text(&render(&state, &detail(id)))
    };

    let shipped = page_for("o1");
    assert!(shipped.contains("Status: Shipped"), "{shipped}");
    assert!(
        shipped.contains("Request return"),
        "a shipped order can take a return"
    );

    let cart = page_for("o2");
    assert!(cart.contains("Status: Cart"), "{cart}");
    assert!(
        !cart.contains("Request return"),
        "a cart cannot take a return"
    );
}

#[test]
fn a_backorder_fulfilment_is_posted_with_its_lines_and_offered_to_staff_only() {
    use tpt_app_erp_resource::Kind;
    let server = FakeServer::new();
    let staff = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["staff"]}"#);
    let resource = tpt_app_erp_oms::RESOURCES
        .iter()
        .find(|r| r.api == "/oms/backorders/fulfill")
        .expect("oms declares backorder fulfilment");
    assert!(!resource.has_list(), "the server has no backorder list");
    assert_eq!(resource.write, &["staff", "admin"], "only staff may fulfil");
    let (key, columns) = resource
        .fields
        .iter()
        .find_map(|f| match f.kind {
            Kind::Lines(columns) => Some((f.key, columns)),
            _ => None,
        })
        .expect("the fulfilment form has a line list");
    let form = resource.api.to_string();
    module_message(
        &staff,
        ResourceMsg::LineAdd {
            api: resource.api,
            form: form.clone(),
            key,
        },
    );
    for (column, value) in [("sku", "SKU-7"), ("qty", "2")] {
        module_message(
            &staff,
            ResourceMsg::LineEdit {
                api: resource.api,
                form: form.clone(),
                key,
                row: 0,
                column: columns.iter().find(|c| c.key == column).unwrap().key,
                value: value.into(),
            },
        );
    }
    module_message(&staff, ResourceMsg::Create { api: resource.api });
    let sent = server.requests("POST /api/oms/backorders/fulfill");
    assert_eq!(sent.len(), 1, "the fulfilment is sent once");
    let body: serde_json::Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["lines"][0]["sku"], "SKU-7");
    assert_eq!(
        body["lines"][0]["qty"], 2,
        "a number field is sent as a JSON number"
    );
}

#[test]
fn the_ageing_report_shows_each_customer_by_bucket_and_the_totals() {
    use tpt_app_erp_ar::ageing::AgeingMsg;
    let server = FakeServer::new();
    let buckets = |current: &str, overdue: &str| {
        format!(
            r#"[{{"label":"current","amount":{{"amount":"{current}","currency":"USD"}}}},{{"label":"1-30","amount":{{"amount":"{overdue}","currency":"USD"}}}},{{"label":"31-60","amount":{{"amount":"0","currency":"USD"}}}},{{"label":"61-90","amount":{{"amount":"0","currency":"USD"}}}},{{"label":"90+","amount":{{"amount":"0","currency":"USD"}}}}]"#
        )
    };
    server.answer(
        "GET /api/ar/ageing",
        200,
        &format!(
            r#"{{"as_of":"2026-12-14","buckets":{},"total":{{"amount":"75","currency":"USD"}},"customers":[{{"customer":"c1","name":"Ada Ltd","buckets":{},"total":{{"amount":"75","currency":"USD"}}}}]}}"#,
            buckets("50", "25"),
            buckets("50", "25"),
        ),
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    apply(&state, &modules(), Msg::Module(Rc::new(AgeingMsg::Load)));
    let text = all_text(&render(&state, "/ar/ageing"));
    assert!(text.contains("As of 2026-12-14"), "{text}");
    assert!(
        text.contains("Total open: 75.00 USD"),
        "the overall total is shown: {text}"
    );
    assert!(!text.contains("Nothing is open"));
    assert_accessible(&render(&state, "/ar/ageing"));

    server.answer(
        "GET /api/ar/ageing",
        200,
        &format!(
            r#"{{"as_of":"2026-12-14","buckets":{},"total":{{"amount":"0","currency":"USD"}},"customers":[]}}"#,
            buckets("0", "0"),
        ),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(AgeingMsg::Load)));
    let empty = all_text(&render(&state, "/ar/ageing"));
    assert!(empty.contains("Nothing is open"), "{empty}");
}

#[test]
fn a_customers_statement_lists_its_invoices_and_credit_notes_and_what_it_owes() {
    use tpt_app_erp_ar::statement::StatementMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/ar/customers/c1/statement",
        200,
        r#"{"customer":{"id":"c1","name":"Ada Ltd"},
            "invoices":[{"number":"INV-0007","date":"2026-11-01","due":"2026-12-01","status":"issued",
                         "total":{"amount":"120","currency":"USD"},"balance":{"amount":"40.5","currency":"USD"}}],
            "credit_notes":[{"number":"CN-0002","date":"2026-11-20","total":{"amount":"10","currency":"USD"}}],
            "balance":{"amount":"40.5","currency":"USD"}}"#,
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["viewer"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(StatementMsg::Load("c1".into()))),
    );
    let text = all_text(&render(&state, "/ar/customers/c1/statement"));
    assert!(text.contains("Ada Ltd"), "{text}");
    assert!(text.contains("Balance owed: 40.50 USD"), "{text}");
    assert!(text.contains("Credit notes"), "{text}");
    assert_accessible(&render(&state, "/ar/customers/c1/statement"));
    assert_eq!(
        server.requests("GET /api/ar/customers/c1/statement").len(),
        1
    );

    server.answer(
        "GET /api/ar/customers/c2/statement",
        200,
        r#"{"customer":{"id":"c2","name":"Bo Co"},"invoices":[],"credit_notes":[],"balance":{"amount":"0","currency":"USD"}}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(StatementMsg::Load("c2".into()))),
    );
    let other = all_text(&render(&state, "/ar/customers/c1/statement"));
    assert!(
        !other.contains("Bo Co"),
        "another customer's statement is not shown: {other}"
    );
    let empty = all_text(&render(&state, "/ar/customers/c2/statement"));
    assert!(
        empty.contains("Bo Co") && empty.contains("No invoices"),
        "{empty}"
    );
}

#[test]
fn the_payables_ageing_shows_each_vendor_by_bucket_and_the_totals() {
    use tpt_app_erp_ap::ageing::AgeingMsg;
    let server = FakeServer::new();
    let buckets = |current: &str, overdue: &str| {
        format!(
            r#"[{{"label":"current","amount":{{"amount":"{current}","currency":"USD"}}}},{{"label":"1-30","amount":{{"amount":"{overdue}","currency":"USD"}}}},{{"label":"31-60","amount":{{"amount":"0","currency":"USD"}}}},{{"label":"61-90","amount":{{"amount":"0","currency":"USD"}}}},{{"label":"90+","amount":{{"amount":"0","currency":"USD"}}}}]"#
        )
    };
    server.answer(
        "GET /api/ap/ageing",
        200,
        &format!(
            r#"{{"as_of":"2026-12-14","buckets":{},"total":{{"amount":"75","currency":"USD"}},"vendors":[{{"vendor":"v1","name":"Acme Supply","buckets":{},"total":{{"amount":"75","currency":"USD"}}}}]}}"#,
            buckets("50", "25"),
            buckets("50", "25"),
        ),
    );
    let state = signed_in(
        &server,
        r#"{"sub":"c","tenant":"acme","roles":["ap_clerk"]}"#,
    );
    apply(&state, &modules(), Msg::Module(Rc::new(AgeingMsg::Load)));
    let text = all_text(&render(&state, "/ap/ageing"));
    assert!(text.contains("As of 2026-12-14"), "{text}");
    assert!(
        text.contains("Total open: 75.00 USD"),
        "the overall total is shown: {text}"
    );
    assert!(!text.contains("Nothing is open"));
    assert_accessible(&render(&state, "/ap/ageing"));

    server.answer(
        "GET /api/ap/ageing",
        200,
        &format!(
            r#"{{"as_of":"2026-12-14","buckets":{},"total":{{"amount":"0","currency":"USD"}},"vendors":[]}}"#,
            buckets("0", "0"),
        ),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(AgeingMsg::Load)));
    let empty = all_text(&render(&state, "/ap/ageing"));
    assert!(empty.contains("Nothing is open"), "{empty}");
}

#[test]
fn the_subscription_metrics_show_mrr_the_active_count_and_churn() {
    use tpt_app_erp_subs::metrics::MetricsMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/subs/metrics",
        200,
        r#"{"mrr":{"amount":"120","currency":"USD"},"churn":"0.25","active":4}"#,
    );
    let state = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["viewer"]}"#);
    apply(&state, &modules(), Msg::Module(Rc::new(MetricsMsg::Load)));
    let text = all_text(&render(&state, "/subs/metrics"));
    assert!(
        text.contains("Monthly recurring revenue: 120.00 USD"),
        "{text}"
    );
    assert!(text.contains("Active subscriptions: 4"), "{text}");
    assert!(
        text.contains("Churn: 25.0% of subscriptions cancelled."),
        "{text}"
    );
    assert_accessible(&render(&state, "/subs/metrics"));
    assert_eq!(server.requests("GET /api/subs/metrics").len(), 1);
}

#[test]
fn a_sales_manager_reads_the_pipeline_by_stage_and_the_forecast() {
    use tpt_app_erp_crm::pipeline::PipelineMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/crm/pipeline",
        200,
        r#"{"stages":[{"name":"Prospecting","count":2,"amount":{"amount":"300","currency":"USD"}},
            {"name":"Won","count":1,"amount":{"amount":"50","currency":"USD"}}]}"#,
    );
    server.answer(
        "GET /api/crm/forecast",
        200,
        r#"{"forecast":{"amount":"120","currency":"USD"},"open_amount":{"amount":"400","currency":"USD"},"open_deals":3}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"m","tenant":"acme","roles":["sales_manager"]}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(PipelineMsg::LoadStages)),
    );
    let pipeline = render(&state, "/crm/pipeline");
    let rows: Vec<String> = grid_rows(&pipeline)
        .iter()
        .map(|row| row.join(" "))
        .collect();
    assert!(
        rows.contains(&"Prospecting 2 300.00 USD".to_string()),
        "{rows:?}"
    );
    assert!(rows.contains(&"Won 1 50.00 USD".to_string()), "{rows:?}");
    assert_accessible(&pipeline);

    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(PipelineMsg::LoadForecast)),
    );
    let forecast = all_text(&render(&state, "/crm/forecast"));
    assert!(
        forecast.contains("Weighted forecast: 120.00 USD"),
        "{forecast}"
    );
    assert!(forecast.contains("Open amount: 400.00 USD"), "{forecast}");
    assert!(forecast.contains("Open deals: 3"), "{forecast}");
    assert_accessible(&render(&state, "/crm/forecast"));
}

#[test]
fn a_pipeline_with_no_deals_says_so() {
    use tpt_app_erp_crm::pipeline::PipelineMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/crm/pipeline",
        200,
        r#"{"stages":[{"name":"Prospecting","count":0,"amount":{"amount":"0","currency":"USD"}}]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"m","tenant":"acme","roles":["admin"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(PipelineMsg::LoadStages)),
    );
    assert!(all_text(&render(&state, "/crm/pipeline")).contains("No deals in the pipeline."));
}

#[test]
fn a_rep_is_refused_the_pipeline_and_the_forecast_and_sends_nothing() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"r","tenant":"acme","roles":["rep"]}"#);
    for path in ["/crm/pipeline", "/crm/forecast"] {
        let refused = all_text(&render(&state, path));
        assert!(refused.contains("Not allowed"), "{path}: {refused}");
    }
    assert!(server.requests("GET /api/crm/pipeline").is_empty());
    assert!(server.requests("GET /api/crm/forecast").is_empty());
}

#[test]
fn a_dispatcher_scores_a_stop_and_sees_the_reply() {
    use tpt_app_erp_tms::scorer::ScorerMsg;
    let server = FakeServer::new();
    server.answer(
        "POST /api/tms/dispatch/score",
        200,
        r#"{"stop":"s1","score":42,"plugin_loaded":true}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dispatcher"]}"#,
    );
    for msg in [
        ScorerMsg::Stop("s1".into()),
        ScorerMsg::Weight("10".into()),
        ScorerMsg::Submit,
    ] {
        apply(&state, &modules(), Msg::Module(Rc::new(msg)));
    }
    let text = all_text(&render(&state, "/tms/score"));
    assert!(text.contains("Stop s1 scores 42."), "{text}");
    assert_accessible(&render(&state, "/tms/score"));
    let sent = server.requests("POST /api/tms/dispatch/score");
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().expect("a body")).unwrap();
    assert_eq!(body["stop"], "s1");
    assert_eq!(body["weight"], 10, "the weight is sent as a whole number");
}

#[test]
fn a_missing_dispatch_plugin_shows_the_servers_message() {
    use tpt_app_erp_tms::scorer::ScorerMsg;
    let server = FakeServer::new();
    server.answer(
        "POST /api/tms/dispatch/score",
        503,
        r#"{"error":"no dispatch plugin loaded"}"#,
    );
    let state = signed_in(&server, r#"{"sub":"d","tenant":"acme","roles":["admin"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(ScorerMsg::Stop("s1".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(ScorerMsg::Weight("10".into()))),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(ScorerMsg::Submit)));
    let text = all_text(&render(&state, "/tms/score"));
    assert!(text.contains("no dispatch plugin loaded"), "{text}");
}

#[test]
fn a_weight_that_is_not_a_whole_number_is_refused_without_a_request() {
    use tpt_app_erp_tms::scorer::ScorerMsg;
    let server = FakeServer::new();
    let state = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dispatcher"]}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(ScorerMsg::Stop("s1".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(ScorerMsg::Weight("ten".into()))),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(ScorerMsg::Submit)));
    let text = all_text(&render(&state, "/tms/score"));
    assert!(text.contains("Weight must be a whole number."), "{text}");
    assert!(server.requests("POST /api/tms/dispatch/score").is_empty());
}

#[test]
fn a_viewer_is_refused_the_stop_scorer() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    let refused = all_text(&render(&state, "/tms/score"));
    assert!(refused.contains("Not allowed"), "{refused}");
}

#[test]
fn the_arrears_list_the_leases_and_what_each_owes() {
    use tpt_app_erp_re::arrears::ArrearsMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/re/arrears",
        200,
        r#"{"arrears":[{"lease":"l1","balance":{"amount":"120","currency":"USD"}},
            {"lease":"l2","balance":{"amount":"5.5","currency":"USD"}}]}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"p","tenant":"acme","roles":["property_manager"]}"#,
    );
    apply(&state, &modules(), Msg::Module(Rc::new(ArrearsMsg::Load)));
    let screen = render(&state, "/re/arrears");
    let text = all_text(&screen);
    assert!(text.contains("2 leases are in arrears."), "{text}");
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(rows.contains(&"l1 120.00 USD".to_string()), "{rows:?}");
    assert!(rows.contains(&"l2 5.50 USD".to_string()), "{rows:?}");
    assert_accessible(&screen);
}

#[test]
fn an_empty_arrears_list_says_no_lease_is_in_arrears() {
    use tpt_app_erp_re::arrears::ArrearsMsg;
    let server = FakeServer::new();
    server.answer("GET /api/re/arrears", 200, r#"{"arrears":[]}"#);
    let state = signed_in(
        &server,
        r#"{"sub":"b","tenant":"acme","roles":["bookkeeper"]}"#,
    );
    apply(&state, &modules(), Msg::Module(Rc::new(ArrearsMsg::Load)));
    assert!(all_text(&render(&state, "/re/arrears")).contains("No leases are in arrears."));
}

#[test]
fn a_tenant_is_refused_the_arrears_and_sends_nothing() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"t","tenant":"acme","roles":["tenant"]}"#);
    let refused = all_text(&render(&state, "/re/arrears"));
    assert!(refused.contains("Not allowed"), "{refused}");
    assert!(server.requests("GET /api/re/arrears").is_empty());
}

#[test]
fn a_planner_reads_the_maintenance_backlog_by_priority_and_order() {
    use tpt_app_erp_cmms::backlog::BacklogMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/cmms/backlog",
        200,
        r#"{"total":3,"by_priority":{"high":1,"normal":2},"work_orders":["w1","w2","w3"]}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"p","tenant":"acme","roles":["planner"]}"#,
    );
    apply(&state, &modules(), Msg::Module(Rc::new(BacklogMsg::Load)));
    let screen = render(&state, "/cmms/backlog");
    assert!(
        all_text(&screen).contains("3 open work orders."),
        "{}",
        all_text(&screen)
    );
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(rows.contains(&"high 1".to_string()), "{rows:?}");
    assert!(rows.contains(&"normal 2".to_string()), "{rows:?}");
    assert!(rows.contains(&"w2".to_string()), "{rows:?}");
    assert_accessible(&screen);
}

#[test]
fn an_empty_backlog_says_so_and_a_viewer_is_refused() {
    use tpt_app_erp_cmms::backlog::BacklogMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/cmms/backlog",
        200,
        r#"{"total":0,"by_priority":{},"work_orders":[]}"#,
    );
    let planner = signed_in(
        &server,
        r#"{"sub":"p","tenant":"acme","roles":["planner"]}"#,
    );
    apply(&planner, &modules(), Msg::Module(Rc::new(BacklogMsg::Load)));
    assert!(all_text(&render(&planner, "/cmms/backlog")).contains("No open work orders."));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    let refused = all_text(&render(&viewer, "/cmms/backlog"));
    assert!(refused.contains("Not allowed"), "{refused}");
}

#[test]
fn the_availability_view_lists_each_batch_for_the_typed_date() {
    use tpt_app_erp_nurs::availability::AvailabilityMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/nurs/availability?from=2026-12-15",
        200,
        r#"{"availability":[{"batch":"b1","variety":"Lavender","ready_on":"2026-12-10","available":40}]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"g","tenant":"acme","roles":["grower"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::From("2026-12-15".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::Load)),
    );
    let screen = render(&state, "/nurs/availability");
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(
        rows.contains(&"b1 Lavender 2026-12-10 40".to_string()),
        "{rows:?}"
    );
    assert_accessible(&screen);
    assert_eq!(
        server
            .requests("GET /api/nurs/availability?from=2026-12-15")
            .len(),
        1
    );
}

#[test]
fn a_bad_availability_date_is_refused_without_a_request_and_a_role_outside_the_list_is_refused() {
    use tpt_app_erp_nurs::availability::AvailabilityMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/nurs/availability?from=15/12/2026",
        200,
        r#"{"availability":[]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::From("15/12/2026".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::Load)),
    );
    assert!(
        all_text(&render(&state, "/nurs/availability")).contains("Enter the date as YYYY-MM-DD.")
    );
    assert!(server
        .requests("GET /api/nurs/availability?from=15/12/2026")
        .is_empty());

    let outsider = signed_in(&server, r#"{"sub":"x","tenant":"acme","roles":["buyer"]}"#);
    let refused = all_text(&render(&outsider, "/nurs/availability"));
    assert!(refused.contains("Not allowed"), "{refused}");
}

#[test]
fn the_scrap_stock_lists_each_material_and_says_when_there_is_none() {
    use tpt_app_erp_scrap::stock::StockMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/scrap/stock",
        200,
        r#"{"stock":[{"material":"Copper","kilograms":"120.5","cost":{"amount":"300","currency":"USD"}}]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    apply(&state, &modules(), Msg::Module(Rc::new(StockMsg::Load)));
    let screen = render(&state, "/scrap/stock");
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(
        rows.contains(&"Copper 120.5 300.00 USD".to_string()),
        "{rows:?}"
    );
    assert_accessible(&screen);

    server.answer("GET /api/scrap/stock", 200, r#"{"stock":[]}"#);
    apply(&state, &modules(), Msg::Module(Rc::new(StockMsg::Load)));
    assert!(all_text(&render(&state, "/scrap/stock")).contains("No stock held."));

    let outsider = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    let refused = all_text(&render(&outsider, "/scrap/stock"));
    assert!(refused.contains("Not allowed"), "{refused}");
}

#[test]
fn the_lot_trace_lists_its_inspections_and_nonconformances_and_says_when_nothing_is_recorded() {
    use tpt_app_erp_qms::trace::TraceMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/qms/trace?lot=LOT-1",
        200,
        r#"{"subject":"LOT-1",
            "inspections":[{"id":"i1","status":"completed","outcome":"pass","inspector":"Ana","created_at":"2026-12-01T09:00:00Z"}],
            "nonconformances":[{"id":"n1","source":"inspection","severity":"major","status":"open","description":"Dent","raised_by":"Ana","created_at":"2026-12-02T09:00:00Z"}]}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"a","tenant":"acme","roles":["auditor"]}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(TraceMsg::Lot("LOT-1".into()))),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(TraceMsg::Load)));
    let screen = render(&state, "/qms/trace");
    let text = all_text(&screen);
    assert!(
        text.contains("LOT-1: 1 inspections, 1 non-conformances."),
        "{text}"
    );
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(
        rows.contains(&"n1 inspection major open Dent Ana 2026-12-02T09:00:00Z".to_string()),
        "{rows:?}"
    );
    assert_accessible(&screen);

    server.answer(
        "GET /api/qms/trace?lot=LOT-9",
        404,
        r#"{"error":"nothing is recorded against this subject"}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(TraceMsg::Lot("LOT-9".into()))),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(TraceMsg::Load)));
    assert!(all_text(&render(&state, "/qms/trace")).contains("That item was not found."));

    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(TraceMsg::Lot("  ".into()))),
    );
    apply(&state, &modules(), Msg::Module(Rc::new(TraceMsg::Load)));
    assert!(all_text(&render(&state, "/qms/trace")).contains("Enter the lot or subject to trace."));

    let outsider = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["buyer"]}"#);
    assert!(all_text(&render(&outsider, "/qms/trace")).contains("Not allowed"));
}

#[test]
fn the_rent_availability_check_says_free_or_lists_the_overlapping_bookings() {
    use tpt_app_erp_rent::availability::AvailabilityMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/rent/availability?resource=van-1&from=2026-12-20T09%3A00%3A00Z&to=2026-12-21T09%3A00%3A00Z",
        200,
        r#"{"free":false,"conflicts":[{"id":"b1","customer":"c1","start":"2026-12-20T10:00:00Z","end":"2026-12-21T10:00:00Z","status":"booked"}]}"#,
    );
    let state = signed_in(&server, r#"{"sub":"a","tenant":"acme","roles":["agent"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::Resource("van-1".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::From(
            "2026-12-20T09:00:00Z".into(),
        ))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::To("2026-12-21T09:00:00Z".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::Check)),
    );
    let screen = render(&state, "/rent/availability");
    assert!(all_text(&screen).contains("1 booking(s) overlap that window."));
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(
        rows.contains(&"b1 c1 2026-12-20T10:00:00Z 2026-12-21T10:00:00Z booked".to_string()),
        "{rows:?}"
    );
    assert_accessible(&screen);

    server.answer(
        "GET /api/rent/availability?resource=van-2&from=2026-12-20T09%3A00%3A00Z&to=2026-12-20T08%3A00%3A00Z",
        422,
        r#"{"error":"the window ends after it starts"}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::Resource("van-2".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::To("2026-12-20T08:00:00Z".into()))),
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(AvailabilityMsg::Check)),
    );
    assert!(
        all_text(&render(&state, "/rent/availability")).contains("the window ends after it starts")
    );

    let outsider = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["buyer"]}"#);
    assert!(all_text(&render(&outsider, "/rent/availability")).contains("Not allowed"));
}

#[test]
fn an_owner_sees_their_statement_and_another_owners_is_not_shown_under_the_route() {
    use tpt_app_erp_re::owner::OwnerMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/re/owners/o1/statement",
        200,
        r#"{"owner":"o1","properties":2,"charged":{"amount":"1200","currency":"USD"},"received":{"amount":"1000","currency":"USD"},"balance":{"amount":"200","currency":"USD"}}"#,
    );
    let state = signed_in(&server, r#"{"sub":"o1","tenant":"acme","roles":["owner"]}"#);
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(OwnerMsg::Load("o1".into()))),
    );
    let text = all_text(&render(&state, "/re/owners/o1/statement"));
    assert!(
        text.contains(
            "2 properties: charged 1,200.00 USD, received 1,000.00 USD, balance owed 200.00 USD."
        ),
        "{text}"
    );
    assert!(!all_text(&render(&state, "/re/owners/o2/statement")).contains("balance owed"));

    server.answer(
        "GET /api/re/owners/o3/statement",
        403,
        r#"{"error":"an owner reads only their own statement"}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(OwnerMsg::Load("o3".into()))),
    );
    assert!(all_text(&render(&state, "/re/owners/o3/statement"))
        .contains("Your role does not allow this action."));

    let outsider = signed_in(&server, r#"{"sub":"t","tenant":"acme","roles":["tenant"]}"#);
    assert!(all_text(&render(&outsider, "/re/owners/o1/statement")).contains("Not allowed"));
}

#[test]
fn a_project_manager_approves_a_submitted_timesheet_and_the_list_reloads() {
    use tpt_app_erp_psa::approvals::ApprovalMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/psa/timesheets",
        200,
        r#"{"timesheets":[{"id":"t1","consultant":"ana","week":"2026-12-07","status":"submitted"},{"id":"t2","consultant":"ben","week":"2026-12-07","status":"draft"}]}"#,
    );
    server.answer(
        "POST /api/psa/timesheets/t1/approve",
        200,
        r#"{"status":"approved"}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"pm","tenant":"acme","roles":["project_manager"]}"#,
    );
    apply(&state, &modules(), Msg::Module(Rc::new(ApprovalMsg::Load)));
    let text = all_text(&render(&state, "/psa/approvals"));
    assert!(text.contains("ana week of 2026-12-07"), "{text}");
    assert!(
        !text.contains("ben week of"),
        "a draft is not waiting for approval: {text}"
    );

    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(ApprovalMsg::Decide {
            id: "t1".into(),
            approve: true,
        })),
    );
    assert_eq!(
        server.requests("POST /api/psa/timesheets/t1/approve").len(),
        1
    );
    assert_eq!(server.requests("GET /api/psa/timesheets").len(), 2);
    assert!(all_text(&render(&state, "/psa/approvals")).contains("Approved the timesheet."));

    let consultant = signed_in(
        &server,
        r#"{"sub":"ana","tenant":"acme","roles":["consultant"]}"#,
    );
    assert!(all_text(&render(&consultant, "/psa/approvals")).contains("Not allowed"));
}

#[test]
fn office_invoices_a_completed_job_and_a_technician_sees_only_their_own_jobs() {
    use tpt_app_erp_fsm::invoicing::InvoicingMsg;
    use tpt_app_erp_fsm::my_jobs::MyJobsMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/fsm/jobs",
        200,
        r#"{"jobs":[{"id":"j1","description":"Pump service","window_start":"2026-12-16T09:00:00","window_end":"2026-12-16T11:00:00","technician":"tom","status":"completed"},{"id":"j2","description":"Boiler check","window_start":"2026-12-17T09:00:00","window_end":"2026-12-17T10:00:00","technician":"tom","status":"assigned"}]}"#,
    );
    server.answer(
        "POST /api/fsm/jobs/j1/invoice",
        201,
        r#"{"invoice":"inv-1"}"#,
    );
    let office = signed_in(&server, r#"{"sub":"o","tenant":"acme","roles":["office"]}"#);
    apply(
        &office,
        &modules(),
        Msg::Module(Rc::new(InvoicingMsg::Load)),
    );
    let text = all_text(&render(&office, "/fsm/invoicing"));
    assert!(text.contains("Pump service"), "{text}");
    assert!(
        !text.contains("Boiler check"),
        "an assigned job is not ready to invoice: {text}"
    );
    apply(
        &office,
        &modules(),
        Msg::Module(Rc::new(InvoicingMsg::Invoice("j1".into()))),
    );
    assert_eq!(server.requests("POST /api/fsm/jobs/j1/invoice").len(), 1);
    assert!(all_text(&render(&office, "/fsm/invoicing")).contains("Invoiced the job."));

    let tech = signed_in(
        &server,
        r#"{"sub":"tom","tenant":"acme","roles":["technician"]}"#,
    );
    apply(&tech, &modules(), Msg::Module(Rc::new(MyJobsMsg::Load)));
    let mine = all_text(&render(&tech, "/fsm/my-jobs"));
    assert!(mine.contains("Boiler check"), "{mine}");
    assert!(all_text(&render(&tech, "/fsm/invoicing")).contains("Not allowed"));
}

#[test]
fn an_approver_approves_a_submitted_requisition_and_a_requester_is_refused_the_queue() {
    use tpt_app_erp_proc::approvals::ApprovalMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/proc/requisitions",
        200,
        r#"{"requisitions":[{"id":"r1","requester":"ana","status":"submitted","needed_by":"2026-12-20","estimate":{"amount":"250","currency":"USD"}},{"id":"r2","requester":"ben","status":"draft","needed_by":"2026-12-21","estimate":{"amount":"90","currency":"USD"}}]}"#,
    );
    server.answer(
        "POST /api/proc/requisitions/r1/approve",
        200,
        r#"{"status":"approved"}"#,
    );
    let approver = signed_in(
        &server,
        r#"{"sub":"ap","tenant":"acme","roles":["approver"]}"#,
    );
    apply(
        &approver,
        &modules(),
        Msg::Module(Rc::new(ApprovalMsg::Load)),
    );
    let text = all_text(&render(&approver, "/proc/approvals"));
    assert!(text.contains("Requisition r1 from ana"), "{text}");
    assert!(
        !text.contains("Requisition r2"),
        "a draft is not waiting for approval: {text}"
    );

    apply(
        &approver,
        &modules(),
        Msg::Module(Rc::new(ApprovalMsg::Decide {
            id: "r1".into(),
            approve: true,
        })),
    );
    assert_eq!(
        server
            .requests("POST /api/proc/requisitions/r1/approve")
            .len(),
        1
    );
    assert_eq!(server.requests("GET /api/proc/requisitions").len(), 2);
    assert!(all_text(&render(&approver, "/proc/approvals")).contains("Approved the requisition."));

    let requester = signed_in(
        &server,
        r#"{"sub":"ana","tenant":"acme","roles":["requester"]}"#,
    );
    assert!(all_text(&render(&requester, "/proc/approvals")).contains("Not allowed"));
}

#[test]
fn a_buyer_approves_a_submitted_purchase_order_and_a_viewer_is_refused_the_queue() {
    use tpt_app_erp_proc::order_approvals::OrderApprovalMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/proc/orders",
        200,
        r#"{"orders":[{"id":"o1","supplier":"s1","status":"submitted","total":{"amount":"120","currency":"USD"},"submitted_by":"ana"},{"id":"o2","supplier":"s2","status":"approved","total":{"amount":"90","currency":"USD"},"submitted_by":"ben"}]}"#,
    );
    server.answer(
        "POST /api/proc/orders/o1/approve",
        200,
        r#"{"status":"approved"}"#,
    );
    let buyer = signed_in(&server, r#"{"sub":"bu","tenant":"acme","roles":["buyer"]}"#);
    apply(
        &buyer,
        &modules(),
        Msg::Module(Rc::new(OrderApprovalMsg::Load)),
    );
    let text = all_text(&render(&buyer, "/proc/order-approvals"));
    assert!(text.contains("Order o1 to supplier s1"), "{text}");
    assert!(text.contains("total 120.00 USD"), "{text}");
    assert!(
        !text.contains("Order o2"),
        "an approved order is not waiting for approval: {text}"
    );
    assert_accessible(&render(&buyer, "/proc/order-approvals"));

    apply(
        &buyer,
        &modules(),
        Msg::Module(Rc::new(OrderApprovalMsg::Approve { id: "o1".into() })),
    );
    assert_eq!(server.requests("POST /api/proc/orders/o1/approve").len(), 1);
    assert_eq!(server.requests("GET /api/proc/orders").len(), 2);
    assert!(all_text(&render(&buyer, "/proc/order-approvals")).contains("Approved the order."));

    let submitter = signed_in(
        &server,
        r#"{"sub":"ana","tenant":"acme","roles":["buyer"]}"#,
    );
    apply(
        &submitter,
        &modules(),
        Msg::Module(Rc::new(OrderApprovalMsg::Load)),
    );
    let own = all_text(&render(&submitter, "/proc/order-approvals"));
    assert!(
        own.contains("You submitted this order") && !own.contains("Approve order o1"),
        "the submitter sees no approve for their own order: {own}"
    );

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/proc/order-approvals")).contains("Not allowed"));
}

#[test]
fn an_approver_approves_a_pending_bill_and_a_clerk_is_refused_the_queue() {
    use tpt_app_erp_ap::approvals::ApprovalMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/ap/bills",
        200,
        r#"{"bills":[{"id":"b1","vendor":"v1","vendor_ref":"INV-9","status":"pending_approval","due":"2026-12-30","total":{"amount":"480","currency":"USD"}},{"id":"b2","vendor":"v2","vendor_ref":"INV-10","status":"draft","due":"2026-12-31","total":{"amount":"90","currency":"USD"}}]}"#,
    );
    server.answer(
        "POST /api/ap/bills/b1/approve",
        200,
        r#"{"status":"approved"}"#,
    );
    let approver = signed_in(
        &server,
        r#"{"sub":"ap","tenant":"acme","roles":["approver"]}"#,
    );
    apply(
        &approver,
        &modules(),
        Msg::Module(Rc::new(ApprovalMsg::Load)),
    );
    let text = all_text(&render(&approver, "/ap/approvals"));
    assert!(
        text.contains("Bill INV-9 from vendor v1, due 2026-12-30, total 480.00 USD."),
        "{text}"
    );
    assert!(
        !text.contains("INV-10"),
        "a draft is not waiting for approval: {text}"
    );

    apply(
        &approver,
        &modules(),
        Msg::Module(Rc::new(ApprovalMsg::Decide {
            id: "b1".into(),
            approve: true,
        })),
    );
    assert_eq!(server.requests("POST /api/ap/bills/b1/approve").len(), 1);
    assert!(all_text(&render(&approver, "/ap/approvals")).contains("Approved the bill."));

    let clerk = signed_in(
        &server,
        r#"{"sub":"c","tenant":"acme","roles":["ap_clerk"]}"#,
    );
    assert!(all_text(&render(&clerk, "/ap/approvals")).contains("Not allowed"));
}

#[test]
fn a_rep_moves_a_deal_to_another_stage_and_a_viewer_sees_the_board_without_moves() {
    use tpt_app_erp_crm::board::BoardMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/crm/deals",
        200,
        r#"{"deals":[{"id":"d1","name":"Pump order","stage":"Proposal","amount":{"amount":"5000","currency":"USD"},"probability":"0.4","owner":"ana"}]}"#,
    );
    server.answer("POST /api/crm/deals/d1/stage", 200, r#"{"stage":"Won"}"#);
    let rep = signed_in(&server, r#"{"sub":"ana","tenant":"acme","roles":["rep"]}"#);
    apply(&rep, &modules(), Msg::Module(Rc::new(BoardMsg::Load)));
    let text = all_text(&render(&rep, "/crm/board"));
    assert!(text.contains("Proposal (1)"), "{text}");
    assert!(
        text.contains("Pump order: 5,000.00 USD, owner ana"),
        "{text}"
    );
    assert!(text.contains("Move Pump order to Won"), "{text}");

    apply(
        &rep,
        &modules(),
        Msg::Module(Rc::new(BoardMsg::Move {
            id: "d1".into(),
            to: "Won".into(),
        })),
    );
    let sent = server.requests("POST /api/crm/deals/d1/stage");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(body.contains("\"to\":\"Won\""), "{body}");
    assert!(all_text(&render(&rep, "/crm/board")).contains("Moved the deal to Won."));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    apply(&viewer, &modules(), Msg::Module(Rc::new(BoardMsg::Load)));
    let watched = all_text(&render(&viewer, "/crm/board"));
    assert!(watched.contains("Pump order"), "{watched}");
    assert!(
        !watched.contains("Move Pump order"),
        "a viewer cannot move a deal: {watched}"
    );
}

#[test]
fn a_technician_records_feed_and_a_bad_death_count_sends_nothing() {
    use tpt_app_erp_aqua::daily::{DailyMsg, Entry, Record};
    let server = FakeServer::new();
    server.answer(
        "GET /api/aqua/batches",
        200,
        r#"{"batches":[{"id":"b1","species":"Atlantic salmon","count":4800,"mean_weight_g":"312.5","status":"growing"}]}"#,
    );
    server.answer("POST /api/aqua/batches/b1/feed", 201, r#"{"ok":true}"#);
    let tech = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["technician"]}"#,
    );
    apply(&tech, &modules(), Msg::Module(Rc::new(DailyMsg::Load)));
    let text = all_text(&render(&tech, "/aqua/daily"));
    assert!(text.contains("Batch b1, Atlantic salmon"), "{text}");
    assert!(
        text.contains("4800 fish alive, mean 312.5 g, growing."),
        "{text}"
    );

    apply(
        &tech,
        &modules(),
        Msg::Module(Rc::new(DailyMsg::Typed {
            batch: "b1".into(),
            entry: Entry::Feed,
            text: "12.5".into(),
        })),
    );
    apply(
        &tech,
        &modules(),
        Msg::Module(Rc::new(DailyMsg::Record {
            batch: "b1".into(),
            record: Record::Feed,
        })),
    );
    let sent = server.requests("POST /api/aqua/batches/b1/feed");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(body.contains("\"kilograms\":\"12.5\""), "{body}");
    assert!(all_text(&render(&tech, "/aqua/daily")).contains("Recorded the feed."));

    apply(
        &tech,
        &modules(),
        Msg::Module(Rc::new(DailyMsg::Typed {
            batch: "b1".into(),
            entry: Entry::Mortality,
            text: "two".into(),
        })),
    );
    apply(
        &tech,
        &modules(),
        Msg::Module(Rc::new(DailyMsg::Record {
            batch: "b1".into(),
            record: Record::Mortality,
        })),
    );
    assert!(server
        .requests("POST /api/aqua/batches/b1/mortality")
        .is_empty());
    assert!(all_text(&render(&tech, "/aqua/daily"))
        .contains("Enter the number of deaths as a whole number."));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/aqua/daily")).contains("Not allowed"));
}

#[test]
fn a_brew_lot_trace_shows_its_batch_and_recipe_only_under_its_own_route() {
    use tpt_app_erp_brew::trace::TraceMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/brew/lots/L-42/trace",
        200,
        r#"{"lot":{"lot_code":"L-42"},"batch":{"id":"b7","status":"packaged"},"recipe":{"name":"Pale ale","ingredients":["malt"]},"vessels":["FV-1","BT-3"],"readings":[{"gravity":1.01}],"shipments":null}"#,
    );
    server.answer(
        "GET /api/brew/lots/L-99/trace",
        404,
        r#"{"error":"lot not found"}"#,
    );
    let cellar = signed_in(&server, r#"{"sub":"c","tenant":"acme","roles":["cellar"]}"#);
    apply(
        &cellar,
        &modules(),
        Msg::Module(Rc::new(TraceMsg::Load("L-42".into()))),
    );
    let text = all_text(&render(&cellar, "/brew/lots/L-42"));
    assert!(text.contains("Lot L-42: batch b7 (packaged)."), "{text}");
    assert!(text.contains("Recipe: Pale ale."), "{text}");
    assert!(text.contains("Vessels: FV-1, BT-3."), "{text}");
    assert!(text.contains("Readings: 1."), "{text}");
    assert!(!all_text(&render(&cellar, "/brew/lots/L-7")).contains("Lot L-42"));
    assert_accessible(&render(&cellar, "/brew/lots/L-42"));

    apply(
        &cellar,
        &modules(),
        Msg::Module(Rc::new(TraceMsg::Load("L-99".into()))),
    );
    assert!(all_text(&render(&cellar, "/brew/lots/L-99")).contains("That item was not found."));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/brew/lots/L-42")).contains("Not allowed"));
}

#[test]
fn a_mes_unit_shows_its_state_and_defects_only_under_its_own_route() {
    use tpt_app_erp_mes::unit::UnitMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/mes/wip/u1",
        200,
        r#"{"id":"u1","state":"reworking","rework_count":2,"defects":["scratch"],"terminal":false}"#,
    );
    server.answer("GET /api/mes/wip/u9", 404, r#"{"error":"unit not found"}"#);
    let operator = signed_in(
        &server,
        r#"{"sub":"o","tenant":"acme","roles":["operator"]}"#,
    );
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(UnitMsg::Load("u1".into()))),
    );
    let text = all_text(&render(&operator, "/mes/wip/u1"));
    assert!(text.contains("Unit u1: reworking."), "{text}");
    assert!(text.contains("Rework cycles: 2."), "{text}");
    assert!(text.contains("The unit is still in production."), "{text}");
    assert!(text.contains("scratch"), "{text}");
    assert!(!all_text(&render(&operator, "/mes/wip/u2")).contains("Unit u1"));
    assert_accessible(&render(&operator, "/mes/wip/u1"));

    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(UnitMsg::Load("u9".into()))),
    );
    assert!(all_text(&render(&operator, "/mes/wip/u9")).contains("That item was not found."));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/mes/wip/u1")).contains("Not allowed"));
}

#[test]
fn a_invoicing_admin_starts_a_run_and_sees_its_invoices_and_failures() {
    use tpt_app_erp_subs::billing::BillingMsg;
    let server = FakeServer::new();
    server.answer(
        "POST /api/subs/invoicing-runs",
        202,
        r#"{"id":"r1","status":"done"}"#,
    );
    server.answer(
        "GET /api/subs/invoicing-runs/r1",
        200,
        r#"{"id":"r1","as_of":"2026-12-15","status":"done","invoices_created":1,"failures":[{"subscription":"s2","reason":"no payment method"}],"invoices":[{"subscription":"s1","amount":{"amount":"40","currency":"USD"},"period_start":"2026-12-01","period_end":"2026-12-31"}]}"#,
    );
    let admin = signed_in(
        &server,
        r#"{"sub":"b","tenant":"acme","roles":["invoicing_admin"]}"#,
    );
    apply(&admin, &modules(), Msg::Module(Rc::new(BillingMsg::Start)));
    assert_eq!(server.requests("POST /api/subs/invoicing-runs").len(), 1);
    let text = all_text(&render(&admin, "/subs/billing"));
    assert!(
        text.contains("Run r1 as of 2026-12-15: 1 invoices raised, 1 could not be billed (done)."),
        "{text}"
    );
    let rows: Vec<String> = grid_rows(&render(&admin, "/subs/billing"))
        .iter()
        .map(|r| r.join(" "))
        .collect();
    assert!(
        rows.contains(&"s2 no payment method".to_string()),
        "{rows:?}"
    );
    assert_accessible(&render(&admin, "/subs/billing"));

    let support = signed_in(
        &server,
        r#"{"sub":"s","tenant":"acme","roles":["support"]}"#,
    );
    assert!(all_text(&render(&support, "/subs/billing")).contains("Not allowed"));
}

#[test]
fn a_dispatcher_sees_a_drivers_hours_only_under_that_driver_and_a_refused_driver_sees_the_refusal()
{
    use tpt_app_erp_tms::hours::HoursMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/tms/drivers/d1/hours",
        200,
        r#"{"driver":"d1","driving_used_s":11100,"driving_left_s":3600,"on_duty_used_s":36000,"on_duty_left_s":14400,"break_required":true,"compliant":false}"#,
    );
    server.answer(
        "GET /api/tms/drivers/d2/hours",
        403,
        r#"{"error":"forbidden"}"#,
    );
    let dispatcher = signed_in(
        &server,
        r#"{"sub":"disp","tenant":"acme","roles":["dispatcher"]}"#,
    );
    apply(
        &dispatcher,
        &modules(),
        Msg::Module(Rc::new(HoursMsg::Load("d1".into()))),
    );
    let text = all_text(&render(&dispatcher, "/tms/drivers/d1"));
    assert!(
        text.contains("Driving: 3h 05m used, 1h 00m left in the window."),
        "{text}"
    );
    assert!(
        text.contains("A rest break is due before more driving."),
        "{text}"
    );
    assert!(
        text.contains("Not compliant with the hours-of-service rules."),
        "{text}"
    );
    assert!(!all_text(&render(&dispatcher, "/tms/drivers/d9")).contains("Driving:"));
    assert_accessible(&render(&dispatcher, "/tms/drivers/d1"));

    apply(
        &dispatcher,
        &modules(),
        Msg::Module(Rc::new(HoursMsg::Load("d2".into()))),
    );
    assert!(all_text(&render(&dispatcher, "/tms/drivers/d2"))
        .contains("Your role does not allow this action."));
}

#[test]
fn the_returns_list_shows_only_checked_out_bookings_due_today() {
    use tpt_app_erp_rent::returns::{today, ReturnsMsg};
    let day = today();
    let server = FakeServer::new();
    server.answer(
        "GET /api/rent/bookings",
        200,
        &format!(
            r#"{{"bookings":[{{"id":"b1","resource":"van-1","customer":"c1","end":"{day}T17:00:00Z","status":"CheckedOut"}},{{"id":"b2","resource":"van-2","customer":"c2","end":"2099-01-01T09:00:00Z","status":"CheckedOut"}},{{"id":"b3","resource":"van-3","customer":"c3","end":"{day}T10:00:00Z","status":"Confirmed"}}]}}"#
        ),
    );
    let agent = signed_in(&server, r#"{"sub":"a","tenant":"acme","roles":["agent"]}"#);
    apply(&agent, &modules(), Msg::Module(Rc::new(ReturnsMsg::Load)));
    let text = all_text(&render(&agent, "/rent/returns"));
    assert!(
        text.contains(&format!(
            "Booking b1: resource van-1, customer c1, due back {day}T17:00:00Z."
        )),
        "{text}"
    );
    assert!(
        !text.contains("Booking b2"),
        "a return due on another day is not listed: {text}"
    );
    assert!(
        !text.contains("Booking b3"),
        "a booking not out is not listed: {text}"
    );
    assert_accessible(&render(&agent, "/rent/returns"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/rent/returns")).contains("Not allowed"));
}

#[test]
fn a_project_budget_shows_its_figures_only_under_its_own_route() {
    use tpt_app_erp_psa::budget::BudgetMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/psa/projects/p1/budget",
        200,
        r#"{"budget":{"amount":"10000","currency":"USD"},"actual":{"amount":"2500","currency":"USD"},"remaining":{"amount":"7500","currency":"USD"}}"#,
    );
    let finance = signed_in(
        &server,
        r#"{"sub":"f","tenant":"acme","roles":["finance"]}"#,
    );
    apply(
        &finance,
        &modules(),
        Msg::Module(Rc::new(BudgetMsg::Load("p1".into()))),
    );
    let text = all_text(&render(&finance, "/psa/projects/p1/budget"));
    assert!(text.contains("Budget 10,000.00 USD."), "{text}");
    assert!(text.contains("Used so far 2,500.00 USD."), "{text}");
    assert!(text.contains("Remaining 7,500.00 USD."), "{text}");
    assert!(!all_text(&render(&finance, "/psa/projects/p2/budget")).contains("Budget 10,000.00"));
    assert_accessible(&render(&finance, "/psa/projects/p1/budget"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/psa/projects/p1/budget")).contains("Not allowed"));
}

#[test]
fn a_receiver_receives_a_line_of_an_open_order_and_a_bad_line_sends_nothing() {
    use tpt_app_erp_proc::receive::ReceiveMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/proc/orders",
        200,
        r#"{"orders":[{"id":"o1","status":"Approved","supplier":"Acme Parts","expected":"2026-12-20","lines":[{"line":1,"item":"Bolt M8","qty":"100","received":"0"},{"line":2,"item":"Washer","qty":"50","received":"0"}]},{"id":"o2","status":"Closed","supplier":"Other","expected":"2026-12-01","lines":[]}]}"#,
    );
    server.answer(
        "POST /api/proc/orders/o1/receipts",
        201,
        r#"{"receipt":"r1"}"#,
    );
    let receiver = signed_in(
        &server,
        r#"{"sub":"w","tenant":"acme","roles":["receiver"]}"#,
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Load)),
    );
    let text = all_text(&render(&receiver, "/proc/receive"));
    assert!(
        text.contains("Order o1 from Acme Parts, expected 2026-12-20"),
        "{text}"
    );
    assert!(
        text.contains("Line 2: Washer ordered 50, received 0."),
        "{text}"
    );
    assert!(
        !text.contains("Order o2"),
        "a closed order is not open for receipt: {text}"
    );

    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Typed {
            order: "o1".into(),
            field: "line".into(),
            text: "two".into(),
        })),
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Typed {
            order: "o1".into(),
            field: "qty".into(),
            text: "5".into(),
        })),
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Receive("o1".into()))),
    );
    assert!(server
        .requests("POST /api/proc/orders/o1/receipts")
        .is_empty());
    assert!(all_text(&render(&receiver, "/proc/receive"))
        .contains("Enter the order line number as a whole number."));

    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Typed {
            order: "o1".into(),
            field: "line".into(),
            text: "2".into(),
        })),
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Receive("o1".into()))),
    );
    let sent = server.requests("POST /api/proc/orders/o1/receipts");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"line\":2") && body.contains("\"qty\":\"5\""),
        "{body}"
    );
    assert!(all_text(&render(&receiver, "/proc/receive")).contains("Received the goods."));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/proc/receive")).contains("Not allowed"));
}

#[test]
fn the_driver_edit_form_has_its_own_route_and_passes_the_accessibility_check() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/tms/drivers/d1",
        200,
        r#"{"id":"d1","name":"Sam Lee","licence_no":"L-22","licence_class":"C","duty":"off"}"#,
    );
    let dispatcher = signed_in(
        &server,
        r#"{"sub":"dp","tenant":"acme","roles":["dispatcher"]}"#,
    );
    module_message(
        &dispatcher,
        ResourceMsg::Open {
            api: "/tms/drivers",
            id: "d1".into(),
        },
    );
    let edit = render(&dispatcher, "/tms/drivers/d1/edit");
    let text = all_text(&edit);
    assert!(text.contains("Drivers d1"), "{text}");
    assert!(text.contains("Name: Sam Lee"), "{text}");
    assert_accessible(&edit);
    assert!(
        !all_text(&render(&dispatcher, "/tms/drivers/d1/edit")).contains("Driving:"),
        "the edit form is not the hours screen"
    );
}

#[test]
fn a_scanned_item_code_fills_the_line_and_a_partial_scan_does_not_change_it() {
    use tpt_app_erp_proc::receive::ReceiveMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/proc/orders",
        200,
        r#"{"orders":[{"id":"o1","status":"Approved","supplier":"Acme Parts","expected":"2026-12-20","lines":[{"line":1,"item":"Bolt M8","qty":"100","received":"0"},{"line":2,"item":"Washer","qty":"50","received":"0"}]}]}"#,
    );
    server.answer(
        "POST /api/proc/orders/o1/receipts",
        201,
        r#"{"receipt":"r1"}"#,
    );
    let receiver = signed_in(
        &server,
        r#"{"sub":"w","tenant":"acme","roles":["receiver"]}"#,
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Load)),
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Scan {
            order: "o1".into(),
            code: "Washer".into(),
        })),
    );
    let text = all_text(&render(&receiver, "/proc/receive"));
    assert!(text.contains("Item Washer is line 2."), "{text}");
    assert_accessible(&render(&receiver, "/proc/receive"));

    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Scan {
            order: "o1".into(),
            code: "Wash".into(),
        })),
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Typed {
            order: "o1".into(),
            field: "qty".into(),
            text: "5".into(),
        })),
    );
    apply(
        &receiver,
        &modules(),
        Msg::Module(Rc::new(ReceiveMsg::Receive("o1".into()))),
    );
    let sent = server.requests("POST /api/proc/orders/o1/receipts");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"line\":2") && body.contains("\"qty\":\"5\""),
        "the partial scan kept line 2: {body}"
    );
}

#[test]
fn a_deal_detail_shows_its_activities_only_under_its_own_route() {
    use tpt_app_erp_crm::deal::DealMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/crm/deals/d1",
        200,
        r#"{"id":"d1","account":"a1","name":"Pump order","stage":"Proposal","amount":{"amount":"5000","currency":"USD"},"probability":"0.4","close_date":"2026-12-31","owner":"ana"}"#,
    );
    server.answer(
        "GET /api/crm/deals/d9",
        404,
        r#"{"error":"deal not found"}"#,
    );
    server.answer(
        "GET /api/crm/activities",
        200,
        r#"{"activities":[{"id":"x1","kind":"call","subject":"Chase quote","deal":"d1","due":"2026-12-20","done":false,"owner":"ana"},{"id":"x2","kind":"note","subject":"Other deal note","deal":"d2","due":null,"done":true,"owner":"ben"}]}"#,
    );
    let rep = signed_in(&server, r#"{"sub":"ana","tenant":"acme","roles":["rep"]}"#);
    apply(
        &rep,
        &modules(),
        Msg::Module(Rc::new(DealMsg::Load("d1".into()))),
    );
    let text = all_text(&render(&rep, "/crm/deals/d1"));
    assert!(
        text.contains("Stage Proposal, amount 5,000.00 USD, probability 0.4, owner ana."),
        "{text}"
    );
    assert!(text.contains("Close date 2026-12-31."), "{text}");
    assert!(
        text.contains("call 2026-12-20: Chase quote (open), owner ana."),
        "{text}"
    );
    assert!(
        !text.contains("Other deal note"),
        "another deal's activity is not shown: {text}"
    );
    assert_accessible(&render(&rep, "/crm/deals/d1"));

    apply(
        &rep,
        &modules(),
        Msg::Module(Rc::new(DealMsg::Load("d9".into()))),
    );
    assert!(all_text(&render(&rep, "/crm/deals/d9")).contains("That item was not found."));

    let viewer = signed_in(
        &server,
        r#"{"sub":"v","tenant":"acme","roles":["finance"]}"#,
    );
    assert!(all_text(&render(&viewer, "/crm/deals/d1")).contains("Not allowed"));
}

#[test]
fn the_asset_register_shows_each_category_and_the_totals() {
    use tpt_app_erp_fa::register::RegisterMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/fa/register",
        200,
        r#"{"categories":[{"category":"c1","name":"Vehicles","count":2,
            "cost":{"amount":"1000","currency":"USD"},"accumulated":{"amount":"200","currency":"USD"},
            "net":{"amount":"800","currency":"USD"}}],
            "totals":{"cost":{"amount":"1000","currency":"USD"},"accumulated":{"amount":"200","currency":"USD"},"net":{"amount":"800","currency":"USD"}}}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"a","tenant":"acme","roles":["accountant"]}"#,
    );
    apply(&state, &modules(), Msg::Module(Rc::new(RegisterMsg::Load)));
    let screen = render(&state, "/fa/register");
    let text = all_text(&screen);
    assert!(
        text.contains(
            "Cost 1,000.00 USD, accumulated depreciation 200.00 USD, net book value 800.00 USD."
        ),
        "{text}"
    );
    let rows: Vec<String> = grid_rows(&screen).iter().map(|row| row.join(" ")).collect();
    assert!(
        rows.contains(&"Vehicles 2 1,000.00 USD 200.00 USD 800.00 USD".to_string()),
        "{rows:?}"
    );
    assert_accessible(&screen);
    assert_eq!(server.requests("GET /api/fa/register").len(), 1);
}

#[test]
fn an_asset_register_with_no_categories_says_so() {
    use tpt_app_erp_fa::register::RegisterMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/fa/register",
        200,
        r#"{"categories":[],"totals":{"cost":{"amount":"0","currency":"USD"},"accumulated":{"amount":"0","currency":"USD"},"net":{"amount":"0","currency":"USD"}}}"#,
    );
    let state = signed_in(&server, r#"{"sub":"a","tenant":"acme","roles":["viewer"]}"#);
    apply(&state, &modules(), Msg::Module(Rc::new(RegisterMsg::Load)));
    assert!(all_text(&render(&state, "/fa/register")).contains("No categories yet."));
}

#[test]
fn the_rent_write_roles_match_the_server_roles() {
    // The server's AGENT_ROLES (tpt-erp-rust examples/rent/src/lib.rs). The app once named "manager",
    // which the server never grants, and left out "rental_manager".
    let write = |api: &str| {
        tpt_app_erp_rent::RESOURCES
            .iter()
            .find(|r| r.api == api)
            .expect("rent declares this resource")
            .write
    };
    assert_eq!(
        write("/rent/bookings"),
        &["agent", "rental_manager", "admin"]
    );
    assert_eq!(
        write("/rent/customers"),
        &["agent", "rental_manager", "admin"]
    );
}

#[test]
fn the_crm_write_roles_match_the_server_roles() {
    // The server's REP_ROLES and MANAGER_ROLES (tpt-erp-rust examples/crm/src/lib.rs). The app once
    // named a role the server never grants ("manager") and left out "sales_manager".
    let write = |api: &str| {
        tpt_app_erp_crm::RESOURCES
            .iter()
            .find(|r| r.api == api)
            .expect("crm declares this resource")
            .write
    };
    assert_eq!(write("/crm/accounts"), &["rep", "sales_manager", "admin"]);
    assert_eq!(write("/crm/deals"), &["rep", "sales_manager", "admin"]);
}

/// Whether the tree has a link to this href.
fn has_link(ui: &UITree<Msg>, href: &str) -> bool {
    walk(ui).into_iter().any(|node| {
        matches!(&node.kind, tpt_appfront::core::NodeKind::Link { href: h, .. } if h == href)
    })
}

/// Whether a node in the tree carries this attribute with this value.
fn has_attr(ui: &UITree<Msg>, name: &str, value: &str) -> bool {
    walk(ui)
        .into_iter()
        .any(|node| node.meta.attrs.iter().any(|(n, v)| n == name && v == value))
}

#[test]
fn a_list_exports_its_csv_with_the_filters_and_offers_it_as_a_download() {
    let server = FakeServer::new();
    server.answer("GET /api/ar/customers/export.csv", 200, "id,name\nc9,Ada\n");
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    module_message(&state, ResourceMsg::Export { api: resource.api });
    assert_eq!(
        server.requests("GET /api/ar/customers/export.csv").len(),
        1,
        "the export is fetched with the token, so it is not a plain link"
    );
    let ui = render(&state, resource.routes.list);
    assert!(
        all_text(&ui).contains("Download CSV"),
        "the download is offered"
    );
    assert!(
        has_attr(&ui, "download", "ar-customers.csv"),
        "the download has a file name"
    );
    assert_accessible(&ui);
}

#[test]
fn pasted_rows_are_imported_and_the_count_is_reported() {
    let server = FakeServer::new();
    server.answer("POST /api/ar/customers/import.csv", 201, r#"{"created":2}"#);
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/customers")
        .expect("ar declares customers");
    // A blank paste sends nothing.
    module_message(&state, ResourceMsg::ImportCsv { api: resource.api });
    assert!(server
        .requests("POST /api/ar/customers/import.csv")
        .is_empty());
    let rows = "name\nAda\nBob\n";
    module_message(
        &state,
        ResourceMsg::Draft {
            api: resource.api,
            form: format!("{}?import", resource.api),
            key: "csv",
            value: rows.into(),
        },
    );
    module_message(&state, ResourceMsg::ImportCsv { api: resource.api });
    let sent = server.requests("POST /api/ar/customers/import.csv");
    assert_eq!(sent.len(), 1, "the import is sent once");
    assert_eq!(sent[0].body.as_deref(), Some(rows), "the rows are the body");
    let text = all_text(&render(&state, resource.routes.list));
    assert!(
        text.contains("2 rows created."),
        "the count is reported: {text}"
    );
}

#[test]
fn a_reference_on_a_detail_links_to_its_record_only_when_that_screen_is_mounted() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/ar/invoices/i1",
        200,
        r#"{"id":"i1","number":"INV-1","customer":"c9","status":"draft"}"#,
    );
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/invoices")
        .expect("ar declares invoices");
    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "i1".into(),
        },
    );
    let ui = render(&state, &resource.routes.detail.replace(":id", "i1"));
    assert!(
        has_link(&ui, "/ar/customers/c9"),
        "the customer on the invoice links to its record"
    );
    assert!(all_text(&ui).contains("View Customer id"));
    assert_accessible(&ui);
}

#[test]
fn a_line_list_form_adds_a_line_and_stays_accessible() {
    use tpt_app_erp_resource::Kind;
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"b","tenant":"acme","roles":["biller"]}"#);
    let resource = tpt_app_erp_ar::RESOURCES
        .iter()
        .find(|r| r.api == "/ar/invoices")
        .expect("ar declares invoices");
    let (key, columns) = resource
        .fields
        .iter()
        .find_map(|f| match f.kind {
            Kind::Lines(columns) => Some((f.key, columns)),
            _ => None,
        })
        .expect("ar invoices has a line list");
    let form = resource.api.to_string();
    module_message(
        &state,
        ResourceMsg::LineAdd {
            api: resource.api,
            form: form.clone(),
            key,
        },
    );
    module_message(
        &state,
        ResourceMsg::LineEdit {
            api: resource.api,
            form,
            key,
            row: 0,
            column: columns[0].key,
            value: "Consulting".into(),
        },
    );
    let ui = render(&state, resource.routes.new);
    let text = all_text(&ui);
    assert!(text.contains("Line 1"), "the added line is shown: {text}");
    assert_accessible(&ui);
}

#[test]
fn every_list_screen_has_accessible_empty_failed_and_row_states() {
    let page = "?page=1&per_page=50";
    for (module, resources) in domains() {
        for resource in resources.iter().filter(|r| r.has_list()) {
            // Empty: the server returns no rows.
            let server = FakeServer::new();
            let state = signed_in(
                &server,
                r#"{"sub":"root","tenant":"acme","roles":["admin"]}"#,
            );
            module_message(&state, ResourceMsg::Load { api: resource.api });
            let ui = render(&state, resource.routes.list);
            assert!(
                all_text(&ui).contains("Nothing here yet."),
                "{module} {} empty list",
                resource.api
            );
            assert_accessible(&ui);

            // Failed: the list route answers 500, so the screen shows the failure, not the empty text.
            let server = FakeServer::new();
            server.answer(
                &format!("GET /api{}{page}", resource.api),
                500,
                r#"{"error":"boom"}"#,
            );
            let state = signed_in(
                &server,
                r#"{"sub":"root","tenant":"acme","roles":["admin"]}"#,
            );
            module_message(&state, ResourceMsg::Load { api: resource.api });
            let ui = render(&state, resource.routes.list);
            assert!(
                !all_text(&ui).contains("Nothing here yet."),
                "{module} {} shows empty after a failure",
                resource.api
            );
            assert_accessible(&ui);

            // Row: one record. It has an "Open" link only when the detail route is served.
            let server = FakeServer::new();
            let body = if resource.list_key.is_empty() {
                r#"[{"id":"r1"}]"#.to_string()
            } else {
                format!(r#"{{"{}":[{{"id":"r1"}}]}}"#, resource.list_key)
            };
            server.answer(&format!("GET /api{}{page}", resource.api), 200, &body);
            let state = signed_in(
                &server,
                r#"{"sub":"root","tenant":"acme","roles":["admin"]}"#,
            );
            module_message(&state, ResourceMsg::Load { api: resource.api });
            let ui = render(&state, resource.routes.list);
            assert_eq!(
                all_text(&ui).contains("Open r1"),
                resource.has_detail(),
                "{module} {} open link must match the detail route",
                resource.api
            );
            assert_accessible(&ui);
        }
    }
}

#[test]
fn an_unknown_module_message_is_ignored_by_the_domains() {
    let server = FakeServer::new();
    let state = signed_in(&server, r#"{"sub":"a","tenant":"acme","roles":["admin"]}"#);
    module_message(
        &state,
        ResourceMsg::Load {
            api: "/nowhere/at/all",
        },
    );
    assert!(
        server.seen.borrow().is_empty(),
        "no domain claims the message"
    );
}

/// Writes every domain's resource declarations as JSON, for `scripts/domain-contract-test.py`. Runs
/// only when `TPT_DOMAIN_MANIFEST` names an output file, so ordinary test runs write nothing.
#[test]
fn write_the_domain_manifest_when_asked() {
    use tpt_app_erp_resource::Kind;
    let Ok(path) = std::env::var("TPT_DOMAIN_MANIFEST") else {
        return;
    };
    let kind = |k: Kind| -> serde_json::Value {
        match k {
            Kind::Text => "text".into(),
            Kind::Number => "number".into(),
            Kind::Decimal => "decimal".into(),
            Kind::Money => "money".into(),
            Kind::Float => "float".into(),
            Kind::Choice(options) => serde_json::json!({"choice": options}),
            Kind::Json => "json".into(),
            Kind::Lines(_) => "lines".into(),
            Kind::Ref { .. } => "ref".into(),
            Kind::Check => "check".into(),
        }
    };
    let fields = |fs: &[tpt_app_erp_resource::Field]| -> Vec<serde_json::Value> {
        fs.iter()
            .map(|f| {
                serde_json::json!({
                    "key": f.key,
                    "label": f.label,
                    "kind": kind(f.kind),
                    "required": f.required,
                })
            })
            .collect()
    };
    let mut out = Vec::new();
    for (module, resources) in domains() {
        for r in resources {
            out.push(serde_json::json!({
                "module": module,
                "api": r.api,
                "list_key": r.list_key,
                "browsable": r.is_browsable(),
                "served": {
                    "list": r.served.list,
                    "detail": r.served.detail,
                    "save": r.served.save,
                },
                "can_create": r.can_create(),
                "read_roles": r.read,
                "write_roles": r.write,
                "fields": fields(r.fields),
                "actions": r.actions.iter().map(|a| serde_json::json!({
                    "path": a.path,
                    "fields": fields(a.fields),
                })).collect::<Vec<_>>(),
            }));
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&out).unwrap()).unwrap();
}

#[test]
fn a_technician_moves_a_job_through_the_handheld_steps_and_a_dispatcher_is_refused() {
    use tpt_app_erp_fsm::my_jobs::MyJobsMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/fsm/jobs",
        200,
        r#"{"jobs":[{"id":"j1","description":"Pump service","site":"Dock 3","window_start":"2026-12-16T09:00:00","window_end":"2026-12-16T11:00:00","technician":"tom","status":"Assigned"}]}"#,
    );
    server.answer("POST /api/fsm/jobs/j1/transition", 200, "{}");
    let tech = signed_in(
        &server,
        r#"{"sub":"tom","tenant":"acme","roles":["technician"]}"#,
    );
    apply(&tech, &modules(), Msg::Module(Rc::new(MyJobsMsg::Load)));
    let text = all_text(&render(&tech, "/fsm/my-jobs"));
    assert!(text.contains("Pump service (j1)"), "{text}");
    assert!(text.contains("Status: Assigned"), "{text}");
    assert!(
        text.contains("Start travel"),
        "the next step is offered: {text}"
    );

    apply(
        &tech,
        &modules(),
        Msg::Module(Rc::new(MyJobsMsg::Move {
            id: "j1".into(),
            to: "EnRoute",
        })),
    );
    let sent = server.requests("POST /api/fsm/jobs/j1/transition");
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].body.as_deref(), Some(r#"{"to":"EnRoute"}"#));
    let text = all_text(&render(&tech, "/fsm/my-jobs"));
    assert!(text.contains("Job j1 is now EnRoute."), "{text}");
    assert!(
        text.contains("Status: EnRoute"),
        "the card shows the new status at once: {text}"
    );
    assert_accessible(&render(&tech, "/fsm/my-jobs"));

    let dispatcher = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dispatcher"]}"#,
    );
    assert!(all_text(&render(&dispatcher, "/fsm/my-jobs")).contains("Not allowed"));
}

#[test]
fn the_yard_calendar_places_each_haul_out_in_its_slot_and_hides_a_launched_one() {
    use tpt_app_erp_marina::yard::YardMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/marina/haulouts",
        200,
        r#"{"haulouts":[{"id":"h1","vessel":"Sea Breeze","scheduled_on":"2026-12-03","storage_slot":"A4","status":"Scheduled"},{"id":"h2","vessel":"Tern","scheduled_on":"2026-12-03","storage_slot":null,"status":"LiftedOut"},{"id":"h3","vessel":"Gull","scheduled_on":"2026-12-03","storage_slot":"B1","status":"Launched"}]}"#,
    );
    let yard = signed_in(
        &server,
        r#"{"sub":"y","tenant":"acme","roles":["yard_manager"]}"#,
    );
    apply(
        &yard,
        &modules(),
        Msg::Module(Rc::new(YardMsg::Typed("2026-12-01".into()))),
    );
    apply(&yard, &modules(), Msg::Module(Rc::new(YardMsg::Load)));
    let ui = render(&yard, "/marina/yard");
    let text = grid_rows(&ui)
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" | ");
    assert!(text.contains("Vessel Sea Breeze"), "{text}");
    assert!(
        text.contains("Vessel Tern"),
        "a haul-out with no slot is still shown: {text}"
    );
    assert!(
        !text.contains("Vessel Gull"),
        "a launched haul-out holds no slot: {text}"
    );
    assert_accessible(&render(&yard, "/marina/yard"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/marina/yard")).contains("Not allowed"));
}

#[test]
fn a_transfer_is_sent_only_between_two_different_vessels() {
    use tpt_app_erp_brew::transfers::TransferMsg;
    let server = FakeServer::new();
    server.answer("POST /api/brew/transfers", 201, r#"{"id":"t9"}"#);
    let cellar = signed_in(&server, r#"{"sub":"c","tenant":"acme","roles":["cellar"]}"#);
    let typed = |field: &'static str, text: &str| {
        Msg::Module(Rc::new(TransferMsg::Typed {
            field,
            text: text.to_string(),
        }))
    };
    apply(&cellar, &modules(), typed("from", "v1"));
    apply(&cellar, &modules(), typed("to", "v1"));
    apply(&cellar, &modules(), typed("litres", "100"));
    apply(&cellar, &modules(), Msg::Module(Rc::new(TransferMsg::Send)));
    assert!(
        server.requests("POST /api/brew/transfers").is_empty(),
        "the same vessel is refused without a request"
    );

    apply(&cellar, &modules(), typed("to", "v2"));
    apply(&cellar, &modules(), Msg::Module(Rc::new(TransferMsg::Send)));
    let sent = server.requests("POST /api/brew/transfers");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"from\":\"v1\"")
            && body.contains("\"to\":\"v2\"")
            && body.contains("\"litres\":\"100\""),
        "{body}"
    );
    assert_accessible(&render(&cellar, "/brew/transfers/new"));
}

#[test]
fn a_payment_allocates_an_approved_bill_and_a_clerk_is_refused() {
    use tpt_app_erp_ap::payment::PaymentMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/ap/bills",
        200,
        r#"{"bills":[{"id":"b1","vendor":"v1","vendor_ref":"INV-1","status":"approved","total":{"amount":"480","currency":"USD"}}]}"#,
    );
    server.answer("POST /api/ap/payments", 201, r#"{"id":"p1"}"#);
    let treasurer = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["treasurer"]}"#,
    );
    apply(
        &treasurer,
        &modules(),
        Msg::Module(Rc::new(PaymentMsg::Load)),
    );
    let typed = |field: &'static str, text: &str| {
        Msg::Module(Rc::new(PaymentMsg::Typed {
            field,
            text: text.to_string(),
        }))
    };
    apply(&treasurer, &modules(), typed("bill", "b1"));
    apply(&treasurer, &modules(), typed("amount", "480.00"));
    apply(&treasurer, &modules(), typed("method", "bank_transfer"));
    apply(&treasurer, &modules(), typed("date", "2026-12-15"));
    apply(
        &treasurer,
        &modules(),
        Msg::Module(Rc::new(PaymentMsg::Send)),
    );
    let sent = server.requests("POST /api/ap/payments");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(body.contains("\"bill\":\"b1\""), "{body}");
    assert!(
        body.contains("\"amount\":\"480.00\""),
        "the amount is sent to the cent: {body}"
    );
    assert!(body.contains("\"date\":\"2026-12-15\""), "{body}");

    let clerk = signed_in(&server, r#"{"sub":"k","tenant":"acme","roles":["clerk"]}"#);
    assert!(all_text(&render(&clerk, "/ap/payments/new")).contains("Not allowed"));
}

#[test]
fn a_dispatcher_optimises_a_trip_and_the_order_is_shown_but_not_saved() {
    use tpt_app_erp_tms::trip::TripMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/tms/trips/t1",
        200,
        r#"{"id":"t1","name":"North run","vehicle":"v1","stop_ids":["s1","s2"]}"#,
    );
    server.answer(
        "GET /api/tms/stops",
        200,
        r#"{"items":[{"id":"s1","code":"DEP"},{"id":"s2","code":"ALP"}]}"#,
    );
    server.answer(
        "POST /api/tms/trips/t1/optimise",
        200,
        r#"{"trip":{"id":"t1","name":"North run","vehicle":"v1","stop_ids":["s2","s1"]},"stops":["s2","s1"],"distance_km":12.5}"#,
    );
    let dispatcher = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dispatcher"]}"#,
    );
    apply(
        &dispatcher,
        &modules(),
        Msg::Module(Rc::new(TripMsg::Load("t1".into()))),
    );
    assert!(all_text(&render(&dispatcher, "/tms/trips/t1")).contains("North run"));

    apply(
        &dispatcher,
        &modules(),
        Msg::Module(Rc::new(TripMsg::Optimise("t1".into()))),
    );
    assert_eq!(server.requests("POST /api/tms/trips/t1/optimise").len(), 1);
    let text = all_text(&render(&dispatcher, "/tms/trips/t1"));
    assert!(
        text.contains("12.5"),
        "the optimiser's distance is shown: {text}"
    );
    assert_accessible(&render(&dispatcher, "/tms/trips/t1"));
}

#[test]
fn the_fleet_overview_lists_each_vehicle_with_its_newest_position_and_refresh_reads_the_feed_again()
{
    use tpt_app_erp_tms::overview::OverviewMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/tms/vehicles",
        200,
        r#"{"items":[{"id":"v1","plate":"AB12 CDE","status":"Active"},{"id":"v2","plate":"FG34 HIJ","status":"Idle"}]}"#,
    );
    server.answer(
        "GET /api/tms/positions",
        200,
        r#"[{"vehicle":"v1","pos":{"lat":51.5,"lng":-0.12},"speed":42.0,"ts":0}]"#,
    );
    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    apply(&viewer, &modules(), Msg::Module(Rc::new(OverviewMsg::Load)));
    let ui = render(&viewer, "/tms");
    let text = all_text(&ui);
    assert!(text.contains("AB12 CDE, Active."), "{text}");
    assert!(text.contains("FG34 HIJ, Idle."), "{text}");
    assert!(
        text.contains("AB12 CDE: 51.50000, -0.12000, 42 km/h, last seen"),
        "{text}"
    );
    assert!(
        text.contains("stale"),
        "a position from the epoch is marked stale: {text}"
    );
    assert_accessible(&ui);
    assert_eq!(server.requests("GET /api/tms/positions").len(), 1);

    apply(
        &viewer,
        &modules(),
        Msg::Module(Rc::new(OverviewMsg::Refresh)),
    );
    assert_eq!(
        server.requests("GET /api/tms/positions").len(),
        2,
        "refresh reads the feed again"
    );
    assert_eq!(
        server.requests("GET /api/tms/vehicles").len(),
        1,
        "refresh does not reload the vehicles"
    );
}

#[test]
fn a_project_draws_its_burn_chart_from_the_series_under_its_own_route() {
    use tpt_app_erp_psa::project::ProjectMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/psa/projects/p1",
        200,
        r#"{"id":"p1","name":"Refit","client":"acme","owner":"ana","billing":"TimeAndMaterials","budget":{"amount":"10000","currency":"USD"},"rates":[],"members":[],"active":true}"#,
    );
    server.answer(
        "GET /api/psa/projects/p1/budget",
        200,
        r#"{"budget":{"amount":"10000","currency":"USD"},"actual":{"amount":"1000.00","currency":"USD"},"remaining":{"amount":"9000.00","currency":"USD"}}"#,
    );
    server.answer(
        "GET /api/psa/projects/p1/budget/series",
        200,
        r#"{"budget":{"amount":"10000","currency":"USD"},"points":[{"date":"2026-12-01","actual":{"amount":"400.00","currency":"USD"}},{"date":"2026-12-02","actual":{"amount":"1000.00","currency":"USD"}}]}"#,
    );
    server.answer("GET /api/psa/tasks", 200, r#"{"tasks":[]}"#);
    let consultant = signed_in(
        &server,
        r#"{"sub":"c","tenant":"acme","roles":["consultant"]}"#,
    );
    apply(
        &consultant,
        &modules(),
        Msg::Module(Rc::new(ProjectMsg::Load("p1".into()))),
    );
    let text = all_text(&render(&consultant, "/psa/projects/p1"));
    assert!(text.contains("Cumulative cost"), "{text}");
    assert!(
        text.contains("1000.00"),
        "the last cumulative cost is in the chart's table: {text}"
    );
    assert!(text.contains("10.0 percent used"), "{text}");
    assert_accessible(&render(&consultant, "/psa/projects/p1"));

    // A project with no cost yet says so instead of drawing an empty chart.
    server.answer(
        "GET /api/psa/projects/p2",
        200,
        r#"{"id":"p2","name":"Dock","client":"acme","owner":"ana","billing":"Fixed","budget":{"amount":"5","currency":"USD"},"rates":[],"members":[],"active":true}"#,
    );
    server.answer(
        "GET /api/psa/projects/p2/budget",
        200,
        r#"{"budget":{"amount":"5","currency":"USD"},"actual":{"amount":"0","currency":"USD"},"remaining":{"amount":"5","currency":"USD"}}"#,
    );
    server.answer(
        "GET /api/psa/projects/p2/budget/series",
        200,
        r#"{"budget":{"amount":"5","currency":"USD"},"points":[]}"#,
    );
    apply(
        &consultant,
        &modules(),
        Msg::Module(Rc::new(ProjectMsg::Load("p2".into()))),
    );
    assert!(
        all_text(&render(&consultant, "/psa/projects/p2")).contains("No cost has been recorded")
    );
}

#[test]
fn a_finance_user_sees_the_ready_projects_and_bills_one_then_the_list_reloads() {
    use tpt_app_erp_psa::billing::BillingMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/psa/billing/ready",
        200,
        r#"{"ready":[{"project":"p1","name":"Refit","billing":"TimeAndMaterials","amount":{"amount":"480.00","currency":"USD"},"entries":3,"expenses":1}],"blocked":[{"project":"p3","name":"Dock","reason":"ben has no rate on this project"}]}"#,
    );
    server.answer("POST /api/psa/projects/p1/bill", 201, r#"{"id":"i1"}"#);
    let finance = signed_in(
        &server,
        r#"{"sub":"f","tenant":"acme","roles":["finance"]}"#,
    );
    apply(&finance, &modules(), Msg::Module(Rc::new(BillingMsg::Load)));
    let text = all_text(&render(&finance, "/psa/billing"));
    assert!(
        text.contains("Refit: 480.00 USD for 3 time entries and 1 expenses."),
        "{text}"
    );
    assert!(
        text.contains("Dock: ben has no rate on this project"),
        "{text}"
    );
    assert_accessible(&render(&finance, "/psa/billing"));

    apply(
        &finance,
        &modules(),
        Msg::Module(Rc::new(BillingMsg::Bill {
            id: "p1".into(),
            name: "Refit".into(),
        })),
    );
    assert_eq!(server.requests("POST /api/psa/projects/p1/bill").len(), 1);
    assert_eq!(
        server.requests("GET /api/psa/billing/ready").len(),
        2,
        "the list is read again after the bill"
    );
    assert!(all_text(&render(&finance, "/psa/billing")).contains("Raised the bill for Refit."));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/psa/billing")).contains("Not allowed"));
}

#[test]
fn the_wip_board_loads_every_unit_from_the_server_and_a_unit_opens_by_id() {
    use tpt_app_erp_mes::board::BoardMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/mes/wip",
        200,
        r#"{"units":[{"id":"u1","state":"Raw","rework_count":0,"terminal":false},{"id":"u2","state":"Welded","rework_count":1,"terminal":false}]}"#,
    );
    let operator = signed_in(
        &server,
        r#"{"sub":"o","tenant":"acme","roles":["operator"]}"#,
    );
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(BoardMsg::Refresh)),
    );
    assert_eq!(server.requests("GET /api/mes/wip").len(), 1);
    let text = all_text(&render(&operator, "/mes/wip"));
    assert!(text.contains("Loaded 2 units."), "{text}");
    assert!(text.contains("Raw (1)"), "{text}");
    assert!(text.contains("Welded (1)"), "{text}");
    assert!(text.contains("Unit u2, rework cycles 1."), "{text}");
    assert_accessible(&render(&operator, "/mes/wip"));
}

#[test]
fn a_batch_draws_its_growth_and_feed_charts_from_its_series_and_a_day_without_weight_is_left_out() {
    use tpt_app_erp_aqua::batch::BatchMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/aqua/batches/b1",
        200,
        r#"{"id":"b1","species":"Atlantic salmon","stocked_on":"2026-12-01","unit":"tank1","initial_count":5000,"count":4800,"mean_weight_g":"8.25","status":"growing"}"#,
    );
    server.answer(
        "GET /api/aqua/batches/b1/series",
        200,
        r#"{"batch":"b1","points":[{"date":"2026-12-01","mean_weight_g":"5.00","feed_kg":"0","deaths":0},{"date":"2026-12-03","mean_weight_g":null,"feed_kg":"12.5","deaths":2},{"date":"2026-12-05","mean_weight_g":"8.25","feed_kg":"20","deaths":3}]}"#,
    );
    server.answer(
        "GET /api/aqua/batches/b1/performance",
        200,
        r#"{"survival":"0.96","biomass_kg":"39.6","feed_kg":"20","feed_conversion":null,"specific_growth_pct_per_day":null}"#,
    );
    let technician = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["technician"]}"#,
    );
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(BatchMsg::Load("b1".into()))),
    );
    let text = all_text(&render(&technician, "/aqua/batches/b1"));
    assert!(text.contains("Growth and feed"), "{text}");
    assert!(text.contains("Mean weight (g)"), "{text}");
    assert!(text.contains("Feed given (kg, cumulative)"), "{text}");
    assert!(text.contains("Deaths (cumulative)"), "{text}");
    assert!(
        text.contains("8.25"),
        "the last weight is in the growth table: {text}"
    );
    assert!(!text.contains("No mean weight readings yet."), "{text}");
    assert_accessible(&render(&technician, "/aqua/batches/b1"));
}

#[test]
fn a_technician_logs_time_and_a_part_on_a_job_and_an_invalid_entry_sends_nothing() {
    use tpt_app_erp_fsm::log::LogMsg;
    let server = FakeServer::new();
    server.answer("POST /api/fsm/jobs/j1/time", 201, r#"{"ok":true}"#);
    server.answer("POST /api/fsm/jobs/j1/parts", 201, r#"{"ok":true}"#);
    let technician = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["technician"]}"#,
    );
    let typed = |field: &'static str, text: &str| {
        apply(
            &technician,
            &modules(),
            Msg::Module(Rc::new(LogMsg::Typed {
                field,
                text: text.into(),
            })),
        );
    };

    typed("start", "2026-12-15T11:00:00");
    typed("end", "2026-12-15T09:00:00");
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Time { id: "j1".into() })),
    );
    assert!(
        server.requests("POST /api/fsm/jobs/j1/time").is_empty(),
        "an end before the start is not sent"
    );
    assert!(all_text(&render(&technician, "/fsm/jobs/j1/log"))
        .contains("The end must be after the start."));

    typed("end", "2026-12-15T11:30:00");
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Time { id: "j1".into() })),
    );
    let time = server.requests("POST /api/fsm/jobs/j1/time");
    assert_eq!(time.len(), 1);
    let body = time[0].body.clone().unwrap_or_default();
    assert!(body.contains("\"start\":\"2026-12-15T11:00:00\""), "{body}");
    assert!(body.contains("\"end\":\"2026-12-15T11:30:00\""), "{body}");
    assert!(
        all_text(&render(&technician, "/fsm/jobs/j1/log")).contains("Recorded the time on site.")
    );

    typed("sku", "PUMP-2");
    typed("quantity", "0");
    typed("unit_price", "120.00");
    typed("unit_cost", "80");
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Part { id: "j1".into() })),
    );
    assert!(
        server.requests("POST /api/fsm/jobs/j1/parts").is_empty(),
        "a zero quantity is not sent"
    );

    typed("quantity", "2");
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Part { id: "j1".into() })),
    );
    let parts = server.requests("POST /api/fsm/jobs/j1/parts");
    assert_eq!(parts.len(), 1);
    assert!(parts[0].body.clone().unwrap_or_default().contains("PUMP-2"));
    assert_accessible(&render(&technician, "/fsm/jobs/j1/log"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/fsm/jobs/j1/log")).contains("Not allowed"));
}

#[test]
fn an_accountant_runs_a_period_once_and_a_second_run_is_refused_by_the_server() {
    use tpt_app_erp_fa::depreciation::DepreciationMsg;
    let server = FakeServer::new();
    server.answer("POST /api/fa/depreciation-runs", 201, r#"{"ok":true}"#);
    let accountant = signed_in(
        &server,
        r#"{"sub":"a","tenant":"acme","roles":["accountant"]}"#,
    );
    let type_period = |text: &str| {
        apply(
            &accountant,
            &modules(),
            Msg::Module(Rc::new(DepreciationMsg::Typed(text.into()))),
        );
    };
    let run = || {
        apply(
            &accountant,
            &modules(),
            Msg::Module(Rc::new(DepreciationMsg::Run)),
        );
    };

    type_period("2026-13");
    run();
    assert!(
        server.requests("POST /api/fa/depreciation-runs").is_empty(),
        "a month that is not real is not sent"
    );
    assert!(
        all_text(&render(&accountant, "/fa/depreciation")).contains("Enter the period as YYYY-MM")
    );

    type_period("2026-12");
    run();
    let sent = server.requests("POST /api/fa/depreciation-runs");
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].body.clone().unwrap_or_default(),
        r#"{"period":"2026-12"}"#
    );
    assert!(all_text(&render(&accountant, "/fa/depreciation"))
        .contains("Ran depreciation for 2026-12."));
    assert_accessible(&render(&accountant, "/fa/depreciation"));

    server.answer(
        "POST /api/fa/depreciation-runs",
        409,
        r#"{"error":"period 2026-12 has already run"}"#,
    );
    run();
    assert!(all_text(&render(&accountant, "/fa/depreciation"))
        .contains("period 2026-12 has already run"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/fa/depreciation")).contains("Not allowed"));
}

#[test]
fn a_scale_operator_records_a_manual_gross_weight_and_the_ticket_list_reloads() {
    use tpt_app_erp_scrap::weigh::WeighMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/scrap/tickets",
        200,
        r#"{"tickets":[{"id":"t1","status":"Open","gross":null,"tare":null,"net":null,"lines":[]}]}"#,
    );
    server.answer(
        "POST /api/scrap/tickets/t1/weigh",
        200,
        r#"{"id":"t1","status":"Open"}"#,
    );
    let operator = signed_in(
        &server,
        r#"{"sub":"o","tenant":"acme","roles":["scale_operator"]}"#,
    );
    let type_field = |field: &'static str, text: &str| {
        apply(
            &operator,
            &modules(),
            Msg::Module(Rc::new(WeighMsg::Typed {
                field,
                text: text.into(),
            })),
        );
    };
    apply(&operator, &modules(), Msg::Module(Rc::new(WeighMsg::Load)));
    assert!(all_text(&render(&operator, "/scrap/weigh")).contains("Ticket t1, Open"));

    type_field("ticket", "t1");
    type_field("kilograms", "1250.5");
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(WeighMsg::Send { kind: "gross" })),
    );
    assert!(
        server
            .requests("POST /api/scrap/tickets/t1/weigh")
            .is_empty(),
        "a manual weight needs a reason"
    );

    type_field("reason", "scale display down");
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(WeighMsg::Send { kind: "gross" })),
    );
    let sent = server.requests("POST /api/scrap/tickets/t1/weigh");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"kind\":\"gross\"") && body.contains("\"source\":\"manual\""),
        "{body}"
    );
    assert_eq!(
        server.requests("GET /api/scrap/tickets").len(),
        2,
        "the list is read again after the weight"
    );
    assert!(all_text(&render(&operator, "/scrap/weigh")).contains("Recorded the weight."));
    assert_accessible(&render(&operator, "/scrap/weigh"));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/scrap/weigh")).contains("Not allowed"));
}

#[test]
fn a_machine_oee_shows_its_figures_and_an_operator_records_a_run_that_is_checked_first() {
    use tpt_app_erp_mes::oee::OeeMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/mes/machines/m1/oee",
        200,
        r#"{"availability":0.9,"performance":0.8,"quality":0.95,"oee":0.684}"#,
    );
    server.answer(
        "PUT /api/mes/machines/m1/run",
        200,
        r#"{"availability":0.9,"performance":0.8,"quality":0.95,"oee":0.684}"#,
    );
    let operator = signed_in(
        &server,
        r#"{"sub":"o","tenant":"acme","roles":["operator"]}"#,
    );
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(OeeMsg::Load("m1".into()))),
    );
    let text = all_text(&render(&operator, "/mes/machines/m1/oee"));
    assert!(text.contains("OEE 68.4 percent."), "{text}");
    assert!(text.contains("Record run"), "{text}");
    assert_accessible(&render(&operator, "/mes/machines/m1/oee"));

    let typed = |field: &'static str, text: &str| {
        apply(
            &operator,
            &modules(),
            Msg::Module(Rc::new(OeeMsg::Typed {
                field,
                text: text.into(),
            })),
        );
    };
    typed("planned", "28800");
    typed("run", "25000");
    typed("ideal", "30");
    typed("total", "800");
    typed("good", "900");
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(OeeMsg::Record {
            machine: "m1".into(),
        })),
    );
    assert!(
        server.requests("PUT /api/mes/machines/m1/run").is_empty(),
        "good above total is not sent"
    );

    typed("good", "760");
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(OeeMsg::Record {
            machine: "m1".into(),
        })),
    );
    assert_eq!(server.requests("PUT /api/mes/machines/m1/run").len(), 1);
    assert_eq!(
        server.requests("GET /api/mes/machines/m1/oee").len(),
        2,
        "the figures are read again"
    );

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    apply(
        &viewer,
        &modules(),
        Msg::Module(Rc::new(OeeMsg::Load("m1".into()))),
    );
    let viewed = all_text(&render(&viewer, "/mes/machines/m1/oee"));
    assert!(viewed.contains("OEE 68.4 percent."), "{viewed}");
    assert!(
        !viewed.contains("Record run"),
        "a viewer does not see the run form: {viewed}"
    );
}

#[test]
fn a_technician_records_a_sign_off_reference_and_an_empty_one_sends_nothing() {
    use tpt_app_erp_fsm::log::LogMsg;
    let server = FakeServer::new();
    server.answer("POST /api/fsm/jobs/j1/signoff", 200, r#"{"id":"j1"}"#);
    let technician = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["technician"]}"#,
    );
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Signoff { id: "j1".into() })),
    );
    assert!(server.requests("POST /api/fsm/jobs/j1/signoff").is_empty());
    assert!(all_text(&render(&technician, "/fsm/jobs/j1/log")).contains("Enter the reference"));

    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Typed {
            field: "signature",
            text: "photo-8841".into(),
        })),
    );
    apply(
        &technician,
        &modules(),
        Msg::Module(Rc::new(LogMsg::Signoff { id: "j1".into() })),
    );
    let sent = server.requests("POST /api/fsm/jobs/j1/signoff");
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].body.clone().unwrap_or_default(),
        r#"{"signature":"photo-8841"}"#
    );
    assert!(all_text(&render(&technician, "/fsm/jobs/j1/log")).contains("Recorded the sign-off."));
}

#[test]
fn the_rent_calendar_draws_each_booking_on_its_resource_and_a_cancelled_one_is_left_out() {
    use tpt_app_erp_rent::calendar::CalendarMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/rent/resources",
        200,
        r#"{"resources":[{"id":"r1","name":"Kayak 1"},{"id":"r2","name":"Kayak 2"}]}"#,
    );
    server.answer(
        "GET /api/rent/bookings",
        200,
        r#"{"bookings":[{"id":"b1","resource":"r1","start":"2026-12-16T09:00:00Z","end":"2026-12-18T17:00:00Z","status":"Confirmed"},{"id":"b2","resource":"r2","start":"2026-12-16T09:00:00Z","end":"2026-12-17T09:00:00Z","status":"Cancelled"}]}"#,
    );
    let agent = signed_in(&server, r#"{"sub":"a","tenant":"acme","roles":["agent"]}"#);
    apply(
        &agent,
        &modules(),
        Msg::Module(Rc::new(CalendarMsg::Typed("2026-12-15".into()))),
    );
    apply(&agent, &modules(), Msg::Module(Rc::new(CalendarMsg::Load)));
    let page = render(&agent, "/rent/calendar");
    let text = all_text(&page);
    assert!(text.contains("From 2026-12-15."), "{text}");
    let grid = grid_rows(&page).concat().join(" | ");
    assert!(grid.contains("Booking b1, Confirmed"), "{grid}");
    assert!(
        !grid.contains("b2"),
        "a cancelled booking is not drawn: {grid}"
    );
    assert_accessible(&page);

    let outsider = signed_in(&server, r#"{"sub":"x","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&outsider, "/rent/calendar")).contains("Not allowed"));
}

#[test]
fn an_inspector_marks_each_item_saves_the_answers_and_completes_the_inspection() {
    use tpt_app_erp_qms::runner::RunnerMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/qms/inspections/i1",
        200,
        r#"{"id":"i1","subject":"Hull 7","status":"Open","outcome":null,"items":[{"index":0,"text":"Seal intact","kind":"pass_fail","result":null},{"index":1,"text":"Torque","kind":"number","min":"10","max":"12","result":null}]}"#,
    );
    server.answer("PUT /api/qms/inspections/i1", 200, r#"{"id":"i1"}"#);
    server.answer(
        "POST /api/qms/inspections/i1/complete",
        200,
        r#"{"id":"i1","status":"Completed"}"#,
    );
    let inspector = signed_in(
        &server,
        r#"{"sub":"i","tenant":"acme","roles":["inspector"]}"#,
    );
    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Load("i1".into()))),
    );
    let page = render(&inspector, "/qms/inspections/i1/run");
    let text = all_text(&page);
    assert!(text.contains("Subject: Hull 7. Status: Open."), "{text}");
    assert!(
        text.contains("Pass item 1") && text.contains("Fail item 1"),
        "{text}"
    );
    assert_accessible(&page);

    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Mark {
            item: 0,
            pass: true,
        })),
    );
    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Typed {
            item: 1,
            text: "eleven".into(),
        })),
    );
    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Save { id: "i1".into() })),
    );
    assert!(
        server.requests("PUT /api/qms/inspections/i1").is_empty(),
        "a number that is not a number is not sent"
    );

    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Typed {
            item: 1,
            text: "11.5".into(),
        })),
    );
    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Save { id: "i1".into() })),
    );
    let saved = server.requests("PUT /api/qms/inspections/i1");
    assert_eq!(saved.len(), 1);
    let body = saved[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"item\":0,\"pass\":true") && body.contains("\"value\":\"11.5\""),
        "{body}"
    );
    assert_eq!(
        server.requests("GET /api/qms/inspections/i1").len(),
        2,
        "the inspection is read again after saving"
    );

    apply(
        &inspector,
        &modules(),
        Msg::Module(Rc::new(RunnerMsg::Complete { id: "i1".into() })),
    );
    assert_eq!(
        server
            .requests("POST /api/qms/inspections/i1/complete")
            .len(),
        1
    );

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/qms/inspections/i1/run")).contains("Not allowed"));
}

#[test]
fn an_asset_shows_its_breakdown_downtime_and_its_depreciation_schedule_only_under_its_own_route() {
    use tpt_app_erp_cmms::downtime::DowntimeMsg;
    use tpt_app_erp_fa::schedule::ScheduleMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/cmms/assets/a1/downtime",
        200,
        r#"{"events":[{"work_order":"wo1","started_at":"2026-12-01T08:00:00Z","completed_at":"2026-12-01T10:30:00Z","hours":"2.50"}],"total_hours":"2.50"}"#,
    );
    server.answer(
        "GET /api/fa/assets/f1/schedule",
        200,
        r#"{"periods":[{"period":"2026-12","depreciation":{"amount":"250.00","currency":"USD"},"accumulated":{"amount":"250.00","currency":"USD"},"net":{"amount":"9750.00","currency":"USD"}}]}"#,
    );
    let planner = signed_in(
        &server,
        r#"{"sub":"p","tenant":"acme","roles":["planner"]}"#,
    );
    apply(
        &planner,
        &modules(),
        Msg::Module(Rc::new(DowntimeMsg::Load("a1".into()))),
    );
    let downtime = all_text(&render(&planner, "/cmms/assets/a1/downtime"));
    assert!(
        downtime.contains("Total downtime 2.50 hours."),
        "{downtime}"
    );
    assert!(
        downtime.contains("Work order wo1: from 2026-12-01T08:00:00Z"),
        "{downtime}"
    );
    assert!(!all_text(&render(&planner, "/cmms/assets/a2/downtime")).contains("Total downtime"));
    assert_accessible(&render(&planner, "/cmms/assets/a1/downtime"));

    let accountant = signed_in(
        &server,
        r#"{"sub":"a","tenant":"acme","roles":["accountant"]}"#,
    );
    apply(
        &accountant,
        &modules(),
        Msg::Module(Rc::new(ScheduleMsg::Load("f1".into()))),
    );
    let schedule = all_text(&render(&accountant, "/fa/assets/f1/schedule"));
    assert!(schedule.contains("Period 2026-12: charge 250.00 USD, accumulated 250.00 USD, net book value 9,750.00 USD."), "{schedule}");
    assert_accessible(&render(&accountant, "/fa/assets/f1/schedule"));
}

#[test]
fn invoicing_admin_sees_the_subscriptions_counted_by_status_and_filters_them_on_the_choice() {
    use tpt_app_erp_subs::status::StatusMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/subs/subscriptions",
        200,
        r#"{"subscriptions":[{"id":"s1","customer":"acme","plan":"p1","status":"Active","next_bill":"2027-01-01"},{"id":"s2","customer":"beta","plan":"p1","status":"Paused","next_bill":"2027-02-01"},{"id":"s3","customer":"gamma","plan":"p2","status":"Active","next_bill":"2027-03-01"}]}"#,
    );
    let admin = signed_in(
        &server,
        r#"{"sub":"b","tenant":"acme","roles":["invoicing_admin"]}"#,
    );
    apply(&admin, &modules(), Msg::Module(Rc::new(StatusMsg::Load)));
    let page = render(&admin, "/subs/status");
    let text = all_text(&page);
    assert!(
        text.contains("Counts: Trial 0, Active 2, Paused 1, PastDue 0, Cancelled 0."),
        "{text}"
    );
    assert!(text.contains("customer beta"), "{text}");
    assert_accessible(&page);

    apply(
        &admin,
        &modules(),
        Msg::Module(Rc::new(StatusMsg::Pick("Paused".into()))),
    );
    let shown = all_text(&render(&admin, "/subs/status"));
    assert!(
        shown.contains("customer beta") && !shown.contains("customer acme"),
        "{shown}"
    );

    let support = signed_in(
        &server,
        r#"{"sub":"u","tenant":"acme","roles":["support"]}"#,
    );
    assert!(all_text(&render(&support, "/subs/status")).contains("Not allowed"));
}

#[test]
fn a_brew_vessel_board_shows_each_vessel_with_its_fill_and_batch() {
    use tpt_app_erp_brew::board::BoardMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/brew/vessels",
        200,
        r#"{"vessels":[{"id":"v1","name":"FV-1","kind":"tank","capacity_litres":"1000","content_litres":"250","batch":"b7"},{"id":"v2","name":"BT-3","kind":"barrel","capacity_litres":"225","content_litres":"0","batch":null}]}"#,
    );
    let cellar = signed_in(&server, r#"{"sub":"c","tenant":"acme","roles":["cellar"]}"#);
    apply(&cellar, &modules(), Msg::Module(Rc::new(BoardMsg::Load)));
    let text = all_text(&render(&cellar, "/brew/board"));
    assert!(text.contains("2 vessels, 1 empty."), "{text}");
    assert!(text.contains("250 of 1000 litres (25% full)."), "{text}");
    assert!(text.contains("Holds batch b7."), "{text}");
    assert!(text.contains("Empty."), "{text}");
    assert_accessible(&render(&cellar, "/brew/board"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/brew/board")).contains("Not allowed"));
}

#[test]
fn an_outbound_ticket_opens_for_a_vehicle_and_the_outbound_list_shows_it() {
    use tpt_app_erp_scrap::outbound::OutboundMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/scrap/tickets",
        200,
        r#"{"tickets":[{"id":"t1","status":"open","direction":"in","vehicle":"X","gross":null,"tare":null,"net":null},{"id":"t9","status":"open","direction":"out","vehicle":"AB-123","gross":null,"tare":null,"net":null}]}"#,
    );
    server.answer("POST /api/scrap/tickets", 201, r#"{"id":"t9"}"#);
    let operator = signed_in(
        &server,
        r#"{"sub":"o","tenant":"acme","roles":["scale_operator"]}"#,
    );
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(OutboundMsg::Typed("AB-123".into()))),
    );
    apply(
        &operator,
        &modules(),
        Msg::Module(Rc::new(OutboundMsg::Open)),
    );
    let sent = server.requests("POST /api/scrap/tickets");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"direction\":\"out\"") && body.contains("\"vehicle\":\"AB-123\""),
        "{body}"
    );
    let text = all_text(&render(&operator, "/scrap/outbound"));
    assert!(text.contains("Opened outbound ticket t9."), "{text}");
    assert!(text.contains("Ticket t9, open, vehicle AB-123"), "{text}");
    assert!(
        !text.contains("Ticket t1"),
        "inbound tickets are not listed: {text}"
    );
    assert_accessible(&render(&operator, "/scrap/outbound"));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/scrap/outbound")).contains("Not allowed"));
}

#[test]
fn the_nursery_map_shows_each_locations_plants_and_the_unplaced_batches() {
    use tpt_app_erp_nurs::map::MapMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/nurs/locations",
        200,
        r#"{"locations":[{"id":"L1","name":"Bench 1","kind":"bench","capacity":100},{"id":"L2","name":"Bay A","kind":"bay","capacity":0}]}"#,
    );
    server.answer(
        "GET /api/nurs/batches",
        200,
        r#"{"batches":[{"id":"b1","variety":"Rosemary","count":40,"stage":"growing","location":"L1"},{"id":"b2","variety":"Thyme","count":10,"stage":"potted","location":null}]}"#,
    );
    let grower = signed_in(&server, r#"{"sub":"g","tenant":"acme","roles":["grower"]}"#);
    apply(&grower, &modules(), Msg::Module(Rc::new(MapMsg::Load)));
    let text = all_text(&render(&grower, "/nurs/map"));
    assert!(text.contains("40 of 100 plants (40% full)."), "{text}");
    assert!(
        text.contains("Batch b1 (Rosemary), 40 plants, growing."),
        "{text}"
    );
    assert!(text.contains("Bay A"), "{text}");
    assert!(text.contains("No batches on this location."), "{text}");
    assert!(
        text.contains("Batch b2 (Thyme), 10 plants, potted."),
        "{text}"
    );
    assert_accessible(&render(&grower, "/nurs/map"));

    let outsider = signed_in(
        &server,
        r#"{"sub":"x","tenant":"acme","roles":["outsider"]}"#,
    );
    assert!(all_text(&render(&outsider, "/nurs/map")).contains("Not allowed"));
}

#[test]
fn a_rental_booking_is_sent_only_after_a_free_check_for_the_same_window() {
    use tpt_app_erp_rent::book::BookMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/rent/availability?resource=van-1&from=2026-12-20T09%3A00%3A00Z&to=2026-12-21T09%3A00%3A00Z",
        200,
        r#"{"free":true,"conflicts":[]}"#,
    );
    server.answer(
        "GET /api/rent/availability?resource=van-1&from=2026-12-20T09%3A00%3A00Z&to=2026-12-20T18%3A00%3A00Z",
        200,
        r#"{"free":false,"conflicts":[{"id":"b3","customer":"C2","start":"2026-12-20T10:00:00Z","end":"2026-12-20T12:00:00Z","status":"confirmed"}]}"#,
    );
    server.answer("POST /api/rent/bookings", 201, r#"{"id":"b9"}"#);
    let agent = signed_in(&server, r#"{"sub":"a","tenant":"acme","roles":["agent"]}"#);
    let type_field = |field: &'static str, text: &str| {
        apply(
            &agent,
            &modules(),
            Msg::Module(Rc::new(BookMsg::Typed {
                field,
                text: text.into(),
            })),
        );
    };
    let send = |msg: BookMsg| apply(&agent, &modules(), Msg::Module(Rc::new(msg)));
    type_field("resource", "van-1");
    type_field("customer", "C1");
    type_field("start", "2026-12-20T09:00:00Z");
    type_field("end", "2026-12-21T09:00:00Z");

    send(BookMsg::Book);
    assert!(server.requests("POST /api/rent/bookings").is_empty());
    assert!(all_text(&render(&agent, "/rent/book"))
        .contains("Check that the resource is free for this window before booking."),);

    send(BookMsg::Check);
    assert!(
        all_text(&render(&agent, "/rent/book")).contains("The resource is free in that window.")
    );
    assert_accessible(&render(&agent, "/rent/book"));
    send(BookMsg::Book);
    let sent = server.requests("POST /api/rent/bookings");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"resource\":\"van-1\"") && body.contains("\"customer\":\"C1\""),
        "{body}"
    );
    assert!(all_text(&render(&agent, "/rent/book")).contains("Booked."));

    type_field("end", "2026-12-20T18:00:00Z");
    send(BookMsg::Check);
    let text = all_text(&render(&agent, "/rent/book"));
    assert!(text.contains("1 booking(s) overlap that window."), "{text}");
    send(BookMsg::Book);
    assert_eq!(
        server.requests("POST /api/rent/bookings").len(),
        1,
        "a clash is not sent"
    );

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/rent/book")).contains("Not allowed"));
}

#[test]
fn the_occupancy_calendar_draws_each_unit_with_its_active_leases() {
    use tpt_app_erp_re::occupancy::OccupancyMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/re/units",
        200,
        r#"{"units":[{"id":"u1","label":"Flat 1"},{"id":"u2","label":"Flat 2"}]}"#,
    );
    server.answer(
        "GET /api/re/leases",
        200,
        r#"{"leases":[{"id":"l1","unit":"u1","start":"2026-12-16","end":"2026-12-18","status":"Active"},{"id":"l2","unit":"u2","start":"2026-12-16","end":"2026-12-18","status":"Draft"}]}"#,
    );
    let manager = signed_in(
        &server,
        r#"{"sub":"m","tenant":"acme","roles":["property_manager"]}"#,
    );
    apply(
        &manager,
        &modules(),
        Msg::Module(Rc::new(OccupancyMsg::Typed("2026-12-15".into()))),
    );
    apply(
        &manager,
        &modules(),
        Msg::Module(Rc::new(OccupancyMsg::Load)),
    );
    let text = all_text(&render(&manager, "/re/occupancy"));
    assert!(text.contains("From 2026-12-15."), "{text}");
    let rows: Vec<String> = grid_rows(&render(&manager, "/re/occupancy"))
        .iter()
        .map(|row| row.join(" "))
        .collect();
    assert!(
        rows.iter()
            .any(|row| row.starts_with("Flat 1") && row.contains("Lease l1, Active")),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|row| row.starts_with("Flat 2") && !row.contains("Lease")),
        "{rows:?}"
    );
    assert_accessible(&render(&manager, "/re/occupancy"));

    let tenant = signed_in(&server, r#"{"sub":"t","tenant":"acme","roles":["tenant"]}"#);
    assert!(all_text(&render(&tenant, "/re/occupancy")).contains("Not allowed"));
}

#[test]
fn a_batch_readings_screen_charts_each_field_under_its_own_route() {
    use tpt_app_erp_brew::batch_chart::BatchChartMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/brew/batches/b7",
        200,
        r#"{"id":"b7","readings":[{"gravity":"1.050","ph":"5.2","temperature":"18"},{"gravity":"1.040","ph":null,"temperature":"18.5"}]}"#,
    );
    let cellar = signed_in(&server, r#"{"sub":"c","tenant":"acme","roles":["cellar"]}"#);
    apply(
        &cellar,
        &modules(),
        Msg::Module(Rc::new(BatchChartMsg::Load("b7".into()))),
    );
    let text = all_text(&render(&cellar, "/brew/batches/b7/chart"));
    assert!(text.contains("Batch readings"), "{text}");
    assert!(
        text.contains("Gravity") && text.contains("Temperature"),
        "{text}"
    );
    assert!(!text.contains("No Gravity readings"), "{text}");
    assert_accessible(&render(&cellar, "/brew/batches/b7/chart"));
    assert!(!all_text(&render(&cellar, "/brew/batches/b8/chart")).contains("Gravity"));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/brew/batches/b7/chart")).contains("Not allowed"));
}

#[test]
fn the_handheld_round_moves_one_batch_at_a_time_and_records_on_the_shown_batch() {
    use tpt_app_erp_aqua::daily::{DailyMsg, Entry, Record};
    use tpt_app_erp_aqua::handheld::RoundMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/aqua/batches",
        200,
        r#"{"batches":[{"id":"b1","species":"Atlantic salmon","count":4800,"mean_weight_g":"312.5","status":"growing"},{"id":"b2","species":"Rainbow trout","count":900,"mean_weight_g":"210","status":"growing"}]}"#,
    );
    server.answer("POST /api/aqua/batches/b2/feed", 201, r#"{"ok":true}"#);
    let tech = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["technician"]}"#,
    );
    let send = |msg: Msg| apply(&tech, &modules(), msg);
    send(Msg::Module(Rc::new(RoundMsg::Load)));
    let text = all_text(&render(&tech, "/aqua/round"));
    assert!(
        text.contains("Batch 1 of 2: b1, Atlantic salmon."),
        "{text}"
    );
    assert_accessible(&render(&tech, "/aqua/round"));

    send(Msg::Module(Rc::new(RoundMsg::Next)));
    send(Msg::Module(Rc::new(RoundMsg::Next)));
    let text = all_text(&render(&tech, "/aqua/round"));
    assert!(
        text.contains("Batch 2 of 2: b2, Rainbow trout."),
        "a second Next stays on the last batch: {text}"
    );

    send(Msg::Module(Rc::new(DailyMsg::Typed {
        batch: "b2".into(),
        entry: Entry::Feed,
        text: "7".into(),
    })));
    send(Msg::Module(Rc::new(DailyMsg::Record {
        batch: "b2".into(),
        record: Record::Feed,
    })));
    let sent = server.requests("POST /api/aqua/batches/b2/feed");
    assert_eq!(sent.len(), 1);
    assert!(sent[0]
        .body
        .clone()
        .unwrap_or_default()
        .contains("\"kilograms\":\"7\""));

    send(Msg::Module(Rc::new(RoundMsg::Previous)));
    assert!(all_text(&render(&tech, "/aqua/round")).contains("Batch 1 of 2: b1"));

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/aqua/round")).contains("Not allowed"));
}

#[test]
fn the_grower_round_records_a_loss_and_moves_the_batch_on_screen() {
    use tpt_app_erp_nurs::round::RoundMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/nurs/batches",
        200,
        r#"{"batches":[{"id":"b1","variety":"Rosemary","count":40,"stage":"growing","location":"L1"},{"id":"b2","variety":"Thyme","count":12,"stage":"potted","location":null}]}"#,
    );
    server.answer(
        "GET /api/nurs/locations",
        200,
        r#"{"locations":[{"id":"L1","name":"Bench 1"},{"id":"L2","name":"Bay A"}]}"#,
    );
    server.answer("POST /api/nurs/batches/b1/loss", 201, r#"{"id":"b1"}"#);
    server.answer("POST /api/nurs/batches/b1/move", 200, r#"{"id":"b1"}"#);
    let grower = signed_in(&server, r#"{"sub":"g","tenant":"acme","roles":["grower"]}"#);
    let send = |msg: RoundMsg| apply(&grower, &modules(), Msg::Module(Rc::new(msg)));
    send(RoundMsg::Load);
    let text = all_text(&render(&grower, "/nurs/round"));
    assert!(text.contains("Batch 1 of 2: b1 (Rosemary)."), "{text}");
    assert!(text.contains("40 plants, growing, on L1."), "{text}");
    assert_accessible(&render(&grower, "/nurs/round"));

    send(RoundMsg::Typed {
        field: "loss_count",
        text: "5".into(),
    });
    send(RoundMsg::Loss);
    assert!(
        server.requests("POST /api/nurs/batches/b1/loss").is_empty(),
        "a loss needs a reason"
    );
    send(RoundMsg::Typed {
        field: "loss_reason",
        text: "frost".into(),
    });
    send(RoundMsg::Loss);
    let sent = server.requests("POST /api/nurs/batches/b1/loss");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"count\":5") && body.contains("\"reason\":\"frost\""),
        "{body}"
    );
    assert!(all_text(&render(&grower, "/nurs/round")).contains("Recorded the loss."));

    send(RoundMsg::Typed {
        field: "move_to",
        text: "L2".into(),
    });
    send(RoundMsg::Move);
    let moved = server.requests("POST /api/nurs/batches/b1/move");
    assert_eq!(moved.len(), 1);
    assert!(moved[0]
        .body
        .clone()
        .unwrap_or_default()
        .contains("\"to_location\":\"L2\""));
    assert!(all_text(&render(&grower, "/nurs/round")).contains("Moved the batch."));

    let sales = signed_in(&server, r#"{"sub":"s","tenant":"acme","roles":["sales"]}"#);
    assert!(all_text(&render(&sales, "/nurs/round")).contains("Not allowed"));
}

#[test]
fn a_receipt_retried_after_a_failed_post_sends_the_same_client_reference() {
    use tpt_app_erp_proc::receive::ReceiveMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/proc/orders",
        200,
        r#"{"orders":[{"id":"o1","status":"Approved","supplier":"Acme Parts","expected":"2026-12-20","lines":[{"line":1,"item":"Bolt M8","qty":"100","received":"0"}]}]}"#,
    );
    server.answer(
        "POST /api/proc/orders/o1/receipts",
        500,
        r#"{"error":"try again"}"#,
    );
    let receiver = signed_in(
        &server,
        r#"{"sub":"w","tenant":"acme","roles":["receiver"]}"#,
    );
    let send = |msg: ReceiveMsg| apply(&receiver, &modules(), Msg::Module(Rc::new(msg)));
    send(ReceiveMsg::Load);
    send(ReceiveMsg::Typed {
        order: "o1".into(),
        field: "line".into(),
        text: "1".into(),
    });
    send(ReceiveMsg::Typed {
        order: "o1".into(),
        field: "qty".into(),
        text: "5".into(),
    });
    send(ReceiveMsg::Receive("o1".into()));
    server.answer(
        "POST /api/proc/orders/o1/receipts",
        201,
        r#"{"receipt":"r1"}"#,
    );
    send(ReceiveMsg::Receive("o1".into()));
    let sent = server.requests("POST /api/proc/orders/o1/receipts");
    assert_eq!(sent.len(), 2);
    let first = sent[0].body.clone().unwrap_or_default();
    let second = sent[1].body.clone().unwrap_or_default();
    assert!(first.contains("\"client_ref\":\"recv-o1-"), "{first}");
    assert_eq!(
        first.split("\"client_ref\":").nth(1),
        second.split("\"client_ref\":").nth(1),
        "a retry keeps its reference"
    );

    send(ReceiveMsg::Receive("o1".into()));
    let third = server.requests("POST /api/proc/orders/o1/receipts")[2]
        .body
        .clone()
        .unwrap_or_default();
    assert_ne!(
        third.split("\"client_ref\":").nth(1),
        second.split("\"client_ref\":").nth(1),
        "the next receipt, after one was accepted, has its own reference"
    );
}

#[test]
fn an_approver_sees_the_bank_change_queue_and_approves_a_pending_change() {
    use tpt_app_erp_ap::bank_changes::BankMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/ap/bank-changes",
        200,
        r#"{"pending":[{"id":"c1","vendor":"v1","bank_last4":"6819","requested_by":"pat","requested_at":"2026-12-15T09:00:00Z"}],"history":[]}"#,
    );
    server.answer(
        "POST /api/ap/vendors/v1/bank-change/approve",
        200,
        r#"{"vendor":"v1","bank_last4":"6819","approved_by":"sam"}"#,
    );
    let approver = signed_in(
        &server,
        r#"{"sub":"sam","tenant":"acme","roles":["approver"]}"#,
    );
    apply(&approver, &modules(), Msg::Module(Rc::new(BankMsg::Load)));
    let text = all_text(&render(&approver, "/ap/bank-changes"));
    assert!(
        text.contains("Vendor v1: account ending 6819, asked for by pat."),
        "{text}"
    );
    assert_accessible(&render(&approver, "/ap/bank-changes"));

    apply(
        &approver,
        &modules(),
        Msg::Module(Rc::new(BankMsg::Approve("v1".into()))),
    );
    assert_eq!(
        server
            .requests("POST /api/ap/vendors/v1/bank-change/approve")
            .len(),
        1
    );
    assert!(all_text(&render(&approver, "/ap/bank-changes")).contains("Approved the bank change."));

    let clerk = signed_in(
        &server,
        r#"{"sub":"c","tenant":"acme","roles":["ap_clerk"]}"#,
    );
    assert!(all_text(&render(&clerk, "/ap/bank-changes")).contains("Not allowed"));
}

#[test]
fn a_technician_sees_only_the_work_orders_the_server_returns_to_them() {
    use tpt_app_erp_cmms::my_work::MyWorkMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/cmms/work-orders",
        200,
        r#"{"work_orders":[{"id":"w1","description":"Replace belt","priority":"high","status":"Scheduled","asset":"a1"},{"id":"w2","description":"Grease bearings","priority":"low","status":"Completed","asset":"a2"}]}"#,
    );
    let tech = signed_in(
        &server,
        r#"{"sub":"t","tenant":"acme","roles":["technician"]}"#,
    );
    apply(&tech, &modules(), Msg::Module(Rc::new(MyWorkMsg::Load)));
    let text = all_text(&render(&tech, "/cmms/my-work"));
    assert!(text.contains("1 open, 2 in all."), "{text}");
    assert!(text.contains("Work order w1"), "{text}");
    assert!(
        text.contains("Replace belt. high priority, Scheduled, on a1."),
        "{text}"
    );
    assert_accessible(&render(&tech, "/cmms/my-work"));

    let requester = signed_in(
        &server,
        r#"{"sub":"r","tenant":"acme","roles":["requester"]}"#,
    );
    assert!(all_text(&render(&requester, "/cmms/my-work")).contains("Not allowed"));
}

#[test]
fn the_job_costing_shows_each_figure_and_says_when_the_job_is_over_budget() {
    use tpt_app_erp_con::costing::CostingMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/con/jobs/j1/costing",
        200,
        r#"{"budget":{"amount":"10000","currency":"USD"},"committed":{"amount":"2000","currency":"USD"},"actual":{"amount":"12500","currency":"USD"},"forecast":{"amount":"12500","currency":"USD"},"variance":{"amount":"-2500","currency":"USD"}}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"p","tenant":"acme","roles":["project_manager"]}"#,
    );
    apply(
        &state,
        &modules(),
        Msg::Module(Rc::new(CostingMsg::Load("j1".into()))),
    );
    let costing = render(&state, "/con/jobs/j1/costing");
    let text = all_text(&costing);
    assert!(text.contains("Budget 10,000.00 USD."), "{text}");
    assert!(
        text.contains("Committed in subcontracts 2,000.00 USD."),
        "{text}"
    );
    assert!(text.contains("Actual cost 12,500.00 USD."), "{text}");
    assert!(text.contains("Variance -2,500.00 USD."), "{text}");
    assert!(
        text.contains("This job is over budget: the forecast 12,500.00 USD is above the budget 10,000.00 USD."),
        "{text}"
    );
    assert_accessible(&costing);
}

#[test]
fn a_foreman_records_a_cost_and_is_told_when_the_job_is_over_budget() {
    use tpt_app_erp_con::costs::CostMsg;
    let server = FakeServer::new();
    server.answer(
        "POST /api/con/costs",
        201,
        r#"{"cost":{"id":"c1"},"over_budget":true}"#,
    );
    let foreman = signed_in(
        &server,
        r#"{"sub":"f","tenant":"acme","roles":["foreman"]}"#,
    );
    let typed = |field: &'static str, text: &str| {
        Msg::Module(Rc::new(CostMsg::Typed {
            field,
            text: text.to_string(),
        }))
    };
    apply(&foreman, &modules(), typed("job", "j1"));
    apply(&foreman, &modules(), typed("cost_code", "c1"));
    apply(&foreman, &modules(), typed("amount", "45.50"));
    apply(&foreman, &modules(), typed("date", "2026-12-15"));
    apply(&foreman, &modules(), Msg::Module(Rc::new(CostMsg::Send)));

    let sent = server.requests("POST /api/con/costs");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"amount\":\"45.50\""),
        "the amount is sent to the cent: {body}"
    );
    assert!(body.contains("\"cost_code\":\"c1\""), "{body}");
    let screen = render(&foreman, "/con/costs/new");
    assert!(
        all_text(&screen).contains("Recorded the cost. This job is now over its budget."),
        "{}",
        all_text(&screen)
    );
    assert_accessible(&screen);

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/con/costs/new")).contains("Not allowed"));
}

#[test]
fn a_cost_with_no_job_or_a_date_that_is_not_real_sends_nothing() {
    use tpt_app_erp_con::costs::CostMsg;
    let server = FakeServer::new();
    let foreman = signed_in(
        &server,
        r#"{"sub":"f","tenant":"acme","roles":["foreman"]}"#,
    );
    apply(
        &foreman,
        &modules(),
        Msg::Module(Rc::new(CostMsg::Typed {
            field: "amount",
            text: "10".into(),
        })),
    );
    apply(&foreman, &modules(), Msg::Module(Rc::new(CostMsg::Send)));
    assert!(server.requests("POST /api/con/costs").is_empty());
    assert!(all_text(&render(&foreman, "/con/costs/new")).contains("Enter the job id."));
}

#[test]
fn a_claim_offers_only_the_action_its_state_allows() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/con/claims/c1",
        200,
        r#"{"id":"c1","job":"j1","number":1,"date":"2026-12-01","gross_to_date":{"amount":"100","currency":"USD"},"previous_gross":{"amount":"0","currency":"USD"},"retention_held":{"amount":"5","currency":"USD"},"retention_this":{"amount":"5","currency":"USD"},"net_due":{"amount":"95","currency":"USD"},"status":"Draft","raised_by":"p","version":1}"#,
    );
    server.answer(
        "GET /api/con/claims/c2",
        200,
        r#"{"id":"c2","job":"j1","number":2,"date":"2026-12-02","gross_to_date":{"amount":"200","currency":"USD"},"previous_gross":{"amount":"100","currency":"USD"},"retention_held":{"amount":"10","currency":"USD"},"retention_this":{"amount":"5","currency":"USD"},"net_due":{"amount":"95","currency":"USD"},"status":"Certified","raised_by":"p","version":2}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"a","tenant":"acme","roles":["accounts","project_manager"]}"#,
    );
    let resource = tpt_app_erp_con::RESOURCES
        .iter()
        .find(|r| r.api == "/con/claims")
        .expect("con declares claims");
    let detail = |id: &str| resource.routes.detail.replace(":id", id);

    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "c1".into(),
        },
    );
    let draft = all_text(&render(&state, &detail("c1")));
    assert!(
        draft.contains("Issue"),
        "a draft claim can be issued: {draft}"
    );
    assert!(
        !draft.contains("Pay"),
        "a draft claim cannot be paid: {draft}"
    );

    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "c2".into(),
        },
    );
    let certified = all_text(&render(&state, &detail("c2")));
    assert!(
        certified.contains("Pay"),
        "a certified claim can be paid: {certified}"
    );
    assert!(!certified.contains("Issue"), "{certified}");
}

#[test]
fn a_dockmaster_finds_the_free_berths_for_a_vessel_requests_one_and_sees_its_quote() {
    use tpt_app_erp_marina::booking::BookingMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/marina/vessels",
        200,
        r#"{"vessels":[{"id":"v1","name":"Sea Breeze","registration":"NZ123","length":"10","beam":"3","draft":"1.5","owner":null}]}"#,
    );
    server.answer(
        "GET /api/marina/berths/availability?from=2026-12-20&to=2026-12-23&loa=10&beam=3&draft=1.5",
        200,
        r#"{"berths":[{"id":"b4","name":"B4","dock":"A","length":"12","max_beam":"4","max_draft":"2","monthly_rate":{"amount":"900","currency":"USD"},"nightly_rate":{"amount":"120","currency":"USD"}}]}"#,
    );
    server.answer(
        "POST /api/marina/bookings",
        201,
        r#"{"id":"bk1","status":"requested"}"#,
    );
    server.answer(
        "GET /api/marina/bookings/bk1/quote",
        200,
        r#"{"units":3,"unit":"nights","rate":{"amount":"120","currency":"USD"},"utilities":"billed on the billing run","tax":{"amount":"0","currency":"USD"},"total":{"amount":"360","currency":"USD"}}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dockmaster"]}"#,
    );
    let send = |message: BookingMsg| apply(&state, &modules(), Msg::Module(Rc::new(message)));
    let typed = |field: &'static str, text: &str| BookingMsg::Typed {
        field,
        text: text.to_string(),
    };
    send(BookingMsg::LoadVessels);
    send(typed("vessel", "v1"));
    send(typed("kind", "transient"));
    send(typed("start", "2026-12-20"));
    send(typed("end", "2026-12-23"));
    send(BookingMsg::FindBerths);
    // The berth choice is a select, so its labels are read from the select's options, not from the text.
    let found: Vec<(String, String)> = walk(&render(&state, "/marina/new-booking"))
        .into_iter()
        .filter_map(|node| match &node.kind {
            tpt_appfront::core::NodeKind::Select { options, .. } => Some(options.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        found.contains(&(
            "b4".to_string(),
            "B4 (A): up to 12 m long, 4 m beam, 2 m draft".to_string()
        )),
        "{found:?}"
    );
    send(typed("berth", "b4"));
    send(BookingMsg::Book);

    let sent = server.requests("POST /api/marina/bookings");
    assert_eq!(sent.len(), 1);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(
        body.contains("\"berth\":\"b4\"") && body.contains("\"vessel\":\"v1\""),
        "{body}"
    );
    assert!(body.contains("\"kind\":\"transient\""), "{body}");
    let shown = render(&state, "/marina/new-booking");
    assert!(
        all_text(&shown).contains(
            "Booking requested: 3 nights at 120.00 USD, total 360.00 USD. Utilities: billed on the billing run."
        ),
        "{}",
        all_text(&shown)
    );
    assert_accessible(&shown);
}

#[test]
fn a_booking_with_an_end_before_its_start_sends_no_search_and_a_viewer_is_refused() {
    use tpt_app_erp_marina::booking::BookingMsg;
    let server = FakeServer::new();
    server.answer(
        "GET /api/marina/vessels",
        200,
        r#"{"vessels":[{"id":"v1","name":"Sea Breeze","registration":"NZ123","length":"10","beam":"3","draft":"1.5","owner":null}]}"#,
    );
    let dockmaster = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dockmaster"]}"#,
    );
    let send = |message: BookingMsg| apply(&dockmaster, &modules(), Msg::Module(Rc::new(message)));
    let typed = |field: &'static str, text: &str| BookingMsg::Typed {
        field,
        text: text.to_string(),
    };
    send(BookingMsg::LoadVessels);
    send(typed("vessel", "v1"));
    send(typed("kind", "seasonal"));
    send(typed("start", "2026-12-23"));
    send(typed("end", "2026-12-20"));
    send(BookingMsg::FindBerths);
    assert!(all_text(&render(&dockmaster, "/marina/new-booking"))
        .contains("The end must be after the start."));
    assert!(server
        .requests("GET /api/marina/berths/availability?from=2026-12-23&to=2026-12-20&loa=10&beam=3&draft=1.5")
        .is_empty());

    let viewer = signed_in(&server, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    assert!(all_text(&render(&viewer, "/marina/new-booking")).contains("Not allowed"));
}

#[test]
fn a_requested_booking_offers_confirm_and_cancel_and_each_sends_its_own_target_state() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/marina/bookings/b1",
        200,
        r#"{"id":"b1","berth":"b4","vessel":"v1","kind":"transient","start":"2026-12-20","end":"2026-12-23","rate":{"amount":"120","currency":"USD"},"status":"Requested"}"#,
    );
    server.answer(
        "POST /api/marina/bookings/b1/transition",
        200,
        r#"{"id":"b1","status":"Confirmed"}"#,
    );
    let state = signed_in(
        &server,
        r#"{"sub":"d","tenant":"acme","roles":["dockmaster"]}"#,
    );
    let resource = tpt_app_erp_marina::RESOURCES
        .iter()
        .find(|r| r.api == "/marina/bookings")
        .expect("marina declares bookings");
    module_message(
        &state,
        ResourceMsg::Open {
            api: resource.api,
            id: "b1".into(),
        },
    );
    let detail = resource.routes.detail.replace(":id", "b1");
    let shown = all_text(&render(&state, &detail));
    assert!(shown.contains("Status: Requested"), "{shown}");
    assert!(
        shown.contains("Confirm") && shown.contains("Cancel"),
        "{shown}"
    );
    assert!(
        !shown.contains("Arrive") && !shown.contains("No-show") && !shown.contains("Close"),
        "a requested booking has no arrive, no-show or close: {shown}"
    );

    let act = |label: &str| {
        let action = *resource
            .actions
            .iter()
            .find(|a| a.label == label)
            .expect("the action is declared");
        module_message(
            &state,
            ResourceMsg::Act {
                api: resource.api,
                id: "b1".into(),
                action,
            },
        );
    };
    act("Confirm");
    act("Cancel");
    let sent = server.requests("POST /api/marina/bookings/b1/transition");
    assert_eq!(sent.len(), 2, "one request per button");
    let bodies: Vec<String> = sent
        .iter()
        .map(|s| s.body.clone().unwrap_or_default())
        .collect();
    assert!(bodies[0].contains("\"to\":\"Confirmed\""), "{bodies:?}");
    assert!(bodies[1].contains("\"to\":\"Cancelled\""), "{bodies:?}");
}
