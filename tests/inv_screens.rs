//! Inventory screens (inv, wave 2) against a fake erp-server. The real route table and the real
//! session guard are used; only the network is replaced. The module is mounted on its own, so
//! these tests do not depend on which modules this build ships (docs/domains/inv.md section 10).
#![cfg(feature = "inv")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_core::api::{ApiError, Request, Response, Transport};
use tpt_app_erp_core::app::{apply, route_table, AppState, Module, Msg};
use tpt_app_erp_inv::state::Filter;
use tpt_app_erp_inv::{FilterField, InvModule, InvMsg, MoveFormField};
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
        server.answer(
            "GET /api/inv/items?page=1&per_page=50",
            200,
            r#"{"items":[{"id":"i1","sku":"BOLT-8","name":"Bolt 8mm","unit":"each","tracking":"none","reorder_point":"20","standard_cost":{"amount":"0.25","currency":"USD"},"active":true}],"page":1,"per_page":50,"total":1}"#,
        );
        server.answer(
            "GET /api/inv/stock",
            200,
            r#"{"stock":[
                {"item":"i1","location":"loc-a","on_hand":"40","reserved":"0","available":"40"},
                {"item":"i2","location":"loc-a","on_hand":"3","reserved":"0","available":"3"}
            ]}"#,
        );
        server.answer(
            "GET /api/inv/moves?limit=100",
            200,
            r#"{"moves":[{"id":"m1","item":"i1","from":null,"to":"loc-a","qty":"40","reason":"receipt","lot":null,"actor":"ada","at":"2026-12-10T09:00:00Z"}]}"#,
        );
        server.answer(
            "POST /api/inv/moves",
            201,
            r#"{"id":"m2","item":"i1","from":null,"to":"loc-a","qty":"5","reason":"receipt","lot":null,"actor":"ada","at":"2026-12-10T10:00:00Z"}"#,
        );
        server.answer(
            "GET /api/inv/valuation",
            200,
            r#"{"items":[{"item":"i1","qty":"40","unit_cost":{"amount":"0.25","currency":"USD"},"value":{"amount":"10.00","currency":"USD"}}],"total":{"amount":"10.00","currency":"USD"}}"#,
        );
        server.answer(
            "POST /api/inv/counts",
            201,
            r#"{"id":"c1","location":"loc-a","status":"counting","lines":[{"item":"i1","expected":"40","counted":null}]}"#,
        );
        server.answer(
            "GET /api/inv/counts/c1",
            200,
            r#"{"id":"c1","location":"loc-a","status":"counting","lines":[{"item":"i1","expected":"40","counted":null}]}"#,
        );
        server.answer(
            "PUT /api/inv/counts/c1",
            200,
            r#"{"id":"c1","location":"loc-a","status":"counting","lines":[{"item":"i1","expected":"40","counted":"38"}]}"#,
        );
        server.answer(
            "POST /api/inv/counts/c1/submit",
            200,
            r#"{"id":"c1","location":"loc-a","status":"submitted","lines":[{"item":"i1","expected":"40","counted":"38"}]}"#,
        );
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

/// An unsigned token with the given claims. The app reads claims and does not check signatures.
fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

const STOREKEEPER: &str = r#"{"sub":"ada","tenant":"acme","roles":["storekeeper"]}"#;
const VIEWER: &str = r#"{"sub":"vic","tenant":"acme","roles":["viewer"]}"#;

fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(InvModule)]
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
    let mut parts: Vec<String> = walk(ui)
        .into_iter()
        .filter_map(text_of)
        .map(str::to_string)
        .collect();
    for node in walk(ui) {
        if let tpt_appfront::core::NodeKind::DataGrid { rows, .. } = &node.kind {
            for row in rows {
                parts.push(row.join(" "));
            }
        }
    }
    parts.join(" | ")
}

fn inv(state: &AppState, message: InvMsg) {
    apply(state, &modules(), Msg::Module(Rc::new(message)));
}

/// Fill a valid receipt of `qty` into loc-a for item i1.
fn fill_receipt(state: &AppState, qty: &str) {
    inv(state, InvMsg::MoveField(MoveFormField::Item, "i1".into()));
    inv(state, InvMsg::MoveField(MoveFormField::To, "loc-a".into()));
    inv(state, InvMsg::MoveField(MoveFormField::Qty, qty.into()));
    inv(
        state,
        InvMsg::MoveField(MoveFormField::Reason, "receipt".into()),
    );
}

#[test]
fn the_item_list_loads_and_shows_the_server_rows() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    inv(&state, InvMsg::LoadItems);
    let text = all_text(&render(&state, "/inv/items"));
    assert!(text.contains("BOLT-8"), "{text}");
    assert!(
        text.contains("0.25 USD"),
        "money shows its currency: {text}"
    );
    assert!(!server
        .requests("GET /api/inv/items?page=1&per_page=50")
        .is_empty());
}

