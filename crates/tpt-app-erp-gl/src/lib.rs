//! The general-ledger module: chart of accounts, account balance, and journal posting.
//!
//! Scaffold only: each screen returns its frame and states that no data is loaded. Milestone M1
//! replaces these with screens fed by `api::gl` in the core.

use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen};
use tpt_app_erp_core::auth::POSTING_ROLES;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// The general-ledger module. Add it to a build's module list to show its screens.
pub struct GlModule;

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
        ]
    }

    fn screens(&self, _state: &AppState) -> Vec<Screen> {
        vec![
            Screen::new("/gl", Access::SignedIn, |_: &Params| accounts()),
            Screen::new("/gl/accounts/:id", Access::SignedIn, |params: &Params| {
                balance(params.get("id").map(String::as_str).unwrap_or(""))
            }),
            Screen::new(
                "/gl/journal/new",
                Access::Roles(POSTING_ROLES),
                |_: &Params| journal(),
            ),
        ]
    }
}

/// Chart of accounts (spec UC2).
pub fn accounts() -> UITree<Msg> {
    ui::not_connected("Chart of accounts")
}

/// One account's balance (spec UC3).
pub fn balance(account_id: &str) -> UITree<Msg> {
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Account balance".to_string());
        c.text(format!("Account {account_id}"));
        c.text("No balance is loaded in this build.");
    })
}

/// Journal entry form (spec UC4). Only shown to roles that may post.
pub fn journal() -> UITree<Msg> {
    ui::not_connected("Post journal entry")
}
