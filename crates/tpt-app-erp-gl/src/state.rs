//! The GL module's data: what has been loaded, what the journal draft holds, and the requests that
//! fill it. Every value here is a [`Signal`], so a change re-renders the screens that read it.
//!
//! The data is the server's. The app shows what `GET` returned and refreshes after a post; it never
//! computes a balance itself (spec 5.4). The only sums here are the live check on the draft, which
//! is advisory: the server repeats it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::gl::{
    self, Account, Balance, BalanceSheet, IncomeStatement, Leg, Period, PostRequest, Side,
    TrialBalance,
};
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{now_unix, AppState};
use tpt_app_erp_core::config;
use tpt_app_erp_core::lines::{Lines, SubmitBlock};
use tpt_app_erp_core::money::format_amount;
use tpt_appfront::prelude::Signal;

/// One loaded value. `Loading` carries the request's generation, so a late answer to an old
/// request never overwrites the answer to a newer one.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot<T> {
    Idle,
    Loading(u64),
    Ready(T),
    Failed(ApiError),
}

/// The chart of accounts sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Code,
    Name,
    Kind,
}

/// What a leg of the draft posts to: an account and a side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegKind {
    /// The account id. Empty until one is chosen.
    pub account: String,
    pub side: Side,
}

/// The journal entry being typed.
#[derive(Clone)]
pub struct Draft {
    pub period: String,
    pub memo: String,
    pub legs: Lines<LegKind>,
}

impl Draft {
    /// A new entry: an empty period and memo, and two legs, one per side.
    pub fn blank() -> Self {
        let mut legs = Lines::new();
        legs.add(
            LegKind {
                account: String::new(),
                side: Side::Debit,
            },
            "",
        );
        legs.add(
            LegKind {
                account: String::new(),
                side: Side::Credit,
            },
            "",
        );
        Self {
            period: String::new(),
            memo: String::new(),
            legs,
        }
    }
}

/// Where the last post stands.
#[derive(Debug, Clone, PartialEq)]
pub enum PostState {
    Idle,
    InFlight,
    /// The server's transaction id.
    Posted(String),
    Failed(ApiError),
}

/// The GL module's state. Shared through `AppState::module_state`.
pub struct GlState {
    /// The tenant the loaded data belongs to. Data is dropped when the tenant changes.
    scope: RefCell<Option<String>>,
    generation: Cell<u64>,
    pub accounts: Signal<Slot<Vec<Account>>>,
    pub balances: Signal<HashMap<String, Slot<Balance>>>,
    pub trial: Signal<Slot<TrialBalance>>,
    pub income: Signal<Slot<IncomeStatement>>,
    pub balance_sheet: Signal<Slot<BalanceSheet>>,
    pub periods: Signal<Slot<Vec<Period>>>,
    /// The last refused period move, shown beside the list until the next move.
    pub period_error: Signal<Option<ApiError>>,
    pub sort: Signal<SortKey>,
    pub draft: Signal<Draft>,
    pub post: Signal<PostState>,
}

impl Default for GlState {
    fn default() -> Self {
        Self {
            scope: RefCell::new(None),
            generation: Cell::new(0),
            accounts: Signal::new(Slot::Idle),
            balances: Signal::new(HashMap::new()),
            trial: Signal::new(Slot::Idle),
            income: Signal::new(Slot::Idle),
            balance_sheet: Signal::new(Slot::Idle),
            periods: Signal::new(Slot::Idle),
            period_error: Signal::new(None),
            sort: Signal::new(SortKey::Code),
            draft: Signal::new(Draft::blank()),
            post: Signal::new(PostState::Idle),
        }
    }
}

impl GlState {
    /// Drop everything loaded for another tenant, so one tenant never sees another's ledger.
    pub fn scope_to(&self, tenant: &str) {
        let mut scope = self.scope.borrow_mut();
        if scope.as_deref() != Some(tenant) {
            *scope = Some(tenant.to_string());
            self.accounts.set(Slot::Idle);
            self.balances.set(HashMap::new());
            self.trial.set(Slot::Idle);
            self.income.set(Slot::Idle);
            self.balance_sheet.set(Slot::Idle);
            self.periods.set(Slot::Idle);
            self.period_error.set(None);
            self.draft.set(Draft::blank());
            self.post.set(PostState::Idle);
        }
    }

    fn next_generation(&self) -> u64 {
        let next = self.generation.get() + 1;
        self.generation.set(next);
        next
    }
}

/// Send one request as the signed-in session, decode the answer, and pass the result to `done`.
/// The session supplies the bearer; an expired session is signed out before anything is sent.
fn send<T: 'static>(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    decode: fn(&str) -> Result<T, ApiError>,
    done: impl FnOnce(Result<T, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = match api.call_session(&session, now, method, &path, body).await {
            Ok(text) => decode(&text),
            Err(error) => Err(error),
        };
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

/// Store `result` in `slot` only if the slot still waits for request `generation`.
fn finish<T: Clone + 'static>(
    slot: &Signal<Slot<T>>,
    generation: u64,
    result: Result<T, ApiError>,
) {
    let waiting = slot.with(|s| matches!(s, Slot::Loading(g) if *g == generation));
    if waiting {
        slot.set(match result {
            Ok(value) => Slot::Ready(value),
            Err(error) => Slot::Failed(error),
        });
    }
}

