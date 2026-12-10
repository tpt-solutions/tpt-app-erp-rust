//! Warehouse screens (wms, wave 3) against a fake erp-server. The real route table and the real
//! session guard are used; only the network is replaced. The module is mounted on its own, so
//! these tests do not depend on which modules this build ships.
#![cfg(feature = "wms")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_core::api::{ApiError, Request, Response, Transport};
use tpt_app_erp_core::app::{apply, route_table, AppState, Module, Msg};
use tpt_app_erp_wms::state::{CountReason, PickField, ReceiptField};
use tpt_app_erp_wms::{LookupField, WmsModule, WmsMsg};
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
        server.answer(STOCK, 200, STOCK_BODY);
        server.answer(PALLET, 200, PALLET_BODY);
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

const BIN: &str = "7d6e0a2a-0000-4000-8000-000000000001";
const ITEM: &str = "7d6e0a2a-0000-4000-8000-000000000002";

const STOCK: &str = "GET /api/wms/stock?item=7d6e0a2a-0000-4000-8000-000000000002&bin=7d6e0a2a-0000-4000-8000-000000000001";
const RECEIPTS: &str = "POST /api/wms/receipts";
const PICKS: &str = "POST /api/wms/picks";
const PALLET: &str = "GET /api/wms/pallets/PAL-1";
const MOVE: &str = "POST /api/wms/pallets/PAL-1/move";
const PALLET_BODY: &str = r#"{"id":"PAL-1","location":"BIN-1",
"lines":[{"sku":"ITEM-9","lot":"LOT-1","qty":4}]}"#;
const PICKER: &str = r#"{"sub":"pat","tenant":"acme","roles":["picker"]}"#;

/// Stock at the bin: 12 on hand in one lot, expiring in 2027, with one serial.
const STOCK_BODY: &str = r#"{"bin":"7d6e0a2a-0000-4000-8000-000000000001",
"item":"7d6e0a2a-0000-4000-8000-000000000002","on_hand":12,"version":2,
"lots":[{"lot":"LOT-1","expiry":"2027-03-01","on_hand":12,"serials":["SN-1"]}]}"#;

/// The server's answer to a receipt of 12 units of LOT-1.
const RECEIVED_BODY: &str = r#"{"bin":"7d6e0a2a-0000-4000-8000-000000000001",
"item":"7d6e0a2a-0000-4000-8000-000000000002","lot":"LOT-1","qty":12,"expiry":null,
"on_hand":12,"version":3}"#;

/// An unsigned token with the given claims. The app reads claims and does not check signatures.
fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

const RECEIVER: &str = r#"{"sub":"rita","tenant":"acme","roles":["receiver"]}"#;
const VIEWER: &str = r#"{"sub":"vic","tenant":"acme","roles":["viewer"]}"#;

fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(WmsModule)]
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
    // Data grid cells are not text nodes, so add their rows explicitly.
    for node in walk(ui) {
        if let tpt_appfront::core::NodeKind::DataGrid { rows, .. } = &node.kind {
            for row in rows {
                parts.push(row.join(" "));
            }
        }
    }
    parts.join(" | ")
}

fn wms(state: &AppState, message: WmsMsg) {
    apply(state, &modules(), Msg::Module(Rc::new(message)));
}

fn look_up(state: &AppState, bin: &str, item: &str) {
    wms(state, WmsMsg::Lookup(LookupField::Bin, bin.into()));
    wms(state, WmsMsg::Lookup(LookupField::Item, item.into()));
}

fn fill_receipt(state: &AppState, qty: &str) {
    wms(state, WmsMsg::Receipt(ReceiptField::Bin, BIN.into()));
    wms(state, WmsMsg::Receipt(ReceiptField::Item, ITEM.into()));
    wms(state, WmsMsg::Receipt(ReceiptField::Lot, "LOT-1".into()));
    wms(state, WmsMsg::Receipt(ReceiptField::Qty, qty.into()));
}

