//! GL screens against a fake erp-server. The real route table and the real session guard are used;
//! only the network is replaced. Each test is one acceptance item from TODO.md (M1).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use tpt_app_erp_core::api::{ApiError, Request, Response, Transport};
use tpt_app_erp_gl::state::SortKey;
use tpt_app_erp_gl::GlMsg;
use tpt_app_erp_rust::app::{apply, route_table, AppState, Msg};
use tpt_appfront::core::UITree;
use tpt_appfront::test::{assert_accessible, text_of, walk};

/// A fake erp-server. Answers by "METHOD /path" and records every request it receives.
#[derive(Default)]
struct FakeServer {
    routes: RefCell<HashMap<String, (u16, String)>>,
    seen: RefCell<Vec<Seen>>,
    /// When set, every call fails before a response arrives (offline, DNS, server down).
    down: RefCell<bool>,
}

#[derive(Clone)]
struct Seen {
    line: String,
    bearer: Option<String>,
    body: Option<String>,
}

impl FakeServer {
    fn new() -> Rc<Self> {
        let server = Rc::new(Self::default());
        server.answer("GET /api/gl/accounts", 200, ACCOUNTS);
        server.answer("GET /api/gl/accounts/a1/balance", 200, BALANCE_A1);
        server.answer("POST /api/gl/journal", 201, r#"{"transaction_id":"tx-1"}"#);
        server
    }

    fn answer(&self, key: &str, status: u16, body: &str) {
        self.routes
            .borrow_mut()
            .insert(key.to_string(), (status, body.to_string()));
    }

    fn requests(&self, key: &str) -> Vec<Seen> {
        self.seen
            .borrow()
            .iter()
            .filter(|s| s.line == key)
            .cloned()
            .collect()
    }
}

impl Transport for FakeServer {
    async fn send(&self, request: Request) -> Result<Response, ApiError> {
        if *self.down.borrow() {
            return Err(ApiError::Network);
        }
        let line = format!("{} {}", request.method.as_str(), request.path);
        self.seen.borrow_mut().push(Seen {
            line: line.clone(),
            bearer: request.bearer.clone(),
            body: request.body.clone(),
        });
        let (status, body) = self
            .routes
            .borrow()
            .get(&line)
            .cloned()
            .unwrap_or((404, r#"{"error":"not found"}"#.to_string()));
        Ok(Response::new(status, body))
    }
}

const ACCOUNTS: &str = r#"{"accounts":[
    {"id":"a1","code":"1000","name":"Zeta Bank","type":"asset"},
    {"id":"a2","code":"2000","name":"Alpha Loans","type":"liability"}
]}"#;

const BALANCE_A1: &str =
    r#"{"id":"a1","code":"1000","debits":"100.00","credits":"0","balance":"100.00","version":3}"#;

/// An unsigned token with the given claims. The app reads claims and does not check signatures.
fn token(claims: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
    format!("{header}.{body}.sig")
}

const ACCOUNTANT: &str = r#"{"sub":"ada","tenant":"acme","roles":["accountant"]}"#;
const VIEWER: &str = r#"{"sub":"vic","tenant":"acme","roles":["viewer"]}"#;

fn signed_in(server: &Rc<FakeServer>, claims: &str) -> AppState {
    let state = AppState::new().with_transport(server.clone());
    sign_in(&state, claims);
    state
}

fn sign_in(state: &AppState, claims: &str) {
    state.token_draft.set(token(claims));
    assert_eq!(apply(state, Msg::SignIn).as_deref(), Some("/gl"));
}

fn render(state: &AppState, path: &str) -> UITree<Msg> {
    route_table(state.clone()).unwrap().resolve(path)
}

fn all_text(ui: &UITree<Msg>) -> String {
    let mut parts: Vec<String> = walk(ui)
        .into_iter()
        .filter_map(text_of)
        .map(str::to_string)
        .collect();
    // Data grid cells are not text nodes, so add them explicitly.
    for node in walk(ui) {
        if let tpt_appfront::core::NodeKind::DataGrid { rows, .. } = &node.kind {
            for row in rows {
                parts.push(row.join(" "));
            }
        }
    }
    parts.join(" | ")
}

fn gl(state: &AppState, msg: GlMsg) {
    apply(state, Msg::Module(Rc::new(msg)));
}

/// Fill a balanced two-leg entry for accounts a1 and a2.
fn fill_balanced(state: &AppState, amount_debit: &str, amount_credit: &str) {
    gl(state, GlMsg::Period("2026-12".into()));
    gl(state, GlMsg::LegAccount(0, "a1".into()));
    gl(state, GlMsg::LegAmount(0, amount_debit.into()));
    gl(state, GlMsg::LegAccount(1, "a2".into()));
    gl(
        state,
        GlMsg::LegSide(1, tpt_app_erp_core::api::gl::Side::Credit),
    );
    gl(state, GlMsg::LegAmount(1, amount_credit.into()));
}

const GET_ACCOUNTS: &str = "GET /api/gl/accounts";
const POST_JOURNAL: &str = "POST /api/gl/journal";

#[test]
fn accountant_lists_accounts_and_each_row_links_to_its_balance() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, "/gl");
    let text = all_text(&screen);
    assert!(text.contains("Balance for 1000 Zeta Bank"), "{text}");
    assert!(text.contains("Balance for 2000 Alpha Loans"), "{text}");
    assert_accessible(&screen);
    let bearer = server.requests(GET_ACCOUNTS)[0].bearer.clone();
    assert_eq!(
        bearer,
        Some(state.session.current().unwrap().token().to_string())
    );
}

