//! The warehouse module's data: the stock lookup, the receipt form, and the requests behind them.
//!
//! The server owns the stock. The app shows what `GET /wms/stock` returned and sends a receipt
//! with `POST /wms/receipts`; it never changes a quantity itself. Quantities are whole numbers, as
//! the engine stores them (docs/domains/wms.md section 4).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use serde::Deserialize;
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{now_unix, AppState};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::config;
use tpt_appfront::prelude::Signal;

/// One loaded value. `Loading` carries the request's generation, so a late answer to an old
/// request never overwrites a newer one.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot<T> {
    Idle,
    Loading(u64),
    Ready(T),
    Failed(ApiError),
}

/// One lot of stock at a bin (`lots` in the stock response).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Lot {
    pub lot: String,
    pub expiry: Option<String>,
    pub on_hand: u32,
    #[serde(default)]
    pub serials: Vec<String>,
}

/// The answer to `GET /wms/stock`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stock {
    pub bin: String,
    pub item: String,
    pub on_hand: i64,
    pub version: u64,
    pub lots: Vec<Lot>,
}

/// The answer to a successful `POST /wms/receipts`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Received {
    pub lot: String,
    pub qty: u32,
    pub on_hand: i64,
    pub version: u64,
}

/// The stock lookup: which item at which bin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lookup {
    pub bin: String,
    pub item: String,
}

/// The receipt form. Every field is text until it is checked and sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Receipt {
    pub bin: String,
    pub item: String,
    pub lot: String,
    pub qty: String,
    pub expiry: String,
    /// The stock version the user last read, sent as `expected_version`. Blank sends none.
    pub version: String,
}

/// The fields of the receipt form, for error messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiptField {
    Bin,
    Item,
    Lot,
    Qty,
    Expiry,
    Version,
}

/// Where the last receipt stands.
#[derive(Clone, Debug, PartialEq)]
pub enum PostState {
    Idle,
    InFlight,
    Received(Received),
    /// 412: the stock changed since the version the user read. Reload the stock, then retry.
    VersionChanged,
    Failed(ApiError),
}

/// The answer to a successful `POST /wms/picks`: where the quantity came from.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Picked {
    pub consumed: Vec<Consumed>,
}

/// One lot a pick took from.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Consumed {
    pub lot: String,
    pub qty: u32,
    #[serde(default)]
    pub serials: Vec<String>,
}

/// The pick form: an item taken from one bin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pick {
    pub item: String,
    pub bin: String,
    pub qty: String,
    /// Optional: take from this lot. Blank takes the earliest-expiring lots first.
    pub lot: String,
    /// The stock version the user last read, sent as `expected_version`. Blank sends none.
    pub version: String,
}

/// The fields of the pick form, for error messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickField {
    Item,
    Bin,
    Qty,
    Lot,
    Version,
}

/// Where the last pick stands.
#[derive(Clone, Debug, PartialEq)]
pub enum PickState {
    Idle,
    InFlight,
    Picked(Picked),
    /// 412: the stock changed since the version the user read.
    VersionChanged,
    /// Includes the 409 shortage: the server's message says what is short.
    Failed(ApiError),
}

/// One line on a pallet: a quantity of one item in one lot.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PalletLine {
    pub sku: String,
    pub lot: String,
    pub qty: u32,
}

/// The answer to `GET /wms/pallets/{lpn}`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pallet {
    pub id: String,
    pub location: String,
    pub lines: Vec<PalletLine>,
}

/// Where the last move of a pallet stands.
#[derive(Clone, Debug, PartialEq)]
pub enum MoveState {
    Idle,
    InFlight,
    /// The pallet is now at this bin.
    Moved {
        lpn: String,
        bin: String,
    },
    Failed(ApiError),
}

/// The reason a count reconciles with. The server takes these three codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountReason {
    Found,
    Damage,
    Manual,
}

impl CountReason {
    /// The code the server takes (`Reason` in the wms crate).
    pub fn code(self) -> &'static str {
        match self {
            CountReason::Found => "Found",
            CountReason::Damage => "Damage",
            CountReason::Manual => "Manual",
        }
    }

    /// The three reasons, in the order the screen offers them.
    pub const ALL: [CountReason; 3] =
        [CountReason::Found, CountReason::Damage, CountReason::Manual];
}

/// A cycle count for one bin: the server's id and the items the count covers.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CountTask {
    pub id: String,
    pub bin: String,
    pub lines: Vec<String>,
}