#[test]
fn stock_at_a_bin_is_looked_up_and_shown_with_its_lots() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/stock");
    look_up(&state, BIN, ITEM);
    wms(&state, WmsMsg::ShowStock);

    assert_eq!(server.requests(STOCK).len(), 1, "one lookup is sent");
    let text = all_text(&render(&state, "/wms/stock"));
    assert!(text.contains("On hand: 12"), "{text}");
    assert!(text.contains("Version: 2"), "{text}");
    assert!(text.contains("LOT-1"), "{text}");
    assert!(text.contains("2027-03-01"), "{text}");
    assert_accessible(&render(&state, "/wms/stock"));
}

#[test]
fn a_lookup_with_a_blank_field_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    look_up(&state, BIN, "  ");
    wms(&state, WmsMsg::ShowStock);

    assert!(server.seen.borrow().is_empty(), "nothing is sent");
    let text = all_text(&render(&state, "/wms/stock"));
    assert!(
        text.contains("Enter the bin and the item to see their stock."),
        "{text}"
    );
}

#[test]
fn a_receipt_with_a_fractional_quantity_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/receive");
    fill_receipt(&state, "2.5");
    wms(&state, WmsMsg::PostReceipt);

    assert!(
        server.requests(RECEIPTS).is_empty(),
        "a fractional quantity must not reach the server"
    );
    let text = all_text(&render(&state, "/wms/receive"));
    assert!(
        text.contains("Quantity must be a whole number of at least 1."),
        "{text}"
    );
}

#[test]
fn a_valid_receipt_sends_whole_numbers_and_shows_the_new_stock() {
    let server = FakeServer::new();
    server.answer(RECEIPTS, 201, RECEIVED_BODY);
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/receive");
    fill_receipt(&state, "12");
    wms(&state, WmsMsg::PostReceipt);

    let sent = server.requests(RECEIPTS);
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["qty"], 12, "quantity is sent as a number");
    assert_eq!(body["lot"], "LOT-1");
    assert!(body["expiry"].is_null(), "a blank expiry is sent as null");
    assert!(body["expected_version"].is_null());

    let text = all_text(&render(&state, "/wms/receive"));
    assert!(
        text.contains("Received 12 unit(s) of lot LOT-1. On hand is now 12, version 3."),
        "{text}"
    );
    assert_accessible(&render(&state, "/wms/receive"));
}

#[test]
fn an_expiry_and_a_version_are_sent_as_typed() {
    let server = FakeServer::new();
    server.answer(RECEIPTS, 201, RECEIVED_BODY);
    let state = signed_in(&server, RECEIVER);
    fill_receipt(&state, "12");
    wms(
        &state,
        WmsMsg::Receipt(ReceiptField::Expiry, "2027-03-01".into()),
    );
    wms(&state, WmsMsg::Receipt(ReceiptField::Version, "2".into()));
    wms(&state, WmsMsg::PostReceipt);

    let body: serde_json::Value =
        serde_json::from_str(server.requests(RECEIPTS)[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["expiry"], "2027-03-01");
    assert_eq!(body["expected_version"], 2);
}

#[test]
fn a_stale_version_asks_the_user_to_read_the_stock_again() {
    let server = FakeServer::new();
    server.answer(RECEIPTS, 412, r#"{"error":"version changed"}"#);
    let state = signed_in(&server, RECEIVER);
    fill_receipt(&state, "12");
    wms(&state, WmsMsg::Receipt(ReceiptField::Version, "2".into()));
    wms(&state, WmsMsg::PostReceipt);

    let text = all_text(&render(&state, "/wms/receive"));
    assert!(
        text.contains("The stock changed since you read it."),
        "{text}"
    );
    assert!(!text.contains("Received 12"), "{text}");
}

#[test]
fn a_viewer_sees_stock_but_not_the_receipt_form() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    let stock = all_text(&render(&state, "/wms/stock"));
    assert!(stock.contains("Show stock"), "{stock}");

    let receive = all_text(&render(&state, "/wms/receive"));
    assert!(!receive.contains("Post receipt"), "{receive}");
    assert!(!receive.contains("Quantity"), "{receive}");
}

fn fill_pick(state: &AppState, qty: &str) {
    wms(state, WmsMsg::Pick(PickField::Item, ITEM.into()));
    wms(state, WmsMsg::Pick(PickField::Bin, BIN.into()));
    wms(state, WmsMsg::Pick(PickField::Qty, qty.into()));
}

#[test]
fn a_pick_is_sent_as_a_whole_quantity_and_shows_the_lots_taken() {
    let server = FakeServer::new();
    server.answer(
        PICKS,
        200,
        r#"{"consumed":[{"lot":"LOT-1","qty":5,"serials":[]}]}"#,
    );
    let state = signed_in(&server, PICKER);
    render(&state, "/wms/pick");
    fill_pick(&state, "5");
    wms(&state, WmsMsg::PickStock);

    let sent = server.requests(PICKS);
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["qty"], 5, "quantity is sent as a number");
    assert!(
        body["lot"].is_null(),
        "a blank lot means earliest expiry first"
    );
    assert!(body["expected_version"].is_null());

    let text = all_text(&render(&state, "/wms/pick"));
    assert!(text.contains("Picked: 5 from lot LOT-1."), "{text}");
    assert_accessible(&render(&state, "/wms/pick"));
}

