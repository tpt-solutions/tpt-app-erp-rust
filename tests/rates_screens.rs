//! Rate card screens (K15) against a fake erp-server. The real route table and the real session
//! guard are used; only the network is replaced. The rates module is mounted on its own, so these
//! tests do not depend on which modules this build ships.
#![cfg(feature = "rates")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_core::api::{ApiError, Request, Response, Transport};
use tpt_app_erp_core::app::{apply, route_table, AppState, Module, Msg};
use tpt_app_erp_widgets::rate_card::Kind;
use tpt_app_erp_widgets::rates_module::{RatesModule, RatesMsg};
use tpt_appfront::core::UITree;
use tpt_appfront::test::{assert_accessible, text_of, walk};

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
        server.answer("GET /api/rates/cards/c1", 200, CARD);
        server.answer("GET /api/rates/cards", 200, &format!("[{CARD}]"));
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
        let (status, body) = self
            .routes
            .borrow()
            .get(&line)
            .cloned()
            .unwrap_or((404, r#"{"error":"not found"}"#.to_string()));
        Ok(Response::new(status, body))
    }
}

/// One published card. Version 1 is in force from 2026-01-01 and has one flat rule.
const CARD: &str = r#"{"id":"c1","name":"Late fees","currency":"USD","tax":false,
"facts_schema":[{"name":"class","kind":"text"}],
"rounding":{"mode":"half_up","scale":2,"scope":"per_line"},
"allow_negative_total":false,
"versions":[{"number":1,"effective_from":"2026-01-01","state":"published","author":"alice",
"approver":"bob","rules":[{"label":"late fee","priority":0,"kind":"flat","amount":"25.00",
"when":[{"op":"equals","fact":"class","value":"gold"}]}]}],"plugin":null}"#;

const SAVED_V2: &str = r#"{"number":2,"effective_from":"2026-07-01","state":"draft",
"author":"ada","approver":null,"rules":[]}"#;

const BREAKDOWN: &str = r#"{"card":"c1","version":1,
"lines":[{"rule":"late fee","account":null,"amount":{"amount":"25.00","currency":"USD"}}],
"total":{"amount":"25.00","currency":"USD"}}"#;

const SAVE: &str = "POST /api/rates/cards/c1/versions";
const PUBLISH_2: &str = "POST /api/rates/cards/c1/versions/2/publish";
const IMPACT_2: &str = "GET /api/rates/cards/c1/impact?version=2";
const EVALUATE: &str = "POST /api/rates/evaluate";

/// An unsigned token with the given claims. The app reads claims and does not check signatures.
fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

const ADMIN: &str = r#"{"sub":"ada","tenant":"acme","roles":["rate_admin"]}"#;
const VIEWER: &str = r#"{"sub":"vic","tenant":"acme","roles":["viewer"]}"#;

fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(RatesModule)]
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
        .map(str::to_string)
        .collect::<Vec<_>>()
        .join(" | ")
}

fn rates(state: &AppState, msg: RatesMsg) {
    apply(state, &modules(), Msg::Module(Rc::new(msg)));
}

