//! The inventory module's data: items, stock levels, moves, count sheets and valuation.
//!
//! The server owns every quantity and value. The app shows what the server returned, sends a move
//! or a count with `POST` and `PUT`, and never changes a level itself. Quantities are exact decimals
//! (docs/domains/inv.md section 3). Money values keep the server's wire shape until display.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{now_unix, AppState};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::config;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_appfront::prelude::Signal;

/// Items shown per page on the item list.
pub const ITEM_PAGE_SIZE: u32 = 50;
/// Moves shown in a history or on an item's page.
pub const MOVE_LIMIT: u32 = 100;

/// One loaded value. `Loading` carries the request's generation, so a late answer to an old
/// request never overwrites a newer one.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot<T> {
    Idle,
    Loading(u64),
    Ready(T),
    Failed(ApiError),
}

/// One item (`ItemRow` on the server). `standard_cost` keeps its wire shape until display.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Item {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub unit: String,
    pub tracking: Tracking,
    pub reorder_point: Decimal,
    pub standard_cost: Value,
    pub active: bool,
}

impl Item {
    /// The standard cost as shown to the user, or the raw value if it does not parse.
    pub fn cost_text(&self) -> String {
        money_text(&self.standard_cost)
    }
}

/// How an item is tracked. Serial tracking is refused by the server until it is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tracking {
    None,
    Lot,
    Serial,
}

impl Tracking {
    /// The label shown in tables.
    pub fn label(self) -> &'static str {
        match self {
            Tracking::None => "none",
            Tracking::Lot => "lot",
            Tracking::Serial => "serial",
        }
    }
}

/// One page of items (`Page<ItemRow>`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ItemPage {
    pub items: Vec<Item>,
    pub page: u32,
    pub per_page: u32,
    pub total: u64,
}

/// One non-zero stock level (`GET /inv/stock`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StockLevel {
    pub item: String,
    pub location: String,
    pub on_hand: Decimal,
    pub reserved: Decimal,
    pub available: Decimal,
}

/// The reason a move is recorded (`Reason` on the server).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Receipt,
    Issue,
    Transfer,
    Adjustment,
    Damage,
    Found,
    Count,
}

impl Reason {
    /// Every reason, in the order the form lists them.
    pub const ALL: [Reason; 7] = [
        Reason::Receipt,
        Reason::Issue,
        Reason::Transfer,
        Reason::Adjustment,
        Reason::Damage,
        Reason::Found,
        Reason::Count,
    ];

    /// The wire name, as the server expects it.
    pub fn wire(self) -> &'static str {
        match self {
            Reason::Receipt => "receipt",
            Reason::Issue => "issue",
            Reason::Transfer => "transfer",
            Reason::Adjustment => "adjustment",
            Reason::Damage => "damage",
            Reason::Found => "found",
            Reason::Count => "count",
        }
    }

    /// Parse a wire name from a form's select value.
    pub fn from_wire(text: &str) -> Option<Reason> {
        Reason::ALL.into_iter().find(|reason| reason.wire() == text)
    }
}

/// One recorded move (`MoveRow` on the server). Append-only: a mistake is fixed by a reversing move.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MoveRow {
    pub id: String,
    pub item: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub qty: Decimal,
    pub reason: Reason,
    pub lot: Option<String>,
    pub actor: Option<String>,
    pub at: String,
}

/// The answer to `GET /inv/moves`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Moves {
    pub moves: Vec<MoveRow>,
}

/// One valued line of `GET /inv/valuation`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ValuationLine {
    pub item: String,
    pub qty: Decimal,
    pub unit_cost: Value,
    pub value: Value,
}

/// The answer to `GET /inv/valuation`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Valuation {
    pub items: Vec<ValuationLine>,
    pub total: Value,
}

/// The states a count sheet moves through (`CountStatus` on the server).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountStatus {
    Draft,
    Counting,
    Submitted,
    Approved,
    Cancelled,
}

impl CountStatus {
    /// The label shown on the sheet.
    pub fn label(self) -> &'static str {
        match self {
            CountStatus::Draft => "draft",
            CountStatus::Counting => "counting",
            CountStatus::Submitted => "submitted",
            CountStatus::Approved => "approved",
            CountStatus::Cancelled => "cancelled",
        }
    }
}

