//! The general-ledger module: chart of accounts, account balance, and journal posting (M1).
//!
//! Screens read the loaded state in [`state`], start loads on first view, and send their changes as
//! [`GlMsg`] values, which [`Module::update`] applies. The data comes from erp-server through the
//! core's session-aware client; this module never computes a balance.

use std::any::Any;
use std::rc::Rc;

use tpt_app_erp_core::api::gl::Side;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::POSTING_ROLES;
use tpt_appfront::prelude::UITree;

pub mod state;
mod views;

/// Who may read the trial balance. Mirrors the server's `READ_ROLES` for `gl`.
pub const REPORT_ROLES: &[&str] = &["accountant", "viewer", "admin"];

use state::{GlState, SortKey};

/// The general-ledger module. Add it to a build's module list to show its screens.
pub struct GlModule;

/// A change the GL screens ask for. Sent as [`Msg::Module`] and applied in [`Module::update`].
#[derive(Debug, Clone)]
pub enum GlMsg {
    Sort(SortKey),
    RefreshBalance(String),
    Period(String),
    Memo(String),
    AddLeg,
    RemoveLeg(usize),
    LegAccount(usize, String),
    LegSide(usize, Side),
    LegAmount(usize, String),
    Submit,
    LoadTrialBalance,
    LoadIncomeStatement,
    LoadBalanceSheet,
    LoadPeriods,
    MovePeriod { name: String, to: String },
}

/// Wrap a GL message for the shell.
pub(crate) fn msg(message: GlMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// The GL state for this session. Drops old tenant data first if the tenant has changed.
fn gl_state(state: &AppState) -> Rc<GlState> {
    let gl = state.module_state::<GlState>();
    if let Some(session) = state.session.current() {
        gl.scope_to(session.tenant());
    }
    gl
}

impl Module for GlModule {
    fn id(&self) -> &'static str {
        "gl"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![
            NavLink::new("Chart of accounts", "/gl", Access::SignedIn),
            NavLink::new(
                "Post journal entry",
                "/gl/journal/new",
                Access::Roles(POSTING_ROLES),
            ),
            NavLink::new(
                "Trial balance",
                "/gl/reports/trial-balance",
                Access::Roles(REPORT_ROLES),
            ),
            NavLink::new(
                "Income statement",
                "/gl/reports/income-statement",
                Access::Roles(REPORT_ROLES),
            ),
            NavLink::new(
                "Balance sheet",
                "/gl/reports/balance-sheet",
                Access::Roles(REPORT_ROLES),
            ),
            NavLink::new("Periods", "/gl/periods", Access::Roles(REPORT_ROLES)),
        ]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let accounts_state = state.clone();
        let balance_state = state.clone();
        let journal_state = state.clone();
        let trial_state = state.clone();
        let income_state = state.clone();
        let sheet_state = state.clone();
        let periods_state = state.clone();
        vec![
            Screen::new("/gl", Access::SignedIn, move |_: &Params| {
                views::accounts(&accounts_state, &gl_state(&accounts_state))
            }),
            Screen::new(
                "/gl/accounts/:id",
                Access::SignedIn,
                move |params: &Params| {
                    let id = params.get("id").map(String::as_str).unwrap_or("");
                    views::balance(&balance_state, &gl_state(&balance_state), id)
                },
            ),
            Screen::new(
                "/gl/journal/new",
                Access::Roles(POSTING_ROLES),
                move |_: &Params| views::journal(&journal_state, &gl_state(&journal_state)),
            ),
            Screen::new(
                "/gl/reports/trial-balance",
                Access::Roles(REPORT_ROLES),
                move |_: &Params| views::trial_balance(&trial_state, &gl_state(&trial_state)),
            ),
            Screen::new(
                "/gl/reports/income-statement",
                Access::Roles(REPORT_ROLES),
                move |_: &Params| views::income_statement(&income_state, &gl_state(&income_state)),
            ),
            Screen::new(
                "/gl/reports/balance-sheet",
                Access::Roles(REPORT_ROLES),
                move |_: &Params| views::balance_sheet(&sheet_state, &gl_state(&sheet_state)),
            ),
            Screen::new(
                "/gl/periods",
                Access::Roles(REPORT_ROLES),
                move |_: &Params| views::periods(&periods_state, &gl_state(&periods_state)),
            ),
        ]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<GlMsg>() else {
            return Update::Ignored;
        };
        let gl = gl_state(state);
        match message.clone() {
            GlMsg::Sort(key) => gl.sort.set(key),
            GlMsg::RefreshBalance(id) => state::load_balance(state, &gl, &id),
            GlMsg::Period(value) => edit_draft(&gl, |d| d.period = value),
            GlMsg::Memo(value) => edit_draft(&gl, |d| d.memo = value),
            GlMsg::AddLeg => edit_draft(&gl, |d| {
                d.legs.add(
                    state::LegKind {
                        account: String::new(),
                        side: Side::Debit,
                    },
                    "",
                );
            }),
            GlMsg::RemoveLeg(index) => edit_draft(&gl, |d| {
                d.legs.remove(index);
            }),
            GlMsg::LegAccount(index, account) => edit_draft(&gl, |d| {
                if let Some(side) = d.legs.rows().get(index).map(|r| r.kind.side) {
                    d.legs.set_kind(index, state::LegKind { account, side });
                }
            }),
            GlMsg::LegSide(index, side) => edit_draft(&gl, |d| {
                if let Some(account) = d.legs.rows().get(index).map(|r| r.kind.account.clone()) {
                    d.legs.set_kind(index, state::LegKind { account, side });
                }
            }),
            GlMsg::LegAmount(index, text) => edit_draft(&gl, |d| {
                d.legs.set_amount(index, text);
            }),
            GlMsg::Submit => state::submit(state, &gl),
            GlMsg::LoadTrialBalance => state::load_trial_balance(state, &gl),
            GlMsg::LoadIncomeStatement => state::load_income_statement(state, &gl),
            GlMsg::LoadBalanceSheet => state::load_balance_sheet(state, &gl),
            GlMsg::LoadPeriods => state::load_periods(state, &gl),
            GlMsg::MovePeriod { name, to } => state::move_period(state, &gl, &name, &to),
        }
        Update::Stay
    }
}

/// Change the draft and store it, so every screen that reads it re-renders.
fn edit_draft(gl: &GlState, change: impl FnOnce(&mut state::Draft)) {
    let mut draft = gl.draft.get();
    change(&mut draft);
    gl.draft.set(draft);
}

/// Re-exported so the composition root and tests can name the screen-facing types.
pub use state::{Draft, PostState, Slot};

/// The screen functions, for callers that build a view without the route table.
pub fn accounts(state: &AppState) -> UITree<Msg> {
    views::accounts(state, &gl_state(state))
}

/// One account's balance screen body for `account_id`.
pub fn balance(state: &AppState, account_id: &str) -> UITree<Msg> {
    views::balance(state, &gl_state(state), account_id)
}

/// The journal entry form body.
pub fn journal(state: &AppState) -> UITree<Msg> {
    views::journal(state, &gl_state(state))
}
