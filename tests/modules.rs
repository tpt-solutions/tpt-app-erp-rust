//! Proves the extension model: a domain module written outside the core, with no core edits, adds
//! its own nav link and screen, is guarded by role, and handles its own messages.

use std::any::Any;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_core::app::{
    apply, route_table, Access, AppState, Module, Msg, NavLink, Screen, Update,
};
use tpt_app_erp_gl::GlModule;
use tpt_appfront::core::UITree;
use tpt_appfront::prelude::ContainerBuilder;
use tpt_appfront::test::{assert_accessible, text_of, walk};

/// A stand-in for a domain module, as a customer would write it in their own repo.
struct AuditModule;

/// The module's own message type. The shell carries it without knowing what it is.
struct OpenLog;

impl Module for AuditModule {
    fn id(&self) -> &'static str {
        "audit"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Audit log",
            "/audit",
            Access::Roles(&["admin"]),
        )]
    }

    fn screens(&self, _state: &AppState) -> Vec<Screen> {
        vec![Screen::new("/audit", Access::Roles(&["admin"]), |_| {
            UITree::container(|c: &mut ContainerBuilder<Msg>| {
                c.heading(2, "Audit log".to_string());
            })
        })]
    }

    fn update(&self, _state: &AppState, payload: &dyn Any) -> Update {
        match payload.downcast_ref::<OpenLog>() {
            Some(_) => Update::Go("/audit"),
            None => Update::Ignored,
        }
    }
}

fn modules() -> Vec<Box<dyn tpt_app_erp_core::app::Module>> {
    vec![Box::new(GlModule), Box::new(AuditModule)]
}

fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

fn all_text(ui: &UITree<Msg>) -> String {
    walk(ui)
        .into_iter()
        .filter_map(text_of)
        .collect::<Vec<_>>()
        .join(" | ")
}

fn signed_in(state: &AppState, claims: &str) {
    state.token_draft.set(token(claims));
    assert_eq!(
        apply(state, &modules(), Msg::SignIn).as_deref(),
        Some("/gl")
    );
}

#[test]
fn admin_sees_the_module_nav_and_screen() {
    let state = AppState::new();
    signed_in(
        &state,
        r#"{"sub":"root","tenant":"acme","roles":["admin"]}"#,
    );
    let table = route_table(state.clone(), &modules()).unwrap();
    let screen = table.resolve("/audit");
    assert!(all_text(&screen).contains("Audit log"));
    assert_accessible(&screen);
}

#[test]
fn viewer_is_refused_the_module_screen_and_sees_no_link_to_it() {
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    let table = route_table(state.clone(), &modules()).unwrap();
    let screen = table.resolve("/audit");
    let text = all_text(&screen);
    assert!(text.contains("Not allowed"));
    assert!(
        !text.contains("Audit log"),
        "viewer must not see the screen"
    );
    assert!(!text.contains("Post journal entry"));
    assert_accessible(&screen);
}

#[test]
fn module_message_is_routed_to_its_module() {
    let state = AppState::new();
    let moved = apply(&state, &modules(), Msg::Module(std::rc::Rc::new(OpenLog)));
    assert_eq!(moved.as_deref(), Some("/audit"));
}

#[test]
fn unknown_module_message_is_ignored_without_moving() {
    let state = AppState::new();
    let moved = apply(&state, &modules(), Msg::Module(std::rc::Rc::new(42_u32)));
    assert_eq!(moved, None);
}