/// One item's reconciliation, as the server reports it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Adjustment {
    pub item: String,
    pub bin: String,
    pub expected: i64,
    pub counted: i64,
    pub delta: i64,
    pub reason: String,
    pub new_on_hand: i64,
}

#[derive(Deserialize)]
struct Reconciled {
    results: Vec<Adjustment>,
}

/// Where starting a count stands.
#[derive(Clone, Debug, PartialEq)]
pub enum CountStart {
    Idle,
    InFlight,
    Failed(ApiError),
}

/// Where posting the counted quantities stands.
#[derive(Clone, Debug, PartialEq)]
pub enum CountPost {
    Idle,
    InFlight,
    Done(Vec<Adjustment>),
    /// 404 after a count is posted means it was already reconciled; the screen says so.
    Failed(ApiError),
}

/// The most bins one wave may plan over (the server's `MAX_WAVE_BINS`).
pub const MAX_WAVE_BINS: usize = 500;

/// One bin of a wave: its id and where it sits on the floor.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveStop {
    pub id: String,
    pub x: i32,
    pub y: i32,
}

/// The distances the four picker-path strategies give for a wave.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct WaveDistances {
    pub naive: f64,
    pub nearest_neighbor: f64,
    pub batch: f64,
    pub s_shape: f64,
}

/// The server's answer to a wave: the strategy with the shortest path, the distances, and the
/// bins in the order to walk them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct WavePlan {
    pub id: String,
    pub best: String,
    pub distances: WaveDistances,
    pub route: Vec<String>,
}

/// The pick list of a wave, in route order, as the server kept it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PickRoute {
    pub id: String,
    pub route: Vec<String>,
}

/// Where loading a pick list stands.
#[derive(Clone, Debug, PartialEq)]
pub enum PickListState {
    Idle,
    Loading,
    Loaded(PickRoute),
    Failed(ApiError),
}

/// Where planning a wave stands.
#[derive(Clone, Debug, PartialEq)]
pub enum WaveState {
    Idle,
    InFlight,
    Planned(WavePlan),
    Failed(ApiError),
}

/// The warehouse module's state. Shared through `AppState::module_state`.
pub struct WmsState {
    scope: RefCell<Option<String>>,
    generation: Cell<u64>,
    pub lookup: Signal<Lookup>,
    pub stock: Signal<Slot<Stock>>,
    pub receipt: Signal<Receipt>,
    pub post: Signal<PostState>,
    pub pick: Signal<Pick>,
    pub pick_post: Signal<PickState>,
    pub pallets: Signal<HashMap<String, Slot<Pallet>>>,
    /// The bin typed into the move form.
    pub move_bin: Signal<String>,
    pub move_post: Signal<MoveState>,
    pub count: Signal<Option<CountTask>>,
    pub count_start: Signal<CountStart>,
    pub count_bin: Signal<String>,
    /// The counted quantity typed for each item, by item id.
    pub count_entries: Signal<HashMap<String, String>>,
    pub count_reason: Signal<Option<CountReason>>,
    pub count_post: Signal<CountPost>,
    /// The wave's bins, as typed: one per entry, `bin-id x y`, entries separated by semicolons.
    pub wave_bins: Signal<String>,
    pub wave: Signal<WaveState>,
    /// The wave id typed on the pick list screen.
    pub pick_list_wave: Signal<String>,
    pub pick_list: Signal<PickListState>,
}

impl Default for WmsState {
    fn default() -> Self {
        Self {
            scope: RefCell::new(None),
            generation: Cell::new(0),
            lookup: Signal::new(Lookup::default()),
            stock: Signal::new(Slot::Idle),
            receipt: Signal::new(Receipt::default()),
            post: Signal::new(PostState::Idle),
            pick: Signal::new(Pick::default()),
            pick_post: Signal::new(PickState::Idle),
            pallets: Signal::new(HashMap::new()),
            move_bin: Signal::new(String::new()),
            move_post: Signal::new(MoveState::Idle),
            count: Signal::new(None),
            count_start: Signal::new(CountStart::Idle),
            count_bin: Signal::new(String::new()),
            count_entries: Signal::new(HashMap::new()),
            count_reason: Signal::new(None),
            count_post: Signal::new(CountPost::Idle),
            wave_bins: Signal::new(String::new()),
            wave: Signal::new(WaveState::Idle),
            pick_list_wave: Signal::new(String::new()),
            pick_list: Signal::new(PickListState::Idle),
        }
    }
}