#[test]
fn a_zero_quantity_pick_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, PICKER);
    fill_pick(&state, "0");
    wms(&state, WmsMsg::PickStock);

    assert!(
        server.requests(PICKS).is_empty(),
        "a zero pick must not reach the server"
    );
    let text = all_text(&render(&state, "/wms/pick"));
    assert!(
        text.contains("Quantity must be a whole number of at least 1."),
        "{text}"
    );
}

#[test]
fn a_short_pick_shows_what_the_server_says_is_short() {
    let server = FakeServer::new();
    server.answer(
        PICKS,
        409,
        r#"{"error":"insufficient stock: 3 short of 8"}"#,
    );
    let state = signed_in(&server, PICKER);
    fill_pick(&state, "8");
    wms(&state, WmsMsg::PickStock);

    let text = all_text(&render(&state, "/wms/pick"));
    assert!(text.contains("insufficient stock: 3 short of 8"), "{text}");
    assert!(!text.contains("Picked:"), "{text}");
}

#[test]
fn a_stale_version_on_a_pick_asks_the_user_to_read_the_stock_again() {
    let server = FakeServer::new();
    server.answer(PICKS, 412, r#"{"error":"version changed"}"#);
    let state = signed_in(&server, PICKER);
    fill_pick(&state, "1");
    wms(&state, WmsMsg::Pick(PickField::Version, "2".into()));
    wms(&state, WmsMsg::PickStock);

    let text = all_text(&render(&state, "/wms/pick"));
    assert!(
        text.contains("The stock changed since you read it."),
        "{text}"
    );
}

#[test]
fn a_receiver_cannot_reach_the_pick_screen() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    let text = all_text(&render(&state, "/wms/pick"));
    assert!(!text.contains("Pick stock"), "{text}");
}

#[test]
fn a_pallet_shows_its_bin_and_its_lines() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/pallets/PAL-1");
    let text = all_text(&render(&state, "/wms/pallets/PAL-1"));
    assert!(text.contains("Pallet PAL-1"), "{text}");
    assert!(text.contains("At bin: BIN-1"), "{text}");
    assert!(text.contains("ITEM-9 LOT-1 4"), "{text}");
    assert_accessible(&render(&state, "/wms/pallets/PAL-1"));
}

