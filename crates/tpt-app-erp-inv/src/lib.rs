//! The inventory module (inv, wave 2): items, stock by location, stock moves, count sheets and
//! valuation.
//!
//! The screens read the loaded state in [`state`] and send their changes as [`InvMsg`] values,
//! which [`Module::update`] applies. The data comes from the server's `/inv` routes through the
//! core's session-aware client. The server owns every quantity and value (docs/domains/inv.md).

use std::any::Any;
use std::rc::Rc;

use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_appfront::prelude::UITree;

pub mod state;
mod views;

use state::inv_state;

/// Who may read items, stock, moves and valuation. Mirrors `READ_ROLES` on the server.
pub const READ_ROLES: &[&str] = &["viewer", "storekeeper", "buyer", "admin"];
/// Who may record moves and run count sheets. Mirrors `STOREKEEPER_ROLES` on the server.
pub const STOREKEEPER_ROLES: &[&str] = &["storekeeper", "admin"];

/// The inventory module. Its id is `inv`.
pub struct InvModule;

/// Which stock filter a change is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterField {
    Item,
    Location,
}

/// Which move form field a change is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFormField {
    Item,
    From,
    To,
    Qty,
    Reason,
    Lot,
}

/// A change the inventory screens ask for. Sent as [`Msg::Module`] and applied in [`Module::update`].
#[derive(Debug, Clone)]
pub enum InvMsg {
    LoadItems,
    ItemPage(u32),
    LoadStock,
    StockFilter(FilterField, String),
    LoadMoves,
    MoveFilter(String),
    /// Show one item: set the stock and move filters to it, and load both.
    ShowItem(String),
    LoadValuation,
    MoveField(MoveFormField, String),
    PostMove,
    CountLocation(String),
    OpenCount,
    LoadCount(String),
    CountEntry(String, String),
    EnterCounts,
    /// A transition on the loaded sheet: `submit`, `approve` or `cancel`.
    CountAction(String),
}

/// Wrap an inventory message for the shell.
pub(crate) fn msg(message: InvMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

impl Module for InvModule {
    fn id(&self) -> &'static str {
        "inv"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![
            NavLink::new("Items", "/inv/items", Access::Roles(READ_ROLES)),
            NavLink::new("Stock", "/inv/stock", Access::Roles(READ_ROLES)),
            NavLink::new("Stock moves", "/inv/moves", Access::Roles(READ_ROLES)),
            NavLink::new(
                "Record a move",
                "/inv/moves/new",
                Access::Roles(STOREKEEPER_ROLES),
            ),
            NavLink::new(
                "Count sheets",
                "/inv/counts",
                Access::Roles(STOREKEEPER_ROLES),
            ),
            NavLink::new("Valuation", "/inv/valuation", Access::Roles(READ_ROLES)),
        ]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let items_state = state.clone();
        let item_state = state.clone();
        let stock_state = state.clone();
        let moves_state = state.clone();
        let move_new_state = state.clone();
        let valuation_state = state.clone();
        let counts_state = state.clone();
        let sheet_state = state.clone();
        vec![
            Screen::new(
                "/inv/items",
                Access::Roles(READ_ROLES),
                move |_: &Params| views::items(&inv_state(&items_state)),
            ),
            Screen::new(
                "/inv/items/:id",
                Access::Roles(READ_ROLES),
                move |params: &Params| {
                    let id = params.get("id").cloned().unwrap_or_default();
                    views::item_detail(&inv_state(&item_state), &id)
                },
            ),
            Screen::new(
                "/inv/stock",
                Access::Roles(READ_ROLES),
                move |_: &Params| views::stock(&inv_state(&stock_state)),
            ),
            Screen::new(
                "/inv/moves",
                Access::Roles(READ_ROLES),
                move |_: &Params| views::moves(&inv_state(&moves_state)),
            ),
            Screen::new(
                "/inv/moves/new",
                Access::Roles(STOREKEEPER_ROLES),
                move |_: &Params| views::record_move(&inv_state(&move_new_state)),
            ),
            Screen::new(
                "/inv/valuation",
                Access::Roles(READ_ROLES),
                move |_: &Params| views::valuation(&inv_state(&valuation_state)),
            ),
            Screen::new(
                "/inv/counts",
                Access::Roles(STOREKEEPER_ROLES),
                move |_: &Params| views::counts(&inv_state(&counts_state)),
            ),
            Screen::new(
                "/inv/counts/:id",
                Access::Roles(STOREKEEPER_ROLES),
                move |params: &Params| {
                    let id = params.get("id").cloned().unwrap_or_default();
                    views::sheet(&inv_state(&sheet_state), &id)
                },
            ),
        ]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<InvMsg>() else {
            return Update::Ignored;
        };
        let inv = inv_state(state);
        match message.clone() {
            InvMsg::LoadItems => state::load_items(state, &inv),
            InvMsg::ItemPage(page) => {
                inv.item_page.set(page.max(1));
                state::load_items(state, &inv);
            }
            InvMsg::LoadStock => state::load_stock(state, &inv),
            InvMsg::StockFilter(field, value) => {
                let mut filter = inv.stock_filter.get();
                match field {
                    FilterField::Item => filter.item = value,
                    FilterField::Location => filter.location = value,
                }
                inv.stock_filter.set(filter);
            }
            InvMsg::LoadMoves => state::load_moves(state, &inv),
            InvMsg::MoveFilter(value) => inv.move_filter.set(value),
            InvMsg::ShowItem(id) => {
                let mut filter = inv.stock_filter.get();
                filter.item = id.clone();
                inv.stock_filter.set(filter);
                inv.move_filter.set(id);
                state::load_stock(state, &inv);
                state::load_moves(state, &inv);
            }
            InvMsg::LoadValuation => state::load_valuation(state, &inv),
            InvMsg::MoveField(field, value) => {
                let mut form = inv.move_form.get();
                match field {
                    MoveFormField::Item => form.item = value,
                    MoveFormField::From => form.from = value,
                    MoveFormField::To => form.to = value,
                    MoveFormField::Qty => form.qty = value,
                    MoveFormField::Reason => form.reason = value,
                    MoveFormField::Lot => form.lot = value,
                }
                inv.move_form.set(form);
            }
            InvMsg::PostMove => state::post_move(state, &inv),
            InvMsg::CountLocation(value) => inv.count_location.set(value),
            InvMsg::OpenCount => state::open_count(state, &inv),
            InvMsg::LoadCount(id) => state::load_count(state, &inv, &id),
            InvMsg::CountEntry(item, value) => {
                let mut entries = inv.count_entries.get();
                entries.insert(item, value);
                inv.count_entries.set(entries);
            }
            InvMsg::EnterCounts => state::enter_counts(state, &inv),
            InvMsg::CountAction(action) => {
                if let state::Slot::Ready(sheet) = inv.count.get() {
                    state::count_action(state, &inv, &sheet.id, &action);
                }
            }
        }
        Update::Stay
    }
}

/// The record-move screen body, for callers that build a view without the route table.
pub fn record_move_screen(state: &AppState) -> UITree<Msg> {
    views::record_move(&inv_state(state))
}

/// The item list screen body, for callers that build a view without the route table.
pub fn items_screen(state: &AppState) -> UITree<Msg> {
    views::items(&inv_state(state))
}

/// The valuation screen body, for callers that build a view without the route table.
pub fn valuation_screen(state: &AppState) -> UITree<Msg> {
    views::valuation(&inv_state(state))
}