/// Load the chart of accounts.
pub fn load_accounts(state: &AppState, gl: &Rc<GlState>) {
    let generation = gl.next_generation();
    gl.accounts.set(Slot::Loading(generation));
    let slot = gl.accounts.clone();
    send(
        state,
        Method::Get,
        "/gl/accounts".into(),
        None,
        gl::decode_accounts,
        move |result| finish(&slot, generation, result),
    );
}

/// Load one report from `path` into `slot`, as the signed-in session.
fn load_report<T: Clone + 'static>(
    state: &AppState,
    gl: &Rc<GlState>,
    slot: &Signal<Slot<T>>,
    path: &str,
    decode: fn(&str) -> Result<T, ApiError>,
) {
    let generation = gl.next_generation();
    slot.set(Slot::Loading(generation));
    let slot = slot.clone();
    send(
        state,
        Method::Get,
        path.into(),
        None,
        decode,
        move |result| finish(&slot, generation, result),
    );
}

/// The report in `slot`, loaded with `load` the first time it is asked for.
fn report_slot<T: Clone + 'static>(
    state: &AppState,
    gl: &Rc<GlState>,
    slot: &Signal<Slot<T>>,
    load: fn(&AppState, &Rc<GlState>),
) -> Slot<T> {
    if matches!(slot.get(), Slot::Idle) {
        load(state, gl);
    }
    slot.get()
}

/// Load the trial balance (`GET /gl/trial-balance`).
pub fn load_trial_balance(state: &AppState, gl: &Rc<GlState>) {
    load_report(
        state,
        gl,
        &gl.trial,
        "/gl/trial-balance",
        gl::decode_trial_balance,
    );
}

/// The trial balance when it has not been asked for yet, then what is there now.
pub fn trial_slot(state: &AppState, gl: &Rc<GlState>) -> Slot<TrialBalance> {
    report_slot(state, gl, &gl.trial, load_trial_balance)
}

/// Load the income statement (`GET /gl/reports/income-statement`).
pub fn load_income_statement(state: &AppState, gl: &Rc<GlState>) {
    load_report(
        state,
        gl,
        &gl.income,
        "/gl/reports/income-statement",
        gl::decode_income_statement,
    );
}

/// The income statement when it has not been asked for yet, then what is there now.
pub fn income_slot(state: &AppState, gl: &Rc<GlState>) -> Slot<IncomeStatement> {
    report_slot(state, gl, &gl.income, load_income_statement)
}

/// Load the balance sheet (`GET /gl/reports/balance-sheet`).
pub fn load_balance_sheet(state: &AppState, gl: &Rc<GlState>) {
    load_report(
        state,
        gl,
        &gl.balance_sheet,
        "/gl/reports/balance-sheet",
        gl::decode_balance_sheet,
    );
}

/// The balance sheet when it has not been asked for yet, then what is there now.
pub fn balance_sheet_slot(state: &AppState, gl: &Rc<GlState>) -> Slot<BalanceSheet> {
    report_slot(state, gl, &gl.balance_sheet, load_balance_sheet)
}

/// Load the periods and their close status (`GET /gl/periods`).
pub fn load_periods(state: &AppState, gl: &Rc<GlState>) {
    load_report(state, gl, &gl.periods, "/gl/periods", gl::decode_periods);
}

/// The periods when they have not been asked for yet, then what is there now.
pub fn periods_slot(state: &AppState, gl: &Rc<GlState>) -> Slot<Vec<Period>> {
    report_slot(state, gl, &gl.periods, load_periods)
}

/// Move a period to `to` (`POST /gl/periods/{name}/transition`). On success the list is loaded again;
/// a refused move is kept for the screen to show.
pub fn move_period(state: &AppState, gl: &Rc<GlState>, name: &str, to: &str) {
    gl.period_error.set(None);
    let app = state.clone();
    let gl_done = gl.clone();
    send(
        state,
        Method::Post,
        format!("/gl/periods/{name}/transition"),
        Some(gl::period_move_body(to)),
        gl::decode_period,
        move |result| match result {
            Ok(_) => load_periods(&app, &gl_done),
            Err(error) => gl_done.period_error.set(Some(error)),
        },
    );
}