#[test]
fn a_move_is_sent_and_then_the_pallet_is_read_again() {
    let server = FakeServer::new();
    server.answer(MOVE, 200, r#"{"lpn":"PAL-1","bin":"BIN-2"}"#);
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/pallets/PAL-1");
    wms(&state, WmsMsg::MoveBin("BIN-2".into()));
    wms(&state, WmsMsg::MovePallet("PAL-1".into()));

    let sent = server.requests(MOVE);
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["bin"], "BIN-2");
    assert_eq!(
        server.requests(PALLET).len(),
        2,
        "the pallet is read again after the move"
    );
    let text = all_text(&render(&state, "/wms/pallets/PAL-1"));
    assert!(text.contains("Moved pallet PAL-1 to bin BIN-2."), "{text}");
}

#[test]
fn a_move_with_no_bin_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/pallets/PAL-1");
    wms(&state, WmsMsg::MovePallet("PAL-1".into()));

    assert!(
        server.requests(MOVE).is_empty(),
        "a move with no bin must not be sent"
    );
    let text = all_text(&render(&state, "/wms/pallets/PAL-1"));
    assert!(
        text.contains("Enter the bin to move the pallet to."),
        "{text}"
    );
}

#[test]
fn a_viewer_sees_the_pallet_but_not_the_move_form() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    render(&state, "/wms/pallets/PAL-1");
    let text = all_text(&render(&state, "/wms/pallets/PAL-1"));
    assert!(text.contains("At bin: BIN-1"), "{text}");
    assert!(!text.contains("Move pallet"), "{text}");
}

#[test]
fn a_refused_move_shows_the_servers_reason() {
    let server = FakeServer::new();
    server.answer(MOVE, 409, r#"{"error":"bin BIN-2 is full"}"#);
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/pallets/PAL-1");
    wms(&state, WmsMsg::MoveBin("BIN-2".into()));
    wms(&state, WmsMsg::MovePallet("PAL-1".into()));

    let text = all_text(&render(&state, "/wms/pallets/PAL-1"));
    assert!(text.contains("bin BIN-2 is full"), "{text}");
    assert!(!text.contains("Moved pallet"), "{text}");
}

#[test]
fn an_unknown_pallet_says_it_was_not_found() {
    let server = FakeServer::new();
    let state = signed_in(&server, RECEIVER);
    render(&state, "/wms/pallets/PAL-404");
    let text = all_text(&render(&state, "/wms/pallets/PAL-404"));
    assert!(text.contains("That item was not found."), "{text}");
}

const SUPERVISOR: &str = r#"{"sub":"sam","tenant":"acme","roles":["supervisor"]}"#;
const COUNT_START: &str = "POST /api/wms/counts";
const COUNT_POST: &str = "POST /api/wms/counts/CNT-1/reconcile";
const COUNT_BODY: &str = r#"{"id":"CNT-1","bin":"7d6e0a2a-0000-4000-8000-000000000001",
"lines":["7d6e0a2a-0000-4000-8000-000000000002"]}"#;
const RECONCILED_BODY: &str = r#"{"results":[{"item":"7d6e0a2a-0000-4000-8000-000000000002",
"bin":"7d6e0a2a-0000-4000-8000-000000000001","expected":12,"counted":10,"delta":-2,
"reason":"Damage","new_on_hand":10}]}"#;

/// Start a count for BIN as a supervisor. Answers the start with COUNT_BODY.
fn started_count(server: &Rc<FakeServer>) -> AppState {
    server.answer(COUNT_START, 201, COUNT_BODY);
    let state = signed_in(server, SUPERVISOR);
    render(&state, "/wms/counts");
    wms(&state, WmsMsg::CountBin(BIN.into()));
    wms(&state, WmsMsg::StartCount);
    state
}

#[test]
fn a_count_is_started_for_a_bin_and_lists_its_items() {
    let server = FakeServer::new();
    let state = started_count(&server);

    let sent = server.requests(COUNT_START);
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["bin"], BIN);

    let text = all_text(&render(&state, "/wms/counts"));
    assert!(text.contains("Count of bin"), "{text}");
    assert_accessible(&render(&state, "/wms/counts"));
}