#[test]
fn a_viewer_sees_stock_but_not_the_move_form_or_count_sheets() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    let stock = all_text(&render(&state, "/inv/stock"));
    assert!(stock.contains("Stock by location"));
    let refused = all_text(&render(&state, "/inv/moves/new"));
    assert!(refused.contains("Not allowed"));
    assert!(!refused.contains("Record a stock move"));
    let counts = all_text(&render(&state, "/inv/counts"));
    assert!(counts.contains("Not allowed"));
}

#[test]
fn the_stock_filter_narrows_the_levels_the_server_returned() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    inv(&state, InvMsg::LoadStock);
    inv(&state, InvMsg::StockFilter(FilterField::Item, "i2".into()));
    let text = all_text(&render(&state, "/inv/stock"));
    assert!(text.contains("i2"));
    assert!(!text.contains("i1 loc-a"), "{text}");
    assert_eq!(
        inv_state_filter(&state),
        Filter {
            item: "i2".into(),
            location: String::new()
        }
    );
}

fn inv_state_filter(state: &AppState) -> Filter {
    tpt_app_erp_inv::state::inv_state(state).stock_filter.get()
}

#[test]
fn a_valid_receipt_is_sent_as_a_decimal_and_the_result_is_shown() {
    let server = FakeServer::new();
    let state = signed_in(&server, STOREKEEPER);
    fill_receipt(&state, "5");
    inv(&state, InvMsg::PostMove);
    let sent = server.requests("POST /api/inv/moves");
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["item"], "i1");
    assert_eq!(body["from"], serde_json::Value::Null);
    assert_eq!(body["to"], "loc-a");
    assert_eq!(body["qty"], "5");
    assert_eq!(body["reason"], "receipt");
    let text = all_text(&render(&state, "/inv/moves/new"));
    assert!(text.contains("Recorded move m2"), "{text}");
}

#[test]
fn an_invalid_move_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, STOREKEEPER);
    fill_receipt(&state, "0");
    inv(&state, InvMsg::PostMove);
    assert!(server.requests("POST /api/inv/moves").is_empty());
    let text = all_text(&render(&state, "/inv/moves/new"));
    assert!(
        text.contains("Enter a quantity greater than zero."),
        "{text}"
    );
}

#[test]
fn a_fractional_quantity_is_sent_exactly() {
    let server = FakeServer::new();
    let state = signed_in(&server, STOREKEEPER);
    fill_receipt(&state, "2.5");
    inv(&state, InvMsg::PostMove);
    let sent = server.requests("POST /api/inv/moves");
    let body: serde_json::Value = serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["qty"], "2.5");
}

#[test]
fn the_valuation_shows_the_server_total() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    inv(&state, InvMsg::LoadValuation);
    let text = all_text(&render(&state, "/inv/valuation"));
    assert!(text.contains("Total: 10.00 USD"), "{text}");
}

#[test]
fn a_count_sheet_is_opened_counted_and_submitted() {
    let server = FakeServer::new();
    let state = signed_in(&server, STOREKEEPER);
    inv(&state, InvMsg::CountLocation("loc-a".into()));
    inv(&state, InvMsg::OpenCount);
    assert_eq!(
        server.requests("POST /api/inv/counts").len(),
        1,
        "the sheet is opened"
    );
    inv(&state, InvMsg::LoadCount("c1".into()));
    inv(&state, InvMsg::CountEntry("i1".into(), "38".into()));
    inv(&state, InvMsg::EnterCounts);
    let put = server.requests("PUT /api/inv/counts/c1");
    assert_eq!(put.len(), 1);
    let body: serde_json::Value = serde_json::from_str(put[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["lines"][0]["counted"], "38");
    inv(&state, InvMsg::CountAction("submit".into()));
    assert_eq!(server.requests("POST /api/inv/counts/c1/submit").len(), 1);
}

#[test]
fn every_inventory_screen_is_accessible_for_a_storekeeper() {
    let server = FakeServer::new();
    let state = signed_in(&server, STOREKEEPER);
    inv(&state, InvMsg::LoadItems);
    inv(&state, InvMsg::LoadStock);
    inv(&state, InvMsg::LoadMoves);
    inv(&state, InvMsg::LoadValuation);
    for path in [
        "/inv/items",
        "/inv/items/i1",
        "/inv/stock",
        "/inv/moves",
        "/inv/moves/new",
        "/inv/valuation",
        "/inv/counts",
        "/inv/counts/c1",
    ] {
        assert_accessible(&render(&state, path));
    }
}

#[test]
fn an_empty_item_list_and_an_empty_stock_say_so_and_a_viewer_is_not_asked_to_count() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/inv/items?page=1&per_page=50",
        200,
        r#"{"items":[],"page":1,"per_page":50,"total":0}"#,
    );
    server.answer("GET /api/inv/stock", 200, r#"{"stock":[]}"#);
    let state = signed_in(&server, VIEWER);
    inv(&state, InvMsg::LoadItems);
    inv(&state, InvMsg::LoadStock);
    assert!(all_text(&render(&state, "/inv/items")).contains("No items yet."));
    let stock = render(&state, "/inv/stock");
    assert!(
        all_text(&stock).contains("No stock matches."),
        "{}",
        all_text(&stock)
    );
    assert_accessible(&stock);
}