/// One line of a count sheet: the book quantity and, once entered, the counted quantity.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CountLine {
    pub item: String,
    pub expected: Decimal,
    pub counted: Option<Decimal>,
}

/// A count sheet (`CountSheet` on the server).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CountSheet {
    pub id: String,
    pub location: String,
    pub status: CountStatus,
    pub lines: Vec<CountLine>,
}

/// The form that records a move. Every field is text until it is checked and sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoveForm {
    pub item: String,
    pub from: String,
    pub to: String,
    pub qty: String,
    pub reason: String,
    pub lot: String,
}

/// The fields of the move form, for error messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveField {
    Item,
    From,
    To,
    Qty,
    Reason,
    Lot,
}

/// Where a post stands. `Done` carries what the server returned.
#[derive(Clone, Debug, PartialEq)]
pub enum PostState<T> {
    Idle,
    InFlight,
    Done(T),
    Failed(ApiError),
}

/// The filters for the stock and move screens. Blank means every item and every location.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub item: String,
    pub location: String,
}

/// Owns the inventory data for one tenant. Built once; the module's screens read it.
pub struct InvState {
    scope: RefCell<Option<String>>,
    generation: Cell<u64>,
    pub items: Signal<Slot<ItemPage>>,
    pub item_page: Signal<u32>,
    pub stock: Signal<Slot<Vec<StockLevel>>>,
    pub stock_filter: Signal<Filter>,
    pub moves: Signal<Slot<Vec<MoveRow>>>,
    pub move_filter: Signal<String>,
    pub move_form: Signal<MoveForm>,
    pub move_post: Signal<PostState<MoveRow>>,
    pub valuation: Signal<Slot<Valuation>>,
    pub count_location: Signal<String>,
    pub count: Signal<Slot<CountSheet>>,
    pub count_entries: Signal<HashMap<String, String>>,
    pub count_post: Signal<PostState<CountSheet>>,
}

impl Default for InvState {
    fn default() -> Self {
        Self {
            scope: RefCell::new(None),
            generation: Cell::new(0),
            items: Signal::new(Slot::Idle),
            item_page: Signal::new(1),
            stock: Signal::new(Slot::Idle),
            stock_filter: Signal::new(Filter::default()),
            moves: Signal::new(Slot::Idle),
            move_filter: Signal::new(String::new()),
            move_form: Signal::new(MoveForm::default()),
            move_post: Signal::new(PostState::Idle),
            valuation: Signal::new(Slot::Idle),
            count_location: Signal::new(String::new()),
            count: Signal::new(Slot::Idle),
            count_entries: Signal::new(HashMap::new()),
            count_post: Signal::new(PostState::Idle),
        }
    }
}

impl InvState {
    /// Drop everything loaded for another tenant, so one tenant never sees another's stock.
    pub fn scope_to(&self, tenant: &str) {
        let mut scope = self.scope.borrow_mut();
        if scope.as_deref() != Some(tenant) {
            *scope = Some(tenant.to_string());
            self.items.set(Slot::Idle);
            self.item_page.set(1);
            self.stock.set(Slot::Idle);
            self.stock_filter.set(Filter::default());
            self.moves.set(Slot::Idle);
            self.move_filter.set(String::new());
            self.move_form.set(MoveForm::default());
            self.move_post.set(PostState::Idle);
            self.valuation.set(Slot::Idle);
            self.count_location.set(String::new());
            self.count.set(Slot::Idle);
            self.count_entries.set(HashMap::new());
            self.count_post.set(PostState::Idle);
        }
    }

    fn next_generation(&self) -> u64 {
        let next = self.generation.get() + 1;
        self.generation.set(next);
        next
    }
}

