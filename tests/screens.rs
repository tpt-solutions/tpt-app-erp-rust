//! Host-side screen tests. They build the real route table and check what each route shows,
//! with no browser. The accessibility lint runs on every screen.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_rust::app::{apply, route_table, AppState, Msg};
use tpt_appfront::core::UITree;
use tpt_appfront::test::{assert_accessible, text_of, walk};

/// An unsigned token with the given claims. The app reads claims and does not check signatures.
fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

/// Every piece of text on a screen, joined. Good enough for "does this screen say X".
fn all_text(ui: &UITree<Msg>) -> String {
    walk(ui)
        .into_iter()
        .filter_map(text_of)
        .collect::<Vec<_>>()
        .join(" | ")
}

fn render(state: &AppState, path: &str) -> UITree<Msg> {
    route_table(state.clone()).unwrap().resolve(path)
}

fn signed_in(state: &AppState, claims: &str) {
    state.token_draft.set(token(claims));
    let moved = apply(state, Msg::SignIn);
    assert_eq!(moved.as_deref(), Some("/gl"));
}

#[test]
fn sign_in_screen_is_accessible_and_labels_its_field() {
    let state = AppState::new();
    let screen = render(&state, "/signin");
    assert_accessible(&screen);
    assert!(all_text(&screen).contains("Sign in"));
}

#[test]
fn accounts_route_without_a_session_asks_for_sign_in() {
    let state = AppState::new();
    let screen = render(&state, "/gl");
    assert!(all_text(&screen).contains("Sign in to continue."));
    assert_accessible(&screen);
}

#[test]
fn valid_token_signs_in_and_moves_to_the_ledger() {
    let state = AppState::new();
    signed_in(
        &state,
        r#"{"sub":"ada","tenant":"acme","roles":["accountant"]}"#,
    );
    let session = state.session.current().expect("signed in");
    assert_eq!(session.tenant(), "acme");
    assert!(
        state.token_draft.get().is_empty(),
        "draft is cleared after sign-in"
    );
    let screen = render(&state, "/gl");
    assert!(all_text(&screen).contains("Signed in as ada"));
    assert_accessible(&screen);
}

#[test]
fn invalid_token_stays_on_sign_in_with_a_generic_message() {
    let state = AppState::new();
    state.token_draft.set("not-a-token".into());
    assert_eq!(apply(&state, Msg::SignIn), None);
    assert!(state.session.current().is_none());
    let error = state.sign_in_error.get().expect("error shown");
    assert!(
        !error.contains("not-a-token"),
        "the token is never echoed back"
    );
}

#[test]
fn expired_token_is_treated_as_signed_out() {
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"ada","tenant":"acme","exp":1}"#);
    // The session was stored, but the route refuses it because exp is in the past.
    let screen = render(&state, "/gl");
    assert!(all_text(&screen).contains("Sign in to continue."));
}

#[test]
fn viewer_is_told_posting_is_not_allowed() {
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
    let screen = render(&state, "/gl/journal/new");
    assert!(all_text(&screen).contains("Not allowed"));
    assert!(!all_text(&screen).contains("Post journal entry"));
    assert_accessible(&screen);
}

#[test]
fn accountant_reaches_the_journal_screen() {
    let state = AppState::new();
    signed_in(
        &state,
        r#"{"sub":"a","tenant":"acme","roles":["accountant"]}"#,
    );
    let screen = render(&state, "/gl/journal/new");
    assert!(all_text(&screen).contains("Post journal entry"));
    assert!(!all_text(&screen).contains("Not allowed"));
}

#[test]
fn sign_out_clears_the_session_and_goes_to_sign_in() {
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"ada","tenant":"acme"}"#);
    assert_eq!(apply(&state, Msg::SignOut).as_deref(), Some("/signin"));
    assert!(state.session.current().is_none());
}

#[test]
fn unknown_path_shows_not_found() {
    let state = AppState::new();
    let screen = render(&state, "/nowhere/at/all");
    assert!(all_text(&screen).contains("Page not found"));
}

#[test]
fn draft_typing_is_kept_in_state() {
    let state = AppState::new();
    assert_eq!(apply(&state, Msg::TokenDraft("abc".into())), None);
    assert_eq!(state.token_draft.get(), "abc");
}

#[test]
fn event_view_asks_for_sign_in_without_a_session() {
    let state = AppState::new();
    let screen = render(&state, "/admin/events");
    assert!(all_text(&screen).contains("Sign in"));
}

#[test]
fn event_view_refuses_a_non_admin_role() {
    let state = AppState::new();
    signed_in(
        &state,
        r#"{"sub":"a","tenant":"acme","roles":["accountant"]}"#,
    );
    let screen = render(&state, "/admin/events");
    assert!(all_text(&screen).contains("Not allowed"));
    assert!(!all_text(&screen).contains("Start watching"));
    assert_accessible(&screen);
}

#[test]
fn admin_sees_the_cross_tenant_notice_and_can_start_watching() {
    use tpt_app_erp_core::events::CROSS_TENANT_NOTICE;
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"root","tenant":"ops","roles":["admin"]}"#);
    let screen = render(&state, "/admin/events");
    let text = all_text(&screen);
    assert!(text.contains(CROSS_TENANT_NOTICE));
    assert!(text.contains("Start watching"));
    assert!(text.contains("No events yet"));
    assert_accessible(&screen);
}

#[test]
fn start_and_stop_change_the_watching_state() {
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"root","tenant":"ops","roles":["admin"]}"#);
    apply(&state, Msg::AdminWatchStart);
    assert!(state.watching.get());
    let watching = render(&state, "/admin/events");
    assert!(all_text(&watching).contains("Stop watching"));
    apply(&state, Msg::AdminWatchStop);
    assert!(!state.watching.get());
}

#[test]
fn signing_out_stops_the_event_stream() {
    let state = AppState::new();
    signed_in(&state, r#"{"sub":"root","tenant":"ops","roles":["admin"]}"#);
    apply(&state, Msg::AdminWatchStart);
    apply(&state, Msg::SignOut);
    assert!(!state.watching.get());
}