#[test]
fn the_card_list_links_each_card_to_its_screen() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    let screen = render(&state, "/rates/cards");
    let text = all_text(&screen);
    assert!(text.contains("Late fees (USD)"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn a_viewer_reads_the_card_but_cannot_draft_or_save() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    let screen = render(&state, "/rates/cards/c1");
    let text = all_text(&screen);
    assert!(text.contains("Late fees"), "{text}");
    assert!(text.contains("Version 1: published"), "{text}");
    assert!(
        text.contains("Only a rate admin can draft or save a version"),
        "{text}"
    );
    assert!(!text.contains("Save draft version"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn a_rate_admin_starts_the_draft_from_the_latest_published_rules() {
    let server = FakeServer::new();
    let state = signed_in(&server, ADMIN);
    let screen = render(&state, "/rates/cards/c1");
    let text = all_text(&screen);
    assert!(text.contains("Draft rules"), "{text}");
    assert!(text.contains("late fee (Flat amount)"), "{text}");
    assert!(text.contains("Save draft version"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn a_draft_with_overlapping_bands_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, ADMIN);
    render(&state, "/rates/cards/c1");
    rates(&state, RatesMsg::AddRule(Kind::Tiered));
    rates(
        &state,
        RatesMsg::SetBands(1, "100 2.00\n50 1.00\n- 0.50".into()),
    );
    rates(&state, RatesMsg::Save);
    assert!(
        server.requests(SAVE).is_empty(),
        "a bad draft must not reach the server"
    );
    let text = all_text(&render(&state, "/rates/cards/c1"));
    assert!(text.contains("problem(s) to fix"), "{text}");
    assert!(text.contains("rise from one band to the next"), "{text}");
}

#[test]
fn a_valid_draft_is_posted_with_its_effective_date_and_changed_amount() {
    let server = FakeServer::new();
    server.answer(SAVE, 201, SAVED_V2);
    let state = signed_in(&server, ADMIN);
    render(&state, "/rates/cards/c1");
    rates(&state, RatesMsg::SetEffectiveFrom("2026-07-01".into()));
    rates(
        &state,
        RatesMsg::SetField(0, "amount".into(), "30.00".into()),
    );
    rates(&state, RatesMsg::Save);

    let sent = server.requests(SAVE);
    assert_eq!(sent.len(), 1, "one draft is sent");
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(body.contains(r#""effective_from":"2026-07-01""#), "{body}");
    assert!(body.contains(r#""amount":"30.00""#), "{body}");

    let text = all_text(&render(&state, "/rates/cards/c1"));
    assert!(text.contains("Saved draft version 2."), "{text}");
}

#[test]
fn the_preview_shows_the_servers_breakdown_and_sends_the_facts() {
    let server = FakeServer::new();
    server.answer(EVALUATE, 200, BREAKDOWN);
    let state = signed_in(&server, ADMIN);
    render(&state, "/rates/cards/c1");
    rates(
        &state,
        RatesMsg::SetFact("date".into(), "2026-08-01".into()),
    );
    rates(&state, RatesMsg::SetFact("class".into(), "gold".into()));
    rates(&state, RatesMsg::Preview);

    let sent = server.requests(EVALUATE);
    let body = sent[0].body.clone().unwrap_or_default();
    assert!(body.contains(r#""card":"c1""#), "{body}");
    assert!(body.contains(r#""class":"gold""#), "{body}");

    let screen = render(&state, "/rates/cards/c1");
    let text = all_text(&screen);
    assert!(text.contains("Priced under version 1 of card c1"), "{text}");
    assert!(text.contains("late fee: 25.00"), "{text}");
    assert!(text.contains("Total: 25.00"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn impact_is_checked_then_publish_is_sent_only_when_asked() {
    let server = FakeServer::new();
    server.answer(SAVE, 201, SAVED_V2);
    server.answer(
        IMPACT_2,
        200,
        r#"{"card":"c1","version":2,"affected_documents":3}"#,
    );
    server.answer(PUBLISH_2, 200, SAVED_V2);
    let state = signed_in(&server, ADMIN);
    render(&state, "/rates/cards/c1");
    rates(&state, RatesMsg::SetEffectiveFrom("2026-07-01".into()));
    rates(&state, RatesMsg::Save);
    rates(&state, RatesMsg::CheckImpact(2));

    let text = all_text(&render(&state, "/rates/cards/c1"));
    assert!(text.contains("would change 3 document(s)"), "{text}");
    assert!(
        server.requests(PUBLISH_2).is_empty(),
        "saving and checking never publish"
    );

    rates(&state, RatesMsg::Publish(2));
    assert_eq!(server.requests(PUBLISH_2).len(), 1);
    let text = all_text(&render(&state, "/rates/cards/c1"));
    assert!(text.contains("Published version 2."), "{text}");
}

#[test]
fn a_refused_publish_names_the_second_admin_rule_not_the_role() {
    let server = FakeServer::new();
    server.answer(SAVE, 201, SAVED_V2);
    server.answer(
        IMPACT_2,
        200,
        r#"{"card":"c1","version":2,"affected_documents":0}"#,
    );
    server.answer(PUBLISH_2, 403, r#"{"error":"the author cannot publish"}"#);
    let state = signed_in(&server, ADMIN);
    render(&state, "/rates/cards/c1");
    rates(&state, RatesMsg::SetEffectiveFrom("2026-07-01".into()));
    rates(&state, RatesMsg::Save);
    rates(&state, RatesMsg::Publish(2));

    let text = all_text(&render(&state, "/rates/cards/c1"));
    assert!(
        text.contains("A different rate admin must publish a version you drafted."),
        "{text}"
    );
    assert!(!text.contains("Your role does not allow"), "{text}");
    assert!(!text.contains("Published version 2."), "{text}");
}

#[test]
fn an_edit_after_a_save_clears_the_impact_check() {
    let server = FakeServer::new();
    server.answer(SAVE, 201, SAVED_V2);
    server.answer(IMPACT_2, 200, r#"{"affected_documents":3}"#);
    let state = signed_in(&server, ADMIN);
    render(&state, "/rates/cards/c1");
    rates(&state, RatesMsg::SetEffectiveFrom("2026-07-01".into()));
    rates(&state, RatesMsg::Save);
    rates(&state, RatesMsg::CheckImpact(2));
    rates(&state, RatesMsg::SetLabel(0, "late fee (revised)".into()));
    let text = all_text(&render(&state, "/rates/cards/c1"));
    assert!(
        !text.contains("would change"),
        "a stale impact count must not show: {text}"
    );
}