#[test]
fn every_gl_report_and_period_screen_passes_the_accessibility_check() {
    const TRIAL: &str = r#"{"balanced":true,"total_debits":"100.00","total_credits":"100.00",
        "rows":[{"id":"a1","code":"1000","name":"Zeta Bank","type":"asset","debits":"100.00","credits":"0","balance":"100.00"}]}"#;
    const INCOME: &str = r#"{"rows":[{"id":"a3","name":"Sales","type":"revenue","amount":"40.00"}],
        "total_revenue":"40.00","total_expense":"0.00","net_income":"40.00"}"#;
    const SHEET: &str = r#"{"balanced":true,
        "assets":[{"code":"1000","name":"Zeta Bank","type":"asset","balance":"100.00"}],
        "liabilities":[],"equity":[],"total_assets":"100.00","total_liabilities":"0.00",
        "total_equity":"0.00","net_income":"40.00"}"#;
    const PERIODS: &str = r#"{"periods":[{"name":"2026-11","status":"open"}]}"#;

    let server = FakeServer::new();
    server.answer("GET /api/gl/trial-balance", 200, TRIAL);
    server.answer("GET /api/gl/reports/income-statement", 200, INCOME);
    server.answer("GET /api/gl/reports/balance-sheet", 200, SHEET);
    server.answer("GET /api/gl/periods", 200, PERIODS);
    let state = signed_in(&server, ACCOUNTANT);

    gl(&state, GlMsg::LoadTrialBalance);
    let trial = render(&state, "/gl/reports/trial-balance");
    assert!(all_text(&trial).contains("Zeta Bank"), "trial balance rows");
    assert_accessible(&trial);

    gl(&state, GlMsg::LoadIncomeStatement);
    let income = render(&state, "/gl/reports/income-statement");
    assert!(all_text(&income).contains("Sales"), "income rows");
    assert_accessible(&income);

    gl(&state, GlMsg::LoadBalanceSheet);
    let sheet = render(&state, "/gl/reports/balance-sheet");
    assert!(all_text(&sheet).contains("Zeta Bank"), "balance sheet rows");
    assert_accessible(&sheet);

    gl(&state, GlMsg::LoadPeriods);
    let periods = render(&state, "/gl/periods");
    assert!(all_text(&periods).contains("2026-11"), "periods");
    assert_accessible(&periods);
}

#[test]
fn sorting_by_name_changes_the_row_order() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    let by_code = all_text(&render(&state, "/gl"));
    assert!(by_code.find("1000 Zeta").unwrap() < by_code.find("2000 Alpha").unwrap());

    gl(&state, GlMsg::Sort(SortKey::Name));
    let by_name = all_text(&render(&state, "/gl"));
    assert!(by_name.find("2000 Alpha").unwrap() < by_name.find("1000 Zeta").unwrap());
}

#[test]
fn empty_chart_says_no_accounts_for_this_tenant() {
    let server = FakeServer::new();
    server.answer(GET_ACCOUNTS, 200, r#"{"accounts":[]}"#);
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, "/gl");
    assert!(all_text(&screen).contains("No accounts for this tenant."));
    assert_accessible(&screen);
}