/// Check the move form (the client side of docs/domains/inv.md section 6). The server repeats the
/// same rules and decides whether the stock is there. An empty list means the form may be sent.
pub fn check_move(form: &MoveForm) -> Vec<(MoveField, String)> {
    let mut problems = Vec::new();
    if form.item.trim().is_empty() {
        problems.push((MoveField::Item, "Choose the item.".to_string()));
    }
    let reason = Reason::from_wire(form.reason.trim());
    if reason.is_none() {
        problems.push((MoveField::Reason, "Choose a reason.".to_string()));
    }
    let from = form.from.trim();
    let to = form.to.trim();
    if from.is_empty() && to.is_empty() {
        problems.push((
            MoveField::From,
            "Enter a from location, a to location, or both.".to_string(),
        ));
    } else if !from.is_empty() && from == to {
        problems.push((
            MoveField::To,
            "A move cannot start and end at the same location.".to_string(),
        ));
    }
    match parse_qty(&form.qty) {
        Some(qty) if qty > Decimal::ZERO => {}
        _ => problems.push((
            MoveField::Qty,
            "Enter a quantity greater than zero.".to_string(),
        )),
    }
    if let Some(reason) = reason {
        if let Some(problem) = direction_problem(reason, !from.is_empty(), !to.is_empty()) {
            problems.push((MoveField::From, problem));
        }
    }
    problems
}

/// Which locations a reason needs. Mirrors `check_shape` on the server (inv.md section 3).
pub fn direction_problem(reason: Reason, has_from: bool, has_to: bool) -> Option<String> {
    let ok = match reason {
        Reason::Receipt | Reason::Found => !has_from && has_to,
        Reason::Issue | Reason::Damage => has_from && !has_to,
        Reason::Transfer => has_from && has_to,
        Reason::Adjustment | Reason::Count => has_from != has_to,
    };
    if ok {
        None
    } else {
        Some(match reason {
            Reason::Receipt | Reason::Found => {
                "A receipt or found move goes into a location: leave from blank and enter to."
                    .to_string()
            }
            Reason::Issue | Reason::Damage => {
                "An issue or damage move comes out of a location: enter from and leave to blank."
                    .to_string()
            }
            Reason::Transfer => "A transfer needs both a from and a to location.".to_string(),
            Reason::Adjustment | Reason::Count => {
                "An adjustment or count needs exactly one of from or to.".to_string()
            }
        })
    }
}

/// Read a quantity: an exact decimal of plain digits, with an optional fraction.
pub fn parse_qty(text: &str) -> Option<Decimal> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    text.parse::<Decimal>().ok()
}

/// The JSON body of `POST /inv/moves`, from a checked form.
pub fn move_body(form: &MoveForm) -> String {
    let qty = parse_qty(&form.qty)
        .map(|q| q.normalize().to_string())
        .unwrap_or_default();
    let location = |text: &str| -> Value {
        if text.trim().is_empty() {
            Value::Null
        } else {
            Value::String(text.trim().to_string())
        }
    };
    let mut body = serde_json::json!({
        "item": form.item.trim(),
        "from": location(&form.from),
        "to": location(&form.to),
        "qty": qty,
        "reason": Reason::from_wire(form.reason.trim()).map(Reason::wire).unwrap_or(""),
    });
    if !form.lot.trim().is_empty() {
        body["lot"] = Value::String(form.lot.trim().to_string());
    }
    body.to_string()
}

/// The text shown for a wire money value, or the raw text if it is not a money value.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => value.to_string(),
    }
}

/// `GET /inv/items?page=&per_page=`.
pub fn items_path(page: u32) -> String {
    format!("/inv/items?page={page}&per_page={ITEM_PAGE_SIZE}")
}

/// `GET /inv/moves?item=&limit=`. A blank item lists moves for every item.
pub fn moves_path(item: &str) -> String {
    if item.trim().is_empty() {
        format!("/inv/moves?limit={MOVE_LIMIT}")
    } else {
        format!(
            "/inv/moves?item={}&limit={MOVE_LIMIT}",
            percent_encode(item.trim())
        )
    }
}

/// The items on `GET /inv/stock` that match the filter. The server returns every non-zero level,
/// so the screen narrows it here.
pub fn filter_stock(levels: &[StockLevel], filter: &Filter) -> Vec<StockLevel> {
    levels
        .iter()
        .filter(|level| filter.item.trim().is_empty() || level.item == filter.item.trim())
        .filter(|level| {
            filter.location.trim().is_empty() || level.location == filter.location.trim()
        })
        .cloned()
        .collect()
}