impl WmsState {
    /// Drop everything loaded for another tenant, so one tenant never sees another's stock.
    pub fn scope_to(&self, tenant: &str) {
        let mut scope = self.scope.borrow_mut();
        if scope.as_deref() != Some(tenant) {
            *scope = Some(tenant.to_string());
            self.stock.set(Slot::Idle);
            self.receipt.set(Receipt::default());
            self.post.set(PostState::Idle);
            self.pick.set(Pick::default());
            self.pick_post.set(PickState::Idle);
            self.pallets.set(HashMap::new());
            self.move_bin.set(String::new());
            self.move_post.set(MoveState::Idle);
            self.count.set(None);
            self.count_start.set(CountStart::Idle);
            self.count_entries.set(HashMap::new());
            self.count_reason.set(None);
            self.count_post.set(CountPost::Idle);
            self.wave_bins.set(String::new());
            self.wave.set(WaveState::Idle);
            self.pick_list_wave.set(String::new());
            self.pick_list.set(PickListState::Idle);
        }
    }

    fn next_generation(&self) -> u64 {
        let next = self.generation.get() + 1;
        self.generation.set(next);
        next
    }
}

/// Check the receipt form. The server repeats these checks; these only save a round trip. Each
/// problem names its field.
pub fn check_receipt(receipt: &Receipt) -> Vec<(ReceiptField, String)> {
    let mut problems = Vec::new();
    if receipt.bin.trim().is_empty() {
        problems.push((ReceiptField::Bin, "Enter the bin.".to_string()));
    }
    if receipt.item.trim().is_empty() {
        problems.push((ReceiptField::Item, "Enter the item.".to_string()));
    }
    if receipt.lot.trim().is_empty() {
        problems.push((ReceiptField::Lot, "Enter the lot number.".to_string()));
    }
    match whole_number(receipt.qty.trim()) {
        Some(qty) if qty >= 1 => {}
        _ => problems.push((
            ReceiptField::Qty,
            "Quantity must be a whole number of at least 1.".to_string(),
        )),
    }
    let expiry = receipt.expiry.trim();
    if !expiry.is_empty() && !plausible_date(expiry) {
        problems.push((
            ReceiptField::Expiry,
            "Expiry must be a date as YYYY-MM-DD.".to_string(),
        ));
    }
    let version = receipt.version.trim();
    if !version.is_empty() && whole_number(version).is_none() {
        problems.push((
            ReceiptField::Version,
            "The version must be a whole number.".to_string(),
        ));
    }
    problems
}