#[test]
fn server_failure_shows_the_fixed_message_not_backend_text() {
    let server = FakeServer::new();
    server.answer(GET_ACCOUNTS, 500, r#"{"error":"panic at db.rs:12"}"#);
    let state = signed_in(&server, ACCOUNTANT);
    let text = all_text(&render(&state, "/gl"));
    assert!(text.contains(&ApiError::Internal.user_message()), "{text}");
    assert!(!text.contains("db.rs"), "backend detail leaked: {text}");
}

#[test]
fn balance_screen_shows_the_servers_figures_with_two_decimals() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, "/gl/accounts/a1");
    let text = all_text(&screen);
    assert!(text.contains("Debits 100.00"), "{text}");
    assert!(text.contains("Credits 0.00"), "{text}");
    assert!(text.contains("Balance 100.00"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn viewer_lists_accounts_but_is_refused_the_journal_form() {
    let server = FakeServer::new();
    let state = signed_in(&server, VIEWER);
    assert!(all_text(&render(&state, "/gl")).contains("Balance for 1000"));
    let refused = all_text(&render(&state, "/gl/journal/new"));
    assert!(refused.contains("Not allowed"), "{refused}");
    assert!(!refused.contains("Post entry"), "{refused}");
    assert!(server.requests("POST /api/gl/journal").is_empty());
}

#[test]
fn balanced_entry_posts_and_then_refreshes_from_the_server() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "100.00", "100.00");
    assert!(all_text(&render(&state, "/gl/journal/new"))
        .contains("Balanced: debits 100.00, credits 100.00."));

    gl(&state, GlMsg::Submit);
    let screen = render(&state, "/gl/journal/new");
    assert!(all_text(&screen).contains("Posted transaction tx-1."));
    assert_accessible(&screen);

    let posts = server.requests(POST_JOURNAL);
    assert_eq!(posts.len(), 1);
    let body = posts[0].body.clone().unwrap();
    assert!(body.contains(r#""amount":"100.00""#), "{body}");
    assert!(body.contains(r#""side":"credit""#), "{body}");
    // Accounts are fetched again after the post, from the server.
    assert!(server.requests(GET_ACCOUNTS).len() >= 2);
}

#[test]
fn unbalanced_entry_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "100.00", "99.99");
    let screen = render(&state, "/gl/journal/new");
    assert!(all_text(&screen).contains("Out by 0.01"));

    gl(&state, GlMsg::Submit);
    assert!(server.requests(POST_JOURNAL).is_empty());
}

#[test]
fn entry_with_one_leg_is_never_sent() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    gl(&state, GlMsg::Period("2026-12".into()));
    gl(&state, GlMsg::LegAccount(0, "a1".into()));
    gl(&state, GlMsg::LegAmount(0, "10.00".into()));
    gl(&state, GlMsg::RemoveLeg(1));
    gl(&state, GlMsg::Submit);
    assert!(server.requests(POST_JOURNAL).is_empty());
    assert!(
        all_text(&render(&state, "/gl/journal/new")).contains("An entry needs at least two legs.")
    );
}

#[test]
fn closed_period_shows_the_server_banner() {
    let server = FakeServer::new();
    server.answer(
        POST_JOURNAL,
        409,
        r#"{"error":"period 2026-12 is closed or locked"}"#,
    );
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "10.00", "10.00");
    gl(&state, GlMsg::Submit);
    let text = all_text(&render(&state, "/gl/journal/new"));
    assert!(
        text.contains("period 2026-12 is closed or locked"),
        "{text}"
    );
}

#[test]
fn validation_error_from_server_is_shown() {
    let server = FakeServer::new();
    server.answer(POST_JOURNAL, 422, r#"{"error":"account 1000 is inactive"}"#);
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "10.00", "10.00");
    gl(&state, GlMsg::Submit);
    assert!(all_text(&render(&state, "/gl/journal/new")).contains("account 1000 is inactive"));
}

#[test]
fn expired_token_returns_to_sign_in_without_calling_the_server() {
    let server = FakeServer::new();
    let state = AppState::new().with_transport(server.clone());
    sign_in(
        &state,
        r#"{"sub":"ada","tenant":"acme","roles":["accountant"],"exp":1}"#,
    );
    let text = all_text(&render(&state, "/gl"));
    assert!(text.contains("Sign in to continue."), "{text}");
    assert!(server.seen.borrow().is_empty());
}

#[test]
fn switching_tenant_drops_the_previous_tenants_data() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl");
    assert_eq!(server.requests(GET_ACCOUNTS).len(), 1);

    state.session.sign_out();
    sign_in(
        &state,
        r#"{"sub":"bob","tenant":"globex","roles":["accountant"]}"#,
    );
    render(&state, "/gl");
    assert_eq!(
        server.requests(GET_ACCOUNTS).len(),
        2,
        "the other tenant's accounts must be fetched again, not reused"
    );
}

#[test]
fn unknown_path_under_gl_is_not_found() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    assert!(all_text(&render(&state, "/gl/nope/deep")).contains("Page not found"));
}