#[test]
fn a_count_with_no_bin_is_never_started() {
    let server = FakeServer::new();
    let state = signed_in(&server, SUPERVISOR);
    render(&state, "/wms/counts");
    wms(&state, WmsMsg::StartCount);
    assert!(server.requests(COUNT_START).is_empty());
}

#[test]
fn a_reconcile_sends_whole_counts_and_the_reason_and_shows_the_adjustments() {
    let server = FakeServer::new();
    server.answer(COUNT_POST, 200, RECONCILED_BODY);
    let state = started_count(&server);
    wms(&state, WmsMsg::CountEntry(ITEM.into(), "10".into()));
    wms(&state, WmsMsg::CountReason(CountReason::Damage));
    wms(&state, WmsMsg::PostCount);

    let sent = server.requests(COUNT_POST);
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["reason"], "Damage");
    assert_eq!(body["counts"][0]["item"], ITEM);
    assert_eq!(body["counts"][0]["counted"], 10);

    let text = all_text(&render(&state, "/wms/counts"));
    assert!(text.contains("The count is reconciled."), "{text}");
    assert!(text.contains("-2"), "the change is shown: {text}");
    assert_accessible(&render(&state, "/wms/counts"));
}

#[test]
fn a_reconcile_without_a_reason_or_with_a_fractional_count_is_never_sent() {
    let server = FakeServer::new();
    server.answer(COUNT_POST, 200, RECONCILED_BODY);
    let state = started_count(&server);

    wms(&state, WmsMsg::CountEntry(ITEM.into(), "10".into()));
    wms(&state, WmsMsg::PostCount);
    assert!(server.requests(COUNT_POST).is_empty(), "no reason, no post");

    wms(&state, WmsMsg::CountReason(CountReason::Found));
    wms(&state, WmsMsg::CountEntry(ITEM.into(), "1.5".into()));
    wms(&state, WmsMsg::PostCount);
    assert!(
        server.requests(COUNT_POST).is_empty(),
        "a fraction is not a count"
    );

    let text = all_text(&render(&state, "/wms/counts"));
    assert!(text.contains("must be a whole number"), "{text}");
}

#[test]
fn a_count_reconciled_twice_says_it_is_gone_and_asks_for_a_new_count() {
    let server = FakeServer::new();
    // No answer for the post: the fake server returns 404, as the server does once a count is gone.
    let state = started_count(&server);
    wms(&state, WmsMsg::CountEntry(ITEM.into(), "10".into()));
    wms(&state, WmsMsg::CountReason(CountReason::Manual));
    wms(&state, WmsMsg::PostCount);

    let text = all_text(&render(&state, "/wms/counts"));
    assert!(
        text.contains("already reconciled or no longer exists"),
        "{text}"
    );
}

#[test]
fn a_receiver_and_a_viewer_cannot_reach_the_count_screen() {
    let server = FakeServer::new();
    for claims in [RECEIVER, VIEWER] {
        let state = signed_in(&server, claims);
        let text = all_text(&render(&state, "/wms/counts"));
        assert!(!text.contains("Start count"), "{text}");
    }
}

const WAVE: &str = "POST /api/wms/waves";
const WAVE_BODY: &str = r#"{"id":"WAVE-1","best":"s_shape",
"distances":{"naive":30.0,"nearest_neighbor":22.0,"batch":25.0,"s_shape":20.0},
"route":["7d6e0a2a-0000-4000-8000-000000000002","7d6e0a2a-0000-4000-8000-000000000001"]}"#;