/// Digits only, no sign, no decimal point. Returns `None` for anything else.
fn whole_number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The shape `YYYY-MM-DD` with a month of 1 to 12 and a day of 1 to 31. The server checks the
/// calendar; this only catches typing errors.
fn plausible_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return false;
    }
    let all_digits = parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()));
    let month: u32 = parts[1].parse().unwrap_or(0);
    let day: u32 = parts[2].parse().unwrap_or(0);
    all_digits && (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// The request body for `POST /wms/receipts`. Assumes the form has passed [`check_receipt`].
pub fn receipt_body(receipt: &Receipt) -> String {
    let expiry = receipt.expiry.trim();
    let version = receipt.version.trim();
    serde_json::json!({
        "bin": receipt.bin.trim(),
        "item": receipt.item.trim(),
        "lot": receipt.lot.trim(),
        "qty": whole_number(receipt.qty.trim()).unwrap_or(0),
        "expiry": if expiry.is_empty() { serde_json::Value::Null } else { expiry.into() },
        "expected_version": whole_number(version),
    })
    .to_string()
}

/// The path for `GET /wms/stock`, with the item and bin percent-encoded.
pub fn stock_path(lookup: &Lookup) -> String {
    format!(
        "/wms/stock?item={}&bin={}",
        percent_encode(lookup.item.trim()),
        percent_encode(lookup.bin.trim())
    )
}

/// Send one request as the signed-in session, then decode the answer.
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

/// Load the stock for the lookup (`GET /wms/stock`).
pub fn load_stock(state: &AppState, wms: &Rc<WmsState>) {
    let lookup = wms.lookup.get();
    if lookup.bin.trim().is_empty() || lookup.item.trim().is_empty() {
        wms.stock.set(Slot::Failed(ApiError::BadRequest(
            "Enter the bin and the item to see their stock.".into(),
        )));
        return;
    }
    let generation = wms.next_generation();
    wms.stock.set(Slot::Loading(generation));
    let slot = wms.stock.clone();
    request(
        state,
        Method::Get,
        stock_path(&lookup),
        None,
        move |result| {
            let result = result.and_then(|text| decode::<Stock>(&text));
            let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
            if waiting {
                slot.set(match result {
                    Ok(stock) => Slot::Ready(stock),
                    Err(error) => Slot::Failed(error),
                });
            }
        },
    );
}

/// Post the receipt (`POST /wms/receipts`). Does nothing while one is in flight or while the form
/// fails its checks.
pub fn post_receipt(state: &AppState, wms: &Rc<WmsState>) {
    if matches!(wms.post.get(), PostState::InFlight) {
        return;
    }
    let receipt = wms.receipt.get();
    if !check_receipt(&receipt).is_empty() {
        return;
    }
    wms.post.set(PostState::InFlight);
    let slot = wms.post.clone();
    let body = receipt_body(&receipt);
    request(
        state,
        Method::Post,
        "/wms/receipts".into(),
        Some(body),
        move |result| {
            slot.set(match result {
                Ok(text) => match decode::<Received>(&text) {
                    Ok(received) => PostState::Received(received),
                    Err(error) => PostState::Failed(error),
                },
                Err(ApiError::VersionChanged) => PostState::VersionChanged,
                Err(error) => PostState::Failed(error),
            });
        },
    );
}

/// Check the pick form. The server repeats these checks and decides whether the stock is there.
pub fn check_pick(pick: &Pick) -> Vec<(PickField, String)> {
    let mut problems = Vec::new();
    if pick.item.trim().is_empty() {
        problems.push((PickField::Item, "Enter the item.".to_string()));
    }
    if pick.bin.trim().is_empty() {
        problems.push((PickField::Bin, "Enter the bin.".to_string()));
    }
    match whole_number(pick.qty.trim()) {
        Some(qty) if qty >= 1 => {}
        _ => problems.push((
            PickField::Qty,
            "Quantity must be a whole number of at least 1.".to_string(),
        )),
    }
    let version = pick.version.trim();
    if !version.is_empty() && whole_number(version).is_none() {
        problems.push((
            PickField::Version,
            "The version must be a whole number.".to_string(),
        ));
    }
    problems
}

/// The request body for `POST /wms/picks` (a bin pick). Assumes the form has passed [`check_pick`].
pub fn pick_body(pick: &Pick) -> String {
    let lot = pick.lot.trim();
    let version = pick.version.trim();
    serde_json::json!({
        "item": pick.item.trim(),
        "bin": pick.bin.trim(),
        "qty": whole_number(pick.qty.trim()).unwrap_or(0),
        "lot": if lot.is_empty() { serde_json::Value::Null } else { lot.into() },
        "expected_version": whole_number(version),
    })
    .to_string()
}

/// Post the pick (`POST /wms/picks`). Does nothing while one is in flight or the form fails checks.
pub fn post_pick(state: &AppState, wms: &Rc<WmsState>) {
    if matches!(wms.pick_post.get(), PickState::InFlight) {
        return;
    }
    let pick = wms.pick.get();
    if !check_pick(&pick).is_empty() {
        return;
    }
    wms.pick_post.set(PickState::InFlight);
    let slot = wms.pick_post.clone();
    let body = pick_body(&pick);
    request(
        state,
        Method::Post,
        "/wms/picks".into(),
        Some(body),
        move |result| {
            slot.set(match result {
                Ok(text) => match decode::<Picked>(&text) {
                    Ok(picked) => PickState::Picked(picked),
                    Err(error) => PickState::Failed(error),
                },
                Err(ApiError::VersionChanged) => PickState::VersionChanged,
                Err(error) => PickState::Failed(error),
            });
        },
    );
}

/// The pallet's slot, starting a load the first time a screen asks for it (as the GL balance does).
pub fn pallet_slot_loaded(state: &AppState, wms: &Rc<WmsState>, lpn: &str) -> Slot<Pallet> {
    let current = wms.pallets.with(|map| map.get(lpn).cloned());
    if current.is_none() {
        load_pallet(state, wms, lpn);
    }
    wms.pallets
        .with(|map| map.get(lpn).cloned())
        .unwrap_or(Slot::Idle)
}

/// Load one pallet (`GET /wms/pallets/{lpn}`).
pub fn load_pallet(state: &AppState, wms: &Rc<WmsState>, lpn: &str) {
    let generation = wms.next_generation();
    set_pallet(wms, lpn, Slot::Loading(generation));
    let wms_done = wms.clone();
    let key = lpn.to_string();
    request(
        state,
        Method::Get,
        format!("/wms/pallets/{}", percent_encode(lpn)),
        None,
        move |result| {
            let result = result.and_then(|text| decode::<Pallet>(&text));
            let waiting = wms_done
                .pallets
                .with(|map| matches!(map.get(&key), Some(Slot::Loading(g)) if *g == generation));
            if waiting {
                set_pallet(
                    &wms_done,
                    &key,
                    match result {
                        Ok(pallet) => Slot::Ready(pallet),
                        Err(error) => Slot::Failed(error),
                    },
                );
            }
        },
    );
}

fn set_pallet(wms: &WmsState, lpn: &str, slot: Slot<Pallet>) {
    let mut map = wms.pallets.get();
    map.insert(lpn.to_string(), slot);
    wms.pallets.set(map);
}

/// Move a pallet to the bin in the move form (`POST /wms/pallets/{lpn}/move`). On success the
/// pallet is reloaded, so the screen shows where it is now.
pub fn post_move(state: &AppState, wms: &Rc<WmsState>, lpn: &str) {
    if matches!(wms.move_post.get(), MoveState::InFlight) {
        return;
    }
    let bin = wms.move_bin.get();
    if bin.trim().is_empty() {
        wms.move_post.set(MoveState::Failed(ApiError::BadRequest(
            "Enter the bin to move the pallet to.".into(),
        )));
        return;
    }
    wms.move_post.set(MoveState::InFlight);
    let body = serde_json::json!({ "bin": bin.trim() }).to_string();
    let slot = wms.move_post.clone();
    let wms_done = wms.clone();
    let state_done = state.clone();
    let lpn_owned = lpn.to_string();
    let bin_owned = bin.trim().to_string();
    request(
        state,
        Method::Post,
        format!("/wms/pallets/{}/move", percent_encode(lpn)),
        Some(body),
        move |result| match result {
            Ok(_) => {
                slot.set(MoveState::Moved {
                    lpn: lpn_owned.clone(),
                    bin: bin_owned,
                });
                load_pallet(&state_done, &wms_done, &lpn_owned);
            }
            Err(error) => slot.set(MoveState::Failed(error)),
        },
    );
}

/// Read the wave's bins from the text field. Returns the bins, or the problems to show.
pub fn check_wave(text: &str) -> Result<Vec<WaveStop>, Vec<String>> {
    if text.trim().is_empty() {
        return Err(vec![
            "Enter at least one bin, as: bin id x y; bin id x y".to_string()
        ]);
    }
    let mut stops = Vec::new();
    let mut problems = Vec::new();
    for (index, entry) in text.split(';').enumerate() {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let parts: Vec<&str> = entry.split_whitespace().collect();
        let number = index + 1;
        match parts.as_slice() {
            [id, x, y] => match (x.parse::<i32>(), y.parse::<i32>()) {
                (Ok(x), Ok(y)) => stops.push(WaveStop {
                    id: id.to_string(),
                    x,
                    y,
                }),
                _ => problems.push(format!("Bin {number}: the x and y must be whole numbers.")),
            },
            _ => problems.push(format!("Bin {number}: enter the bin id, then x and y.")),
        }
    }
    if stops.is_empty() && problems.is_empty() {
        problems.push("Enter at least one bin, as: bin id x y; bin id x y".to_string());
    }
    if stops.len() > MAX_WAVE_BINS {
        problems.push(format!("A wave takes at most {MAX_WAVE_BINS} bins."));
    }
    if problems.is_empty() {
        Ok(stops)
    } else {
        Err(problems)
    }
}

/// Load a wave's pick list (`GET /wms/waves/{id}`). Does nothing without a wave id.
pub fn load_pick_list(state: &AppState, wms: &Rc<WmsState>) {
    let wave = wms.pick_list_wave.get().trim().to_string();
    if wave.is_empty() {
        wms.pick_list
            .set(PickListState::Failed(ApiError::BadRequest(
                "Enter the wave id.".into(),
            )));
        return;
    }
    wms.pick_list.set(PickListState::Loading);
    let slot = wms.pick_list.clone();
    request(
        state,
        Method::Get,
        format!("/wms/waves/{}", percent_encode(&wave)),
        None,
        move |result| {
            slot.set(match result.and_then(|text| decode::<PickRoute>(&text)) {
                Ok(route) => PickListState::Loaded(route),
                Err(error) => PickListState::Failed(error),
            });
        },
    );
}

/// Plan a wave over the bins typed in the form (`POST /wms/waves`). Does nothing while a plan is in
/// flight or the bins do not check.
pub fn post_wave(state: &AppState, wms: &Rc<WmsState>) {
    if matches!(wms.wave.get(), WaveState::InFlight) {
        return;
    }
    let Ok(stops) = check_wave(&wms.wave_bins.get()) else {
        return;
    };
    let bins: Vec<serde_json::Value> = stops
        .iter()
        .map(|stop| serde_json::json!({ "id": stop.id, "x": stop.x, "y": stop.y }))
        .collect();
    let body = serde_json::json!({ "bins": bins }).to_string();
    wms.wave.set(WaveState::InFlight);
    let slot = wms.wave.clone();
    request(
        state,
        Method::Post,
        "/wms/waves".into(),
        Some(body),
        move |result| {
            slot.set(match result.and_then(|text| decode::<WavePlan>(&text)) {
                Ok(plan) => WaveState::Planned(plan),
                Err(error) => WaveState::Failed(error),
            });
        },
    );
}

/// Check the counted quantities and the reason before posting. The server repeats these checks.
/// Each problem is a sentence the screen can show.
pub fn check_count(
    task: &CountTask,
    entries: &HashMap<String, String>,
    reason: Option<CountReason>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for line in &task.lines {
        match entries.get(line).map(|v| v.trim()) {
            None | Some("") => problems.push(format!("Enter the counted quantity for {line}.")),
            Some(value) if whole_number(value).is_none() => {
                problems.push(format!("The count for {line} must be a whole number."))
            }
            Some(_) => {}
        }
    }
    if reason.is_none() {
        problems.push("Choose a reason for the count.".to_string());
    }
    problems
}

/// Start a count for the bin typed in the form (`POST /wms/counts`).
pub fn start_count(state: &AppState, wms: &Rc<WmsState>) {
    if matches!(wms.count_start.get(), CountStart::InFlight) {
        return;
    }
    let bin = wms.count_bin.get();
    if bin.trim().is_empty() {
        wms.count_start.set(CountStart::Failed(ApiError::BadRequest(
            "Enter the bin to count.".into(),
        )));
        return;
    }
    wms.count_start.set(CountStart::InFlight);
    let body = serde_json::json!({ "bin": bin.trim() }).to_string();
    let wms_done = wms.clone();
    request(
        state,
        Method::Post,
        "/wms/counts".into(),
        Some(body),
        move |result| match result.and_then(|text| decode::<CountTask>(&text)) {
            Ok(task) => {
                wms_done.count.set(Some(task));
                wms_done.count_entries.set(HashMap::new());
                wms_done.count_reason.set(None);
                wms_done.count_post.set(CountPost::Idle);
                wms_done.count_start.set(CountStart::Idle);
            }
            Err(error) => wms_done.count_start.set(CountStart::Failed(error)),
        },
    );
}

/// Post the counted quantities and the reason (`POST /wms/counts/{id}/reconcile`). Does nothing
/// while a post is in flight or the form fails its checks.
pub fn post_count(state: &AppState, wms: &Rc<WmsState>) {
    if matches!(wms.count_post.get(), CountPost::InFlight) {
        return;
    }
    let Some(task) = wms.count.get() else { return };
    let entries = wms.count_entries.get();
    let Some(reason) = wms.count_reason.get() else {
        return;
    };
    if !check_count(&task, &entries, Some(reason)).is_empty() {
        return;
    }
    let counts: Vec<serde_json::Value> = task
        .lines
        .iter()
        .map(|line| {
            let counted = entries
                .get(line)
                .and_then(|v| whole_number(v.trim()))
                .unwrap_or(0);
            serde_json::json!({ "item": line, "counted": counted })
        })
        .collect();
    let body = serde_json::json!({ "reason": reason.code(), "counts": counts }).to_string();
    wms.count_post.set(CountPost::InFlight);
    let slot = wms.count_post.clone();
    request(
        state,
        Method::Post,
        format!("/wms/counts/{}/reconcile", percent_encode(&task.id)),
        Some(body),
        move |result| {
            slot.set(match result.and_then(|text| decode::<Reconciled>(&text)) {
                Ok(done) => CountPost::Done(done.results),
                Err(error) => CountPost::Failed(error),
            });
        },
    );
}