/// The GL state the running app holds, so a test can put a screen into a given state.
fn gl_state(state: &AppState) -> Rc<tpt_app_erp_gl::state::GlState> {
    state.module_state::<tpt_app_erp_gl::state::GlState>()
}

/// Whether the first button labelled `label` is disabled.
fn button_disabled(ui: &UITree<Msg>, label: &str) -> bool {
    walk(ui)
        .into_iter()
        .find(|node| text_of(node) == Some(label))
        .map(|node| node.meta.attrs.iter().any(|(name, _)| name == "disabled"))
        .unwrap_or(false)
}

#[test]
fn loading_accounts_shows_a_placeholder_and_no_data() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl");
    gl_state(&state)
        .accounts
        .set(tpt_app_erp_gl::state::Slot::Loading(1));
    let screen = render(&state, "/gl");
    assert!(all_text(&screen).contains("Loading accounts"));
    assert!(!all_text(&screen).contains("Balance for"));
    assert_accessible(&screen);
}

#[test]
fn loading_balance_shows_a_placeholder() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/accounts/a1");
    let gl = gl_state(&state);
    let mut balances = gl.balances.get();
    balances.insert("a1".into(), tpt_app_erp_gl::state::Slot::Loading(1));
    gl.balances.set(balances);
    assert!(all_text(&render(&state, "/gl/accounts/a1")).contains("Loading balance"));
}

#[test]
fn submit_is_ignored_and_disabled_while_a_post_is_in_flight() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "100.00", "100.00");
    gl_state(&state)
        .post
        .set(tpt_app_erp_gl::state::PostState::InFlight);

    let screen = render(&state, "/gl/journal/new");
    assert!(button_disabled(&screen, "Post entry"));
    gl(&state, GlMsg::Submit);
    assert!(
        server.requests(POST_JOURNAL).is_empty(),
        "a second submit while one is in flight must not be sent"
    );
}

#[test]
fn an_unbalanced_draft_disables_the_submit_button() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "100.00", "99.99");
    assert!(button_disabled(
        &render(&state, "/gl/journal/new"),
        "Post entry"
    ));
}

#[test]
fn a_server_that_cannot_be_reached_shows_the_network_banner() {
    let server = FakeServer::new();
    *server.down.borrow_mut() = true;
    let state = signed_in(&server, ACCOUNTANT);
    let text = all_text(&render(&state, "/gl"));
    assert!(text.contains(&ApiError::Network.user_message()), "{text}");
}

#[test]
fn diagnostics_lists_recent_failures_newest_first() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    assert!(all_text(&render(&state, "/diagnostics")).contains("No failures recorded"));

    *server.down.borrow_mut() = true;
    render(&state, "/gl");
    let text = all_text(&render(&state, "/diagnostics"));
    assert!(text.contains(&ApiError::Network.user_message()), "{text}");
    assert!(!text.contains("No failures recorded"));
    assert!(
        !text.contains("Bearer")
            && !text.contains(&state.session.current().unwrap().token().to_string()),
        "tokens must never appear on the diagnostics screen"
    );
}

#[test]
fn diagnostics_asks_for_sign_in_when_signed_out() {
    let state = AppState::new().with_transport(FakeServer::new());
    assert!(all_text(&render(&state, "/diagnostics")).contains("Sign in to continue."));
}

#[test]
fn journal_shows_a_placeholder_while_accounts_load() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    gl_state(&state)
        .accounts
        .set(tpt_app_erp_gl::state::Slot::Loading(1));
    let screen = render(&state, "/gl/journal/new");
    assert!(all_text(&screen).contains("Loading accounts for the account picker"));
    assert_accessible(&screen);
}

#[test]
fn journal_error_banner_is_accessible() {
    let server = FakeServer::new();
    server.answer(POST_JOURNAL, 422, r#"{"error":"account 1000 is inactive"}"#);
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "10.00", "10.00");
    gl(&state, GlMsg::Submit);
    assert_accessible(&render(&state, "/gl/journal/new"));
}

#[test]
fn balance_error_banner_is_accessible() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/gl/accounts/a1/balance",
        500,
        r#"{"error":"boom"}"#,
    );
    let state = signed_in(&server, ACCOUNTANT);
    assert_accessible(&render(&state, "/gl/accounts/a1"));
}

