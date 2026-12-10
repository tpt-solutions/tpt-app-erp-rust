//! The application: the core shell with the modules this build ships.
//!
//! What this build ships is set in `tpt-app-erp.toml` (see [`crate::config`]). A different domain
//! build changes that file, or adds a constructor to [`module_for`] for a new module.

use std::any::Any;

use tpt_app_erp_core::app::{self as core_app, Module, NavLink, Screen, Update};
use tpt_app_erp_gl::GlModule;
#[cfg(feature = "inv")]
use tpt_app_erp_inv::InvModule;
#[cfg(feature = "rates")]
use tpt_app_erp_widgets::rates_module::RatesModule;
#[cfg(feature = "wms")]
use tpt_app_erp_wms::WmsModule;
use tpt_appfront::core::RouteTable;

pub use tpt_app_erp_core::app::{AppState, Msg};

use crate::config;

/// The constructor for each module id that `enabled_modules` may name. `build.rs` checks the
/// list against the same ids, so an unknown id never reaches here.
fn module_for(id: &str) -> Box<dyn Module> {
    let module: Box<dyn Module> = match id {
        "gl" => Box::new(GlModule),
        #[cfg(feature = "rates")]
        "rates" => Box::new(RatesModule),
        #[cfg(feature = "inv")]
        "inv" => Box::new(InvModule),
        #[cfg(feature = "wms")]
        "wms" => Box::new(WmsModule),
        #[cfg(feature = "oms")]
        "oms" => Box::new(tpt_app_erp_oms::module()),
        #[cfg(feature = "pos")]
        "pos" => Box::new(tpt_app_erp_pos::module()),
        #[cfg(feature = "tms")]
        "tms" => Box::new(tpt_app_erp_tms::module()),
        #[cfg(feature = "ar")]
        "ar" => Box::new(tpt_app_erp_ar::module()),
        #[cfg(feature = "ap")]
        "ap" => Box::new(tpt_app_erp_ap::module()),
        #[cfg(feature = "proc")]
        "proc" => Box::new(tpt_app_erp_proc::module()),
        #[cfg(feature = "mes")]
        "mes" => Box::new(tpt_app_erp_mes::module()),
        #[cfg(feature = "qms")]
        "qms" => Box::new(tpt_app_erp_qms::module()),
        #[cfg(feature = "cmms")]
        "cmms" => Box::new(tpt_app_erp_cmms::module()),
        #[cfg(feature = "crm")]
        "crm" => Box::new(tpt_app_erp_crm::module()),
        #[cfg(feature = "subs")]
        "subs" => Box::new(tpt_app_erp_subs::module()),
        #[cfg(feature = "fa")]
        "fa" => Box::new(tpt_app_erp_fa::module()),
        #[cfg(feature = "psa")]
        "psa" => Box::new(tpt_app_erp_psa::module()),
        #[cfg(feature = "fsm")]
        "fsm" => Box::new(tpt_app_erp_fsm::module()),
        #[cfg(feature = "con")]
        "con" => Box::new(tpt_app_erp_con::module()),
        #[cfg(feature = "re")]
        "re" => Box::new(tpt_app_erp_re::module()),
        #[cfg(feature = "rent")]
        "rent" => Box::new(tpt_app_erp_rent::module()),
        #[cfg(feature = "brew")]
        "brew" => Box::new(tpt_app_erp_brew::module()),
        #[cfg(feature = "scrap")]
        "scrap" => Box::new(tpt_app_erp_scrap::module()),
        #[cfg(feature = "aqua")]
        "aqua" => Box::new(tpt_app_erp_aqua::module()),
        #[cfg(feature = "marina")]
        "marina" => Box::new(tpt_app_erp_marina::module()),
        #[cfg(feature = "nurs")]
        "nurs" => Box::new(tpt_app_erp_nurs::module()),
        other => panic!(
            "module `{other}` has no constructor in this build; build with --features {other}"
        ),
    };
    Box::new(Relabelled(module))
}

/// The modules this build ships, in nav order, with the configured nav labels.
pub fn modules() -> Vec<Box<dyn Module>> {
    config::ENABLED_MODULES
        .iter()
        .map(|id| module_for(id))
        .collect()
}

/// The state this build starts with: its names from the config.
pub fn initial_state() -> AppState {
    AppState::new()
        .with_branding(config::APP_NAME, config::HEADER_TEXT)
        .with_oidc_client_id(config::OIDC_CLIENT_ID)
}

/// The route table for this build.
pub fn route_table(state: AppState) -> Result<RouteTable<Msg>, String> {
    core_app::route_table(state, &modules())
}

/// Handle one message for this build. Returns the path to move to, if any.
pub fn apply(state: &AppState, msg: Msg) -> Option<String> {
    core_app::apply(state, &modules(), msg)
}

/// Build and mount this build into the page.
#[cfg(target_arch = "wasm32")]
pub fn mount() -> Result<(), wasm_bindgen::JsValue> {
    core_app::mount(modules(), initial_state())
}

/// Wraps a module so its nav links take the labels from `nav_labels` in the config. Screens,
/// updates and access rules pass through unchanged.
struct Relabelled(Box<dyn Module>);

impl Module for Relabelled {
    fn id(&self) -> &'static str {
        self.0.id()
    }

    fn nav(&self) -> Vec<NavLink> {
        self.0
            .nav()
            .into_iter()
            .map(|mut link| {
                if let Some((_, label)) = config::NAV_LABELS.iter().find(|(p, _)| *p == link.path) {
                    link.label = label;
                }
                link
            })
            .collect()
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        self.0.screens(state)
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        self.0.update(state, payload)
    }
}
