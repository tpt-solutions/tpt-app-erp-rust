//! The warehouse module (wms, wave 3): stock at a bin, and receiving a lot.
//!
//! The screens read the loaded state in [`state`] and send their changes as [`WmsMsg`] values,
//! which [`Module::update`] applies. The data comes from the server's `/wms` routes through the
//! core's session-aware client. The pick list in route order reads the route a wave was planned with
//! (docs/domains/wms.md, section 5).

use std::any::Any;
use std::rc::Rc;

use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_appfront::prelude::UITree;

pub mod state;
mod views;

use state::{CountReason, PickField, ReceiptField, WmsState};

/// Who may see stock. The server decides the rest (wms.md section 2).
pub const VIEW_ROLES: &[&str] = &["viewer", "receiver", "picker", "supervisor", "admin"];
/// Who may receive a lot (`POST /wms/receipts`).
pub const RECEIVE_ROLES: &[&str] = &["receiver", "supervisor", "admin"];
/// Who may pick stock against orders (`POST /wms/picks`).
pub const PICK_ROLES: &[&str] = &["picker", "supervisor", "admin"];
/// Who may start and reconcile a cycle count (`POST /wms/counts`, `.../reconcile`).
pub const COUNT_ROLES: &[&str] = &["supervisor", "admin"];
/// Who may plan a pick wave (`POST /wms/waves`).
pub const PLAN_ROLES: &[&str] = &["supervisor", "admin"];

/// The warehouse module. Its id is `wms`.
pub struct WmsModule;

/// Which stock lookup field a change is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookupField {
    Bin,
    Item,
}

/// A change the warehouse screens ask for. Sent as [`Msg::Module`] and applied in [`Module::update`].
#[derive(Debug, Clone)]
pub enum WmsMsg {
    Lookup(LookupField, String),
    ShowStock,
    Receipt(ReceiptField, String),
    PostReceipt,
    Pick(PickField, String),
    PickStock,
    MoveBin(String),
    MovePallet(String),
    CountBin(String),
    StartCount,
    CountEntry(String, String),
    CountReason(CountReason),
    PostCount,
    WaveBins(String),
    PlanWave,
    PickListWave(String),
    LoadPickList,
}