#[test]
fn a_401_signs_out_and_the_same_route_then_asks_for_sign_in() {
    let server = FakeServer::new();
    server.answer(GET_ACCOUNTS, 401, r#"{"error":"token expired"}"#);
    let state = signed_in(&server, ACCOUNTANT);
    // The first render makes the call; the server refuses it and the session is dropped.
    render(&state, "/gl");
    assert!(state.session.current().is_none(), "a 401 must sign out");
    // The route is unchanged, so the same path now shows the sign-in prompt.
    let text = all_text(&render(&state, "/gl"));
    assert!(text.contains("Sign in to continue."), "{text}");
}

#[test]
fn navigation_is_by_button_so_the_session_survives_a_move() {
    use tpt_appfront::core::NodeKind;
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, "/gl");
    let plain_links = walk(&screen)
        .into_iter()
        .filter(|node| matches!(node.kind, NodeKind::Link { .. }))
        .count();
    assert_eq!(
        plain_links, 0,
        "a plain <a href> reloads the page and drops the session"
    );
    // A balance row's button asks the shell to move, and the session is kept.
    assert_eq!(
        apply(&state, Msg::Navigate("/gl/accounts/a1".into())).as_deref(),
        Some("/gl/accounts/a1")
    );
    assert!(state.session.current().is_some());
}

#[test]
fn journal_fields_have_visible_labels_as_well_as_accessible_names() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    let text = all_text(&render(&state, "/gl/journal/new"));
    for label in ["Period", "Memo", "Leg 1", "Leg 2", "Amount"] {
        assert!(
            text.contains(label),
            "missing visible label {label}: {text}"
        );
    }
}

#[test]
fn account_with_no_postings_shows_zero_figures_not_a_blank_screen() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/gl/accounts/a2/balance",
        200,
        r#"{"id":"a2","code":"2000","debits":"0","credits":"0","balance":"0","version":0}"#,
    );
    let state = signed_in(&server, VIEWER);
    let screen = render(&state, "/gl/accounts/a2");
    let text = all_text(&screen);
    assert!(text.contains("Debits 0.00"), "{text}");
    assert!(text.contains("Credits 0.00"), "{text}");
    assert!(text.contains("Balance 0.00"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn balance_refused_by_the_server_shows_the_role_message_and_no_figures() {
    let server = FakeServer::new();
    server.answer(
        "GET /api/gl/accounts/a1/balance",
        403,
        r#"{"error":"role required"}"#,
    );
    let state = signed_in(&server, VIEWER);
    let screen = render(&state, "/gl/accounts/a1");
    let text = all_text(&screen);
    assert!(
        text.contains("Your role does not allow this action."),
        "{text}"
    );
    assert!(!text.contains("Balance 100.00"), "{text}");
    assert!(!text.contains("role required"), "{text}");
    assert_accessible(&screen);
}

#[test]
fn balance_panel_shows_the_figures_the_server_returns_after_a_post() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    // Load the balance first, so the post has a loaded balance to refresh.
    assert!(all_text(&render(&state, "/gl/accounts/a1")).contains("Debits 100.00"));

    // The server now reports the account after the entry: debits rose by 50.00.
    server.answer(
        "GET /api/gl/accounts/a1/balance",
        200,
        r#"{"id":"a1","code":"1000","debits":"150.00","credits":"0","balance":"150.00","version":4}"#,
    );
    render(&state, "/gl/journal/new");
    fill_balanced(&state, "50.00", "50.00");
    gl(&state, GlMsg::Submit);
    assert!(all_text(&render(&state, "/gl/journal/new")).contains("Posted transaction tx-1."));

    let text = all_text(&render(&state, "/gl/accounts/a1"));
    assert!(text.contains("Debits 150.00"), "{text}");
    assert!(text.contains("Balance 150.00"), "{text}");
    assert!(!text.contains("Debits 100.00"), "{text}");
}

#[test]
fn every_screen_passes_the_accessibility_lint_in_each_state() {
    // Loaded, failed and signed-out states of each mounted screen, plus the not-found page.
    let paths = [
        "/gl",
        "/gl/accounts/a1",
        "/gl/journal/new",
        "/diagnostics",
        "/gl/nope",
    ];
    for path in paths {
        let server = FakeServer::new();
        let state = signed_in(&server, ACCOUNTANT);
        assert_accessible(&render(&state, path));
    }
    for path in ["/gl", "/gl/accounts/a1"] {
        let server = FakeServer::new();
        server.answer("GET /api/gl/accounts", 500, r#"{"error":"boom"}"#);
        server.answer(
            "GET /api/gl/accounts/a1/balance",
            500,
            r#"{"error":"boom"}"#,
        );
        let state = signed_in(&server, ACCOUNTANT);
        assert_accessible(&render(&state, path));
    }
    let server = FakeServer::new();
    let state = AppState::new().with_transport(server.clone());
    for path in ["/gl", "/gl/accounts/a1", "/diagnostics"] {
        assert_accessible(&render(&state, path));
    }
}

/// Whether some node has attribute `name` set to `value`.
fn node_with_attr(ui: &UITree<Msg>, name: &str, value: &str) -> bool {
    walk(ui)
        .into_iter()
        .any(|node| node.meta.attrs.iter().any(|(n, v)| n == name && v == value))
}

#[test]
fn a_mistyped_amount_is_named_next_to_its_field_and_linked_to_it() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    gl(&state, GlMsg::LegAmount(0, "abc".into()));
    let screen = render(&state, "/gl/journal/new");
    let text = all_text(&screen);
    assert!(text.contains("Enter a number such as 100.00."), "{text}");
    // The error has an id, and the amount input points at it.
    assert!(node_with_attr(&screen, "id", "amount-error-leg-1"));
    assert!(node_with_attr(&screen, "role", "alert"));
    assert!(node_with_attr(&screen, "aria-live", "polite"));
    assert!(node_with_attr(
        &screen,
        "aria-describedby",
        "amount-error-leg-1"
    ));
    assert_accessible(&screen);
}

#[test]
fn an_empty_amount_is_not_flagged_before_the_user_types() {
    let server = FakeServer::new();
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, "/gl/journal/new");
    let screen = render(&state, "/gl/journal/new");
    assert!(!node_with_attr(&screen, "id", "amount-error-leg-1"));
    assert!(!node_with_attr(
        &screen,
        "aria-describedby",
        "amount-error-leg-1"
    ));
}