/// The count entries as the `PUT /inv/counts/{id}` body (`{"lines": [{"item", "counted"}]}`).
/// Only lines with a valid counted quantity are sent; the server reports any that are missing.
pub fn count_body(sheet: &CountSheet, entries: &HashMap<String, String>) -> String {
    let lines: Vec<Value> = sheet
        .lines
        .iter()
        .filter_map(|line| {
            let counted = parse_qty(entries.get(&line.item)?)?;
            Some(serde_json::json!({
                "item": line.item,
                "counted": counted.normalize().to_string(),
            }))
        })
        .collect();
    serde_json::json!({ "lines": lines }).to_string()
}

fn request(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    done: impl FnOnce(Result<String, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api.call_session(&session, now, method, &path, body).await;
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Load one page of items (`GET /inv/items`).
pub fn load_items(state: &AppState, inv: &Rc<InvState>) {
    let generation = inv.next_generation();
    inv.items.set(Slot::Loading(generation));
    let slot = inv.items.clone();
    request(
        state,
        Method::Get,
        items_path(inv.item_page.get()),
        None,
        move |result| {
            let result = result.and_then(|text| decode::<ItemPage>(&text));
            let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
            if waiting {
                slot.set(match result {
                    Ok(page) => Slot::Ready(page),
                    Err(error) => Slot::Failed(error),
                });
            }
        },
    );
}

/// Load the stock levels (`GET /inv/stock`). The screen filters them.
pub fn load_stock(state: &AppState, inv: &Rc<InvState>) {
    let generation = inv.next_generation();
    inv.stock.set(Slot::Loading(generation));
    let slot = inv.stock.clone();
    request(
        state,
        Method::Get,
        "/inv/stock".into(),
        None,
        move |result| {
            let result = result.and_then(|text| {
                #[derive(Deserialize)]
                struct Levels {
                    stock: Vec<StockLevel>,
                }
                decode::<Levels>(&text).map(|levels| levels.stock)
            });
            let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
            if waiting {
                slot.set(match result {
                    Ok(levels) => Slot::Ready(levels),
                    Err(error) => Slot::Failed(error),
                });
            }
        },
    );
}

/// Load the move history (`GET /inv/moves`).
pub fn load_moves(state: &AppState, inv: &Rc<InvState>) {
    let generation = inv.next_generation();
    inv.moves.set(Slot::Loading(generation));
    let slot = inv.moves.clone();
    request(
        state,
        Method::Get,
        moves_path(&inv.move_filter.get()),
        None,
        move |result| {
            let result = result.and_then(|text| decode::<Moves>(&text).map(|m| m.moves));
            let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
            if waiting {
                slot.set(match result {
                    Ok(moves) => Slot::Ready(moves),
                    Err(error) => Slot::Failed(error),
                });
            }
        },
    );
}

/// Load the valuation (`GET /inv/valuation`).
pub fn load_valuation(state: &AppState, inv: &Rc<InvState>) {
    let generation = inv.next_generation();
    inv.valuation.set(Slot::Loading(generation));
    let slot = inv.valuation.clone();
    request(
        state,
        Method::Get,
        "/inv/valuation".into(),
        None,
        move |result| {
            let result = result.and_then(|text| decode::<Valuation>(&text));
            let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
            if waiting {
                slot.set(match result {
                    Ok(valuation) => Slot::Ready(valuation),
                    Err(error) => Slot::Failed(error),
                });
            }
        },
    );
}

/// Post the move (`POST /inv/moves`). Ignored while one is in flight or while the form fails.
pub fn post_move(state: &AppState, inv: &Rc<InvState>) {
    if matches!(inv.move_post.get(), PostState::InFlight) {
        return;
    }
    let form = inv.move_form.get();
    if !check_move(&form).is_empty() {
        return;
    }
    inv.move_post.set(PostState::InFlight);
    let slot = inv.move_post.clone();
    request(
        state,
        Method::Post,
        "/inv/moves".into(),
        Some(move_body(&form)),
        move |result| {
            slot.set(match result.and_then(|text| decode::<MoveRow>(&text)) {
                Ok(row) => PostState::Done(row),
                Err(error) => PostState::Failed(error),
            });
        },
    );
}

/// Load one count sheet (`GET /inv/counts/{id}`).
pub fn load_count(state: &AppState, inv: &Rc<InvState>, id: &str) {
    let generation = inv.next_generation();
    inv.count.set(Slot::Loading(generation));
    let slot = inv.count.clone();
    request(
        state,
        Method::Get,
        format!("/inv/counts/{}", percent_encode(id)),
        None,
        move |result| {
            let result = result.and_then(|text| decode::<CountSheet>(&text));
            let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
            if waiting {
                slot.set(match result {
                    Ok(sheet) => Slot::Ready(sheet),
                    Err(error) => Slot::Failed(error),
                });
            }
        },
    );
}

/// Open a count sheet for a location (`POST /inv/counts`).
pub fn open_count(state: &AppState, inv: &Rc<InvState>) {
    let location = inv.count_location.get();
    if location.trim().is_empty() || matches!(inv.count_post.get(), PostState::InFlight) {
        return;
    }
    inv.count_post.set(PostState::InFlight);
    let slot = inv.count_post.clone();
    let body = serde_json::json!({ "location": location.trim() }).to_string();
    request(
        state,
        Method::Post,
        "/inv/counts".into(),
        Some(body),
        move |result| {
            slot.set(match result.and_then(|text| decode::<CountSheet>(&text)) {
                Ok(sheet) => PostState::Done(sheet),
                Err(error) => PostState::Failed(error),
            });
        },
    );
}

/// Send the counted quantities (`PUT /inv/counts/{id}`).
pub fn enter_counts(state: &AppState, inv: &Rc<InvState>) {
    let Slot::Ready(sheet) = inv.count.get() else {
        return;
    };
    if matches!(inv.count_post.get(), PostState::InFlight) {
        return;
    }
    inv.count_post.set(PostState::InFlight);
    let slot = inv.count_post.clone();
    let path = format!("/inv/counts/{}", percent_encode(&sheet.id));
    let body = count_body(&sheet, &inv.count_entries.get());
    request(state, Method::Put, path, Some(body), move |result| {
        slot.set(match result.and_then(|text| decode::<CountSheet>(&text)) {
            Ok(sheet) => PostState::Done(sheet),
            Err(error) => PostState::Failed(error),
        });
    });
}

/// Run one of the sheet's transitions: `submit`, `approve` or `cancel`.
pub fn count_action(state: &AppState, inv: &Rc<InvState>, id: &str, action: &str) {
    if matches!(inv.count_post.get(), PostState::InFlight) {
        return;
    }
    inv.count_post.set(PostState::InFlight);
    let slot = inv.count_post.clone();
    request(
        state,
        Method::Post,
        format!("/inv/counts/{}/{action}", percent_encode(id)),
        None,
        move |result| {
            slot.set(match result.and_then(|text| decode::<CountSheet>(&text)) {
                Ok(sheet) => PostState::Done(sheet),
                Err(error) => PostState::Failed(error),
            });
        },
    );
}

/// The state for this session. Drops old tenant data first if the tenant has changed.
pub fn inv_state(state: &AppState) -> Rc<InvState> {
    let inv = state.module_state::<InvState>();
    if let Some(session) = state.session.current() {
        inv.scope_to(session.tenant());
    }
    inv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> MoveForm {
        MoveForm {
            item: "item-1".into(),
            from: String::new(),
            to: "bin-A".into(),
            qty: "5".into(),
            reason: "receipt".into(),
            lot: String::new(),
        }
    }

    #[test]
    fn a_receipt_into_one_location_is_valid() {
        assert!(check_move(&form()).is_empty());
    }

    #[test]
    fn quantities_must_be_positive_decimals() {
        for bad in ["", "0", "-1", "1.2.3", "abc"] {
            let mut f = form();
            f.qty = bad.into();
            assert!(
                check_move(&f)
                    .iter()
                    .any(|(field, _)| *field == MoveField::Qty),
                "{bad:?} should be refused"
            );
        }
        assert_eq!(parse_qty("2.5").map(|q| q.to_string()), Some("2.5".into()));
    }

    #[test]
    fn the_direction_must_match_the_reason() {
        let mut issue = form();
        issue.reason = "issue".into();
        // A receipt-style move (to only) is refused for an issue.
        assert!(check_move(&issue)
            .iter()
            .any(|(field, _)| *field == MoveField::From));
        issue.from = "bin-A".into();
        issue.to = String::new();
        assert!(check_move(&issue).is_empty());
    }

    #[test]
    fn a_transfer_needs_both_locations_and_they_must_differ() {
        let mut transfer = form();
        transfer.reason = "transfer".into();
        assert!(!check_move(&transfer).is_empty());
        transfer.from = "bin-A".into();
        transfer.to = "bin-A".into();
        assert!(check_move(&transfer)
            .iter()
            .any(|(field, _)| *field == MoveField::To));
        transfer.to = "bin-B".into();
        assert!(check_move(&transfer).is_empty());
    }

    #[test]
    fn a_missing_item_or_reason_is_refused() {
        let mut f = form();
        f.item = String::new();
        f.reason = "nonsense".into();
        let problems = check_move(&f);
        assert!(problems.iter().any(|(field, _)| *field == MoveField::Item));
        assert!(problems
            .iter()
            .any(|(field, _)| *field == MoveField::Reason));
    }

    #[test]
    fn the_move_body_sends_nulls_for_missing_locations() {
        let body: Value = serde_json::from_str(&move_body(&form())).unwrap();
        assert_eq!(body["from"], Value::Null);
        assert_eq!(body["to"], "bin-A");
        assert_eq!(body["reason"], "receipt");
        assert_eq!(body["qty"], "5");
        assert!(body.get("lot").is_none());
    }

    #[test]
    fn stock_filters_narrow_the_server_list() {
        let level = |item: &str, location: &str| StockLevel {
            item: item.into(),
            location: location.into(),
            on_hand: Decimal::ONE,
            reserved: Decimal::ZERO,
            available: Decimal::ONE,
        };
        let levels = vec![level("a", "x"), level("a", "y"), level("b", "x")];
        let by_item = filter_stock(
            &levels,
            &Filter {
                item: "a".into(),
                location: String::new(),
            },
        );
        assert_eq!(by_item.len(), 2);
        let both = filter_stock(
            &levels,
            &Filter {
                item: "a".into(),
                location: "y".into(),
            },
        );
        assert_eq!(both, vec![level("a", "y")]);
    }

    #[test]
    fn count_body_sends_only_entered_lines() {
        let sheet = CountSheet {
            id: "c1".into(),
            location: "loc".into(),
            status: CountStatus::Counting,
            lines: vec![
                CountLine {
                    item: "a".into(),
                    expected: Decimal::from(4),
                    counted: None,
                },
                CountLine {
                    item: "b".into(),
                    expected: Decimal::from(2),
                    counted: None,
                },
            ],
        };
        let mut entries = HashMap::new();
        entries.insert("a".to_string(), "3".to_string());
        entries.insert("b".to_string(), "not a number".to_string());
        let body: Value = serde_json::from_str(&count_body(&sheet, &entries)).unwrap();
        let lines = body["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["item"], "a");
        assert_eq!(lines[0]["counted"], "3");
    }

    #[test]
    fn paths_encode_the_item_and_page() {
        assert_eq!(items_path(2), "/inv/items?page=2&per_page=50");
        assert_eq!(moves_path(""), "/inv/moves?limit=100");
        assert_eq!(moves_path("a b"), "/inv/moves?item=a%20b&limit=100");
    }

    #[test]
    fn a_money_object_or_bare_string_is_shown_with_its_currency() {
        assert_eq!(
            money_text(&serde_json::json!({"amount": "12.5", "currency": "USD"})),
            "12.50 USD"
        );
        assert_eq!(money_text(&Value::String("3".into())), "3.00");
    }
}
