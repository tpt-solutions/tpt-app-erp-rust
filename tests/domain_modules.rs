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
    seen: RefCell<Vec<Seen>>,
}

#[derive(Clone)]
struct Seen {
    line: String,
    body: Option<String>,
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
        });
        let (status, body) = self.routes.borrow().get(&line).cloned().unwrap_or((
            200,
            r#"{"items":[],"page":1,"per_page":50,"total":0}"#.to_string(),
        ));
        Ok(Response::new(status, body))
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
            let mut paths = vec![resource.routes.new.to_string()];
            if resource.is_browsable() {
                paths.push(resource.routes.list.to_string());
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
            key: "terms",
            value: "30".into(),
        },
    );
    module_message(&state, ResourceMsg::Create { api: resource.api });
    let sent = server.requests("POST /api/ar/customers");
    assert_eq!(sent.len(), 1, "the create is sent once");
    let body: serde_json::Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["name"], "Ada");
    assert_eq!(body["terms"], 30, "a number field is sent as a JSON number");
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