/// Load one account's balance.
pub fn load_balance(state: &AppState, gl: &Rc<GlState>, account_id: &str) {
    let generation = gl.next_generation();
    set_balance_slot(gl, account_id, Slot::Loading(generation));
    let gl_done = gl.clone();
    let key = account_id.to_string();
    send(
        state,
        Method::Get,
        format!("/gl/accounts/{account_id}/balance"),
        None,
        gl::decode_balance,
        move |result| {
            let waiting = matches!(
                balance_slot(&gl_done, &key),
                Slot::Loading(g) if g == generation
            );
            if waiting {
                let slot = match result {
                    Ok(value) => Slot::Ready(value),
                    Err(error) => Slot::Failed(error),
                };
                set_balance_slot(&gl_done, &key, slot);
            }
        },
    );
}

/// The loaded balance for an account, or `Idle` if none was asked for.
pub fn balance_slot(gl: &GlState, account_id: &str) -> Slot<Balance> {
    gl.balances
        .get()
        .get(account_id)
        .cloned()
        .unwrap_or(Slot::Idle)
}

fn set_balance_slot(gl: &GlState, account_id: &str, slot: Slot<Balance>) {
    let mut map = gl.balances.get();
    map.insert(account_id.to_string(), slot);
    gl.balances.set(map);
}

/// The sentence explaining why the draft cannot be posted yet, or `None` if it can.
pub fn blocking_reason(draft: &Draft) -> Option<String> {
    if draft.period.trim().is_empty() {
        return Some("Enter a period.".into());
    }
    for (index, row) in draft.legs.rows().iter().enumerate() {
        if row.kind.account.trim().is_empty() {
            return Some(format!("Choose an account for leg {}.", index + 1));
        }
    }
    draft
        .legs
        .check(is_debit)
        .map(|block| describe_block(&block))
}

/// Whether a leg is on the debit side. Used by the lines model.
pub fn is_debit(kind: &LegKind) -> bool {
    kind.side == Side::Debit
}

/// The text for a submit block. `Unbalanced` is described by the live balance line instead, so it
/// is written differently there.
fn describe_block(block: &SubmitBlock) -> String {
    match block {
        SubmitBlock::TooFewLines => "An entry needs at least two legs.".into(),
        SubmitBlock::InvalidLine { index, error } => format!("Leg {}: {error}.", index + 1),
        SubmitBlock::Unbalanced { difference } => {
            format!(
                "Debits and credits differ by {}.",
                format_amount(*difference)
            )
        }
        _ => "This entry cannot be posted yet.".into(),
    }
}

/// Build the request for the draft, or the first problem as a sentence.
pub fn build_request(draft: &Draft) -> Result<PostRequest, String> {
    if let Some(reason) = blocking_reason(draft) {
        return Err(reason);
    }
    let entries = draft
        .legs
        .rows()
        .iter()
        .map(|row| {
            Leg::new(
                row.kind.account.clone(),
                row.kind.side,
                row.amount_text.trim(),
            )
        })
        .collect();
    let request = PostRequest::new(draft.period.trim(), draft.memo.trim(), entries);
    // The same checks the server repeats; they should agree with `blocking_reason` above.
    gl::check_draft(&request).map_err(|problem| gl::describe(&problem))?;
    Ok(request)
}

/// Post the draft. A second submit while one is in flight is ignored (spec 7).
pub fn submit(state: &AppState, gl: &Rc<GlState>) {
    if matches!(gl.post.get(), PostState::InFlight) {
        return;
    }
    let request = match build_request(&gl.draft.get()) {
        Ok(request) => request,
        Err(message) => {
            gl.post.set(PostState::Failed(ApiError::Invalid(message)));
            return;
        }
    };
    let body = match gl::encode_post(&request) {
        Ok(body) => body,
        Err(error) => {
            gl.post.set(PostState::Failed(error));
            return;
        }
    };
    gl.post.set(PostState::InFlight);
    let gl_done = gl.clone();
    let state_done = state.clone();
    send(
        state,
        Method::Post,
        "/gl/journal".into(),
        Some(body),
        gl::decode_posted,
        move |result| match result {
            Ok(posted) => {
                gl_done.post.set(PostState::Posted(posted.transaction_id));
                gl_done.draft.set(Draft::blank());
                // Refresh from the server, never from the draft (spec 5.4).
                load_accounts(&state_done, &gl_done);
                let loaded: Vec<String> = gl_done.balances.get().keys().cloned().collect();
                for id in loaded {
                    load_balance(&state_done, &gl_done, &id);
                }
            }
            Err(error) => gl_done.post.set(PostState::Failed(error)),
        },
    );
}

/// Load the accounts when they have not been asked for yet, then return what is there now.
pub fn accounts_slot(state: &AppState, gl: &Rc<GlState>) -> Slot<Vec<Account>> {
    if matches!(gl.accounts.get(), Slot::Idle) {
        load_accounts(state, gl);
    }
    gl.accounts.get()
}

/// Load one balance when it has not been asked for yet, then return what is there now.
pub fn balance_slot_loaded(state: &AppState, gl: &Rc<GlState>, account_id: &str) -> Slot<Balance> {
    if matches!(balance_slot(gl, account_id), Slot::Idle) {
        load_balance(state, gl, account_id);
    }
    balance_slot(gl, account_id)
}