const TRIAL_BALANCED: &str = r#"{"balanced":true,"total_debits":"100.00","total_credits":"100.00","rows":[
    {"id":"a1","code":"1000","name":"Zeta Bank","type":"asset","debits":"100.00","credits":"0","balance":"100.00"},
    {"id":"a2","code":"2000","name":"Alpha Loans","type":"liability","debits":"0","credits":"100.00","balance":"100.00"}
]}"#;
const TRIAL_UNBALANCED: &str = r#"{"balanced":false,"total_debits":"100.00","total_credits":"90.00","rows":[
    {"id":"a1","code":"1000","name":"Zeta Bank","type":"asset","debits":"100.00","credits":"0","balance":"100.00"}
]}"#;
const GET_TRIAL: &str = "GET /api/gl/trial-balance";
const TRIAL_PATH: &str = "/gl/reports/trial-balance";

#[test]
fn accountant_reads_the_trial_balance_and_it_says_whether_the_books_balance() {
    let server = FakeServer::new();
    server.answer(GET_TRIAL, 200, TRIAL_BALANCED);
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, TRIAL_PATH);
    let text = all_text(&screen);
    assert!(text.contains("The books balance"), "{text}");
    assert!(
        text.contains("Total debits 100.00, total credits 100.00."),
        "{text}"
    );
    assert!(
        text.contains("1000 Zeta Bank asset 100.00 0.00 100.00"),
        "{text}"
    );
    assert_accessible(&screen);
    assert_eq!(
        server.requests(GET_TRIAL).len(),
        1,
        "the first view loads once"
    );
}

#[test]
fn an_unbalanced_trial_balance_says_so_and_shows_the_servers_totals() {
    let server = FakeServer::new();
    server.answer(GET_TRIAL, 200, TRIAL_UNBALANCED);
    let state = signed_in(&server, ACCOUNTANT);
    let text = all_text(&render(&state, TRIAL_PATH));
    assert!(text.contains("The books do not balance"), "{text}");
    assert!(
        text.contains("Total debits 100.00, total credits 90.00."),
        "{text}"
    );
}

#[test]
fn refresh_loads_the_trial_balance_again() {
    let server = FakeServer::new();
    server.answer(GET_TRIAL, 200, TRIAL_UNBALANCED);
    let state = signed_in(&server, ACCOUNTANT);
    assert!(all_text(&render(&state, TRIAL_PATH)).contains("do not balance"));
    server.answer(GET_TRIAL, 200, TRIAL_BALANCED);
    gl(&state, GlMsg::LoadTrialBalance);
    assert!(all_text(&render(&state, TRIAL_PATH)).contains("The books balance"));
    assert_eq!(server.requests(GET_TRIAL).len(), 2);
}

#[test]
fn a_role_outside_the_report_roles_is_refused_the_trial_balance() {
    let server = FakeServer::new();
    server.answer(GET_TRIAL, 200, TRIAL_BALANCED);
    let state = signed_in(
        &server,
        r#"{"sub":"bo","tenant":"acme","roles":["biller"]}"#,
    );
    let refused = all_text(&render(&state, TRIAL_PATH));
    assert!(refused.contains("Not allowed"), "{refused}");
    assert!(
        server.requests(GET_TRIAL).is_empty(),
        "a refused screen sends no request"
    );
}