/// Wrap a warehouse message for the shell.
pub(crate) fn msg(message: WmsMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// The warehouse state for this session. Drops old tenant data first if the tenant has changed.
fn wms_state(state: &AppState) -> Rc<WmsState> {
    let wms = state.module_state::<WmsState>();
    if let Some(session) = state.session.current() {
        wms.scope_to(session.tenant());
    }
    wms
}

impl Module for WmsModule {
    fn id(&self) -> &'static str {
        "wms"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![
            NavLink::new("Stock at a bin", "/wms/stock", Access::Roles(VIEW_ROLES)),
            NavLink::new(
                "Receive a lot",
                "/wms/receive",
                Access::Roles(RECEIVE_ROLES),
            ),
            NavLink::new("Pick from a bin", "/wms/pick", Access::Roles(PICK_ROLES)),
            NavLink::new("Cycle counts", "/wms/counts", Access::Roles(COUNT_ROLES)),
            NavLink::new("Plan a wave", "/wms/waves", Access::Roles(PLAN_ROLES)),
            NavLink::new("Pick list", "/wms/pick-list", Access::Roles(PICK_ROLES)),
        ]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let stock_state = state.clone();
        let receive_state = state.clone();
        let pick_state = state.clone();
        let pallet_state = state.clone();
        let count_state = state.clone();
        let wave_state = state.clone();
        let pick_list_state = state.clone();
        vec![
            Screen::new(
                "/wms/stock",
                Access::Roles(VIEW_ROLES),
                move |_: &Params| views::stock(&wms_state(&stock_state)),
            ),
            Screen::new(
                "/wms/receive",
                Access::Roles(RECEIVE_ROLES),
                move |_: &Params| views::receive(&wms_state(&receive_state)),
            ),
            Screen::new(
                "/wms/pallets/:lpn",
                Access::SignedIn,
                move |params: &Params| {
                    let lpn = params.get("lpn").cloned().unwrap_or_default();
                    let wms = wms_state(&pallet_state);
                    let slot = state::pallet_slot_loaded(&pallet_state, &wms, &lpn);
                    let can_move = pallet_state
                        .session
                        .current()
                        .is_some_and(|session| session.has_any_role(RECEIVE_ROLES));
                    views::pallet(&wms, &lpn, slot, can_move)
                },
            ),
            Screen::new("/wms/pick", Access::Roles(PICK_ROLES), move |_: &Params| {
                views::pick(&wms_state(&pick_state))
            }),
            Screen::new(
                "/wms/counts",
                Access::Roles(COUNT_ROLES),
                move |_: &Params| views::counts(&wms_state(&count_state)),
            ),
            Screen::new(
                "/wms/waves",
                Access::Roles(PLAN_ROLES),
                move |_: &Params| views::wave(&wms_state(&wave_state)),
            ),
            Screen::new(
                "/wms/pick-list",
                Access::Roles(PICK_ROLES),
                move |_: &Params| views::pick_list(&wms_state(&pick_list_state)),
            ),
        ]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<WmsMsg>() else {
            return Update::Ignored;
        };
        let wms = wms_state(state);
        match message.clone() {
            WmsMsg::Lookup(field, value) => {
                let mut lookup = wms.lookup.get();
                match field {
                    LookupField::Bin => lookup.bin = value,
                    LookupField::Item => lookup.item = value,
                }
                wms.lookup.set(lookup);
            }
            WmsMsg::ShowStock => state::load_stock(state, &wms),
            WmsMsg::Receipt(field, value) => {
                let mut receipt = wms.receipt.get();
                match field {
                    ReceiptField::Bin => receipt.bin = value,
                    ReceiptField::Item => receipt.item = value,
                    ReceiptField::Lot => receipt.lot = value,
                    ReceiptField::Qty => receipt.qty = value,
                    ReceiptField::Expiry => receipt.expiry = value,
                    ReceiptField::Version => receipt.version = value,
                }
                wms.receipt.set(receipt);
            }
            WmsMsg::PostReceipt => state::post_receipt(state, &wms),
            WmsMsg::Pick(field, value) => {
                let mut pick = wms.pick.get();
                match field {
                    PickField::Item => pick.item = value,
                    PickField::Bin => pick.bin = value,
                    PickField::Qty => pick.qty = value,
                    PickField::Lot => pick.lot = value,
                    PickField::Version => pick.version = value,
                }
                wms.pick.set(pick);
            }
            WmsMsg::PickStock => state::post_pick(state, &wms),
            WmsMsg::MoveBin(value) => wms.move_bin.set(value),
            WmsMsg::MovePallet(lpn) => state::post_move(state, &wms, &lpn),
            WmsMsg::CountBin(value) => wms.count_bin.set(value),
            WmsMsg::StartCount => state::start_count(state, &wms),
            WmsMsg::CountEntry(item, value) => {
                let mut entries = wms.count_entries.get();
                entries.insert(item, value);
                wms.count_entries.set(entries);
            }
            WmsMsg::CountReason(reason) => wms.count_reason.set(Some(reason)),
            WmsMsg::PostCount => state::post_count(state, &wms),
            WmsMsg::WaveBins(value) => wms.wave_bins.set(value),
            WmsMsg::PlanWave => state::post_wave(state, &wms),
            WmsMsg::PickListWave(value) => wms.pick_list_wave.set(value),
            WmsMsg::LoadPickList => state::load_pick_list(state, &wms),
        }
        Update::Stay
    }
}

/// The stock screen body, for callers that build a view without the route table.
pub fn stock_screen(state: &AppState) -> UITree<Msg> {
    views::stock(&wms_state(state))
}

/// The receipt screen body, for callers that build a view without the route table.
pub fn receive_screen(state: &AppState) -> UITree<Msg> {
    views::receive(&wms_state(state))
}

/// The pick screen body, for callers that build a view without the route table.
pub fn pick_screen(state: &AppState) -> UITree<Msg> {
    views::pick(&wms_state(state))
}

/// The wave planner body, for callers that build a view without the route table.
pub fn wave_screen(state: &AppState) -> UITree<Msg> {
    views::wave(&wms_state(state))
}

/// The pick list screen body, for callers that build a view without the route table.
pub fn pick_list_screen(state: &AppState) -> UITree<Msg> {
    views::pick_list(&wms_state(state))
}

/// The cycle count screen body, for callers that build a view without the route table.
pub fn counts_screen(state: &AppState) -> UITree<Msg> {
    views::counts(&wms_state(state))
}