#[test]
fn a_wave_is_sent_with_each_bin_and_shows_the_best_route() {
    let server = FakeServer::new();
    server.answer(WAVE, 200, WAVE_BODY);
    let state = signed_in(&server, SUPERVISOR);
    render(&state, "/wms/waves");
    wms(&state, WmsMsg::WaveBins(format!("{BIN} 1 2; {ITEM} 5 6")));
    wms(&state, WmsMsg::PlanWave);

    let sent = server.requests(WAVE);
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value =
        serde_json::from_str(sent[0].body.as_deref().unwrap_or("")).unwrap();
    assert_eq!(body["bins"][0]["id"], BIN);
    assert_eq!(body["bins"][0]["x"], 1);
    assert_eq!(body["bins"][1]["y"], 6);

    let text = all_text(&render(&state, "/wms/waves"));
    assert!(
        text.contains("Best route: S-shape, 20.0 units of travel for 2 bins."),
        "{text}"
    );
    assert!(text.contains("1. "), "the route is numbered: {text}");
    assert_accessible(&render(&state, "/wms/waves"));
}

#[test]
fn a_wave_with_a_bad_bin_is_never_sent() {
    let server = FakeServer::new();
    server.answer(WAVE, 200, WAVE_BODY);
    let state = signed_in(&server, SUPERVISOR);
    render(&state, "/wms/waves");
    wms(&state, WmsMsg::WaveBins(format!("{BIN} x 2")));
    wms(&state, WmsMsg::PlanWave);
    assert!(server.requests(WAVE).is_empty());

    let text = all_text(&render(&state, "/wms/waves"));
    assert!(text.contains("x and y must be whole numbers"), "{text}");
}

#[test]
fn a_picker_cannot_reach_the_wave_planner() {
    let server = FakeServer::new();
    let state = signed_in(&server, PICKER);
    let text = all_text(&render(&state, "/wms/waves"));
    assert!(!text.contains("Plan wave"), "{text}");
}

const PICK_LIST: &str = "GET /api/wms/waves/WAVE-1";

#[test]
fn a_picker_loads_the_pick_list_in_route_order() {
    let server = FakeServer::new();
    server.answer(
        PICK_LIST,
        200,
        r#"{"id":"WAVE-1","route":["7d6e0a2a-0000-4000-8000-000000000002","7d6e0a2a-0000-4000-8000-000000000001"]}"#,
    );
    let state = signed_in(&server, PICKER);
    render(&state, "/wms/pick-list");
    wms(&state, WmsMsg::PickListWave("WAVE-1".into()));
    wms(&state, WmsMsg::LoadPickList);

    assert_eq!(server.requests(PICK_LIST).len(), 1);
    let text = all_text(&render(&state, "/wms/pick-list"));
    let first = text
        .find("1. Bin 7d6e0a2a-0000-4000-8000-000000000002")
        .expect("first bin");
    let second = text
        .find("2. Bin 7d6e0a2a-0000-4000-8000-000000000001")
        .expect("second bin");
    assert!(first < second, "the bins are listed in route order: {text}");
    assert_accessible(&render(&state, "/wms/pick-list"));
}

#[test]
fn a_pick_list_without_a_wave_id_is_never_requested() {
    let server = FakeServer::new();
    let state = signed_in(&server, PICKER);
    render(&state, "/wms/pick-list");
    wms(&state, WmsMsg::LoadPickList);
    assert!(server.requests("GET /api/wms/waves/").is_empty());
    assert!(server
        .seen
        .borrow()
        .iter()
        .all(|s| !s.line.starts_with("GET /api/wms/waves")));
}

#[test]
fn an_unknown_wave_shows_no_bins() {
    let server = FakeServer::new();
    let state = signed_in(&server, PICKER);
    render(&state, "/wms/pick-list");
    wms(&state, WmsMsg::PickListWave("WAVE-1".into()));
    wms(&state, WmsMsg::LoadPickList);
    let text = all_text(&render(&state, "/wms/pick-list"));
    assert!(!text.contains("1. Bin"), "{text}");
}

#[test]
fn a_viewer_cannot_reach_the_pick_list() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    let text = all_text(&render(&state, "/wms/pick-list"));
    assert!(!text.contains("Load pick list"), "{text}");
}