#[test]
fn a_trial_balance_failure_shows_the_fixed_message() {
    let server = FakeServer::new();
    server.answer(GET_TRIAL, 500, r#"{"error":"panic at ledger.rs:7"}"#);
    let state = signed_in(&server, ACCOUNTANT);
    let text = all_text(&render(&state, TRIAL_PATH));
    assert!(text.contains(&ApiError::Internal.user_message()), "{text}");
    assert!(!text.contains("ledger.rs"), "backend detail leaked: {text}");
}

const INCOME: &str = r#"{"rows":[{"id":"r1","name":"Sales","type":"revenue","amount":"120"},
    {"id":"e1","name":"Rent","type":"expense","amount":"20"}],
    "total_revenue":"120","total_expense":"20","net_income":"100"}"#;
const SHEET_BALANCED: &str = r#"{"balanced":true,
    "assets":[{"code":"1000","name":"Cash","type":"asset","balance":"100"}],
    "liabilities":[],
    "equity":[{"code":"3000","name":"Capital","type":"equity","balance":"100"}],
    "total_assets":"100","total_liabilities":"0","total_equity":"100","net_income":"0"}"#;
const SHEET_UNBALANCED: &str = r#"{"balanced":false,
    "assets":[{"code":"1000","name":"Cash","type":"asset","balance":"100"}],
    "liabilities":[],"equity":[],
    "total_assets":"100","total_liabilities":"0","total_equity":"0","net_income":"0"}"#;
const GET_INCOME: &str = "GET /api/gl/reports/income-statement";
const GET_SHEET: &str = "GET /api/gl/reports/balance-sheet";
const INCOME_PATH: &str = "/gl/reports/income-statement";
const SHEET_PATH: &str = "/gl/reports/balance-sheet";

#[test]
fn accountant_reads_the_income_statement_with_the_servers_totals() {
    let server = FakeServer::new();
    server.answer(GET_INCOME, 200, INCOME);
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, INCOME_PATH);
    let text = all_text(&screen);
    assert!(
        text.contains("Total revenue 120.00, total expense 20.00, net income 100.00."),
        "{text}"
    );
    assert!(text.contains("Sales revenue 120.00"), "{text}");
    assert!(text.contains("Rent expense 20.00"), "{text}");
    assert_accessible(&screen);
    assert_eq!(server.requests(GET_INCOME).len(), 1);
}

#[test]
fn an_empty_income_statement_says_there_are_no_postings() {
    let server = FakeServer::new();
    server.answer(
        GET_INCOME,
        200,
        r#"{"rows":[],"total_revenue":"0","total_expense":"0","net_income":"0"}"#,
    );
    let state = signed_in(&server, VIEWER);
    assert!(all_text(&render(&state, INCOME_PATH)).contains("No revenue or expense postings."));
}

#[test]
fn a_balanced_sheet_says_so_and_lists_each_section() {
    let server = FakeServer::new();
    server.answer(GET_SHEET, 200, SHEET_BALANCED);
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, SHEET_PATH);
    let text = all_text(&screen);
    assert!(text.contains("The balance sheet balances"), "{text}");
    assert!(text.contains("1000 Cash asset 100.00"), "{text}");
    assert!(text.contains("3000 Capital equity 100.00"), "{text}");
    assert!(text.contains("No liabilities accounts."), "{text}");
    assert_accessible(&screen);
}

#[test]
fn an_unbalanced_sheet_says_so() {
    let server = FakeServer::new();
    server.answer(GET_SHEET, 200, SHEET_UNBALANCED);
    let state = signed_in(&server, ACCOUNTANT);
    assert!(all_text(&render(&state, SHEET_PATH)).contains("does not balance"));
}

#[test]
fn a_role_outside_the_report_roles_is_refused_both_reports() {
    let server = FakeServer::new();
    server.answer(GET_INCOME, 200, INCOME);
    server.answer(GET_SHEET, 200, SHEET_BALANCED);
    let state = signed_in(
        &server,
        r#"{"sub":"bo","tenant":"acme","roles":["biller"]}"#,
    );
    for path in [INCOME_PATH, SHEET_PATH] {
        let refused = all_text(&render(&state, path));
        assert!(refused.contains("Not allowed"), "{path}: {refused}");
    }
    assert!(server.requests(GET_INCOME).is_empty());
    assert!(server.requests(GET_SHEET).is_empty());
}

#[test]
fn a_report_failure_shows_the_fixed_message_not_backend_text() {
    let server = FakeServer::new();
    server.answer(GET_INCOME, 500, r#"{"error":"panic at reporting.rs:3"}"#);
    server.answer(GET_SHEET, 500, r#"{"error":"panic at reporting.rs:9"}"#);
    let state = signed_in(&server, ACCOUNTANT);
    for path in [INCOME_PATH, SHEET_PATH] {
        let text = all_text(&render(&state, path));
        assert!(
            text.contains(&ApiError::Internal.user_message()),
            "{path}: {text}"
        );
        assert!(
            !text.contains("reporting.rs"),
            "{path}: backend detail leaked: {text}"
        );
    }
}

const PERIODS: &str =
    r#"{"periods":[{"name":"2026-11","status":"closed"},{"name":"2026-12","status":"open"}]}"#;
const GET_PERIODS: &str = "GET /api/gl/periods";
const PERIODS_PATH: &str = "/gl/periods";

#[test]
fn an_accountant_sees_each_period_and_only_the_moves_its_status_allows() {
    let server = FakeServer::new();
    server.answer(GET_PERIODS, 200, PERIODS);
    let state = signed_in(&server, ACCOUNTANT);
    let screen = render(&state, PERIODS_PATH);
    let text = all_text(&screen);
    assert!(text.contains("2026-12 open"), "{text}");
    assert!(text.contains("Move 2026-12 to soft_close"), "{text}");
    assert!(text.contains("Move 2026-11 to locked"), "{text}");
    assert!(text.contains("Move 2026-11 to reconciling"), "{text}");
    assert!(
        !text.contains("Move 2026-12 to closed"),
        "an open period cannot skip to closed: {text}"
    );
    assert_accessible(&screen);
}

#[test]
fn a_viewer_reads_the_periods_but_is_offered_no_move() {
    let server = FakeServer::new();
    server.answer(GET_PERIODS, 200, PERIODS);
    let state = signed_in(&server, VIEWER);
    let text = all_text(&render(&state, PERIODS_PATH));
    assert!(text.contains("2026-12 open"), "{text}");
    assert!(!text.contains("Move "), "{text}");
}

#[test]
fn a_move_is_posted_and_the_list_is_loaded_again() {
    let server = FakeServer::new();
    server.answer(GET_PERIODS, 200, PERIODS);
    server.answer(
        "POST /api/gl/periods/2026-12/transition",
        200,
        r#"{"name":"2026-12","status":"soft_close"}"#,
    );
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, PERIODS_PATH);
    server.answer(
        GET_PERIODS,
        200,
        r#"{"periods":[{"name":"2026-11","status":"closed"},{"name":"2026-12","status":"soft_close"}]}"#,
    );
    gl(
        &state,
        GlMsg::MovePeriod {
            name: "2026-12".into(),
            to: "soft_close".into(),
        },
    );
    let posted = server.requests("POST /api/gl/periods/2026-12/transition");
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].body.as_deref(), Some(r#"{"to":"soft_close"}"#));
    let text = all_text(&render(&state, PERIODS_PATH));
    assert!(text.contains("2026-12 soft_close"), "{text}");
    assert!(
        !text.contains("does not"),
        "no error after a move that worked: {text}"
    );
}

#[test]
fn a_refused_move_is_shown_with_the_servers_reason() {
    let server = FakeServer::new();
    server.answer(GET_PERIODS, 200, PERIODS);
    server.answer(
        "POST /api/gl/periods/2026-11/transition",
        422,
        r#"{"error":"the trial balance does not balance, so the period cannot close"}"#,
    );
    let state = signed_in(&server, ACCOUNTANT);
    render(&state, PERIODS_PATH);
    gl(
        &state,
        GlMsg::MovePeriod {
            name: "2026-11".into(),
            to: "locked".into(),
        },
    );
    let text = all_text(&render(&state, PERIODS_PATH));
    assert!(
        text.contains("the trial balance does not balance"),
        "{text}"
    );
}

#[test]
fn a_role_outside_the_report_roles_is_refused_the_periods() {
    let server = FakeServer::new();
    server.answer(GET_PERIODS, 200, PERIODS);
    let state = signed_in(
        &server,
        r#"{"sub":"bo","tenant":"acme","roles":["biller"]}"#,
    );
    let refused = all_text(&render(&state, PERIODS_PATH));
    assert!(refused.contains("Not allowed"), "{refused}");
    assert!(server.requests(GET_PERIODS).is_empty());
}
