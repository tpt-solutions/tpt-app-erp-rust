//! The application shell: state, messages, route guards, nav, and mount.
//!
//! Views are built from state on every render. A message updates state, then the current route
//! is navigated to again, which rebuilds the view from the new state.
//!
//! Domain code does not live here. A domain is a list of [`Module`]s. Each one declares its nav
//! links and screens, and the shell applies the session and role guards, so a module only states
//! which roles a screen needs.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use tpt_appfront::core::RouteTable;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::api::diagnostics::Diagnostics;
use crate::api::{DefaultTransport, DynTransport};
use crate::events::{self, EventLog};

/// How many failures the diagnostics screen keeps.
pub const DIAGNOSTICS_CAPACITY: usize = 50;
use crate::auth::oidc::{self, SignInMode};
use crate::auth::store::SessionStore;
use crate::auth::Session;
use crate::ui;

/// A callback that asks the shell to draw again.
type Redraw = Rc<dyn Fn()>;

/// Route parameters, for example `id` in `/gl/accounts/:id`.
pub type Params = HashMap<String, String>;

/// Everything the views read and the messages change.
#[derive(Clone)]
#[non_exhaustive]
pub struct AppState {
    /// Shown as the document title. Set by the build (spec 5.1, `tpt-app-erp.toml`).
    pub app_name: &'static str,
    /// Shown as the header heading on every screen.
    pub header_text: &'static str,
    pub session: SessionStore,
    /// The token being typed on the sign-in screen. Cleared once signed in.
    pub token_draft: Signal<String>,
    /// Why the last sign-in attempt failed, if it did.
    pub sign_in_error: Signal<Option<String>>,
    /// How this server signs users in, read from `GET /auth/config` at start-up. `None` until the
    /// read finishes, or if it failed.
    pub sign_in_mode: Signal<Option<SignInMode>>,
    /// The OIDC client id for this build (build configuration, not published by the server).
    /// Empty means this build cannot start an OIDC sign-in.
    pub oidc_client_id: &'static str,
    /// How requests reach erp-server. The browser build uses `fetch`; tests inject a fake.
    pub transport: Rc<dyn DynTransport>,
    /// Recent API failures, for the diagnostics screen (spec 14). Shared by every module.
    pub diagnostics: Signal<Diagnostics>,
    /// The admin event view (M5): events received so far, newest kept.
    pub admin_events: Signal<EventLog>,
    /// Whether the event stream is being read.
    pub watching: Signal<bool>,
    /// Bumped on every start and stop. A reader whose generation is no longer current stops.
    pub watch_generation: Signal<u64>,
    /// Why the event stream failed, if it did (for example the role does not allow it).
    pub event_error: Signal<Option<String>>,
    /// Asks the shell to draw again. Set at mount; background tasks use it after a change.
    redraw: Rc<RefCell<Option<Redraw>>>,
    /// One shared value per module type, so state survives the module list being rebuilt.
    module_states: Rc<RefCell<HashMap<TypeId, Rc<dyn Any>>>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            app_name: DEFAULT_APP_NAME,
            header_text: DEFAULT_APP_NAME,
            session: SessionStore::new(),
            token_draft: Signal::new(String::new()),
            sign_in_error: Signal::new(None),
            sign_in_mode: Signal::new(None),
            oidc_client_id: "",
            transport: Rc::new(DefaultTransport::default()),
            diagnostics: Signal::new(Diagnostics::new(DIAGNOSTICS_CAPACITY)),
            admin_events: Signal::new(EventLog::new()),
            watching: Signal::new(false),
            watch_generation: Signal::new(0),
            event_error: Signal::new(None),
            redraw: Rc::new(RefCell::new(None)),
            module_states: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    /// Set the names this build shows. Called once at startup, before any route is built.
    pub fn with_branding(mut self, app_name: &'static str, header_text: &'static str) -> Self {
        self.app_name = app_name;
        self.header_text = header_text;
        self
    }

    /// Set the OIDC client id this build signs in with.
    pub fn with_oidc_client_id(mut self, client_id: &'static str) -> Self {
        self.oidc_client_id = client_id;
        self
    }

    /// Whether an OIDC sign-in can start from this build right now.
    pub fn oidc_available(&self) -> bool {
        !self.oidc_client_id.is_empty()
            && matches!(self.sign_in_mode.get(), Some(SignInMode::Oidc(_)))
    }

    /// Set how the shell is asked to draw again. Called once at mount.
    pub fn set_redraw(&self, redraw: Rc<dyn Fn()>) {
        *self.redraw.borrow_mut() = Some(redraw);
    }

    /// Ask the shell to draw again, if a redraw is set.
    pub fn redraw(&self) {
        let redraw = self.redraw.borrow().clone();
        if let Some(redraw) = redraw {
            redraw();
        }
    }

    /// Use another transport for every request. Tests pass a fake server here.
    pub fn with_transport(mut self, transport: Rc<dyn DynTransport>) -> Self {
        self.transport = transport;
        self
    }

    /// The state a module keeps for the whole run, created on first use. The module list is
    /// rebuilt for every route and message, so a module must keep its state here, not in itself.
    pub fn module_state<T: Default + 'static>(&self) -> Rc<T> {
        let mut states = self.module_states.borrow_mut();
        let entry = states
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Rc::new(T::default()) as Rc<dyn Any>);
        entry
            .clone()
            .downcast::<T>()
            .unwrap_or_else(|_| unreachable!("entry is keyed by its own type"))
    }
}

/// The default name, used when a build does not set one.
pub const DEFAULT_APP_NAME: &str = "TPT ERP";

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Everything the user can do. Core messages are handled in [`apply`]. A module's own messages
/// travel as [`Msg::Module`] and are handled by that module's [`Module::update`].
#[derive(Clone)]
#[non_exhaustive]
pub enum Msg {
    TokenDraft(String),
    SignIn,
    /// Start reading the admin event stream (M5).
    AdminWatchStart,
    /// Stop reading the admin event stream.
    AdminWatchStop,
    /// Start the provider sign-in (M2). Leaves the page on a browser build.
    OidcSignIn,
    SignOut,
    /// Move to a path inside the app. Links are buttons that send this, not `<a href>`: a plain
    /// link reloads the page, which drops the in-memory session.
    Navigate(String),
    /// A module's message. The payload is the module's own type, downcast by that module.
    Module(Rc<dyn Any>),
}

impl fmt::Debug for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The draft holds a token. It is never printed.
            Msg::TokenDraft(_) => f.write_str("TokenDraft(..)"),
            Msg::SignIn => f.write_str("SignIn"),
            Msg::OidcSignIn => f.write_str("OidcSignIn"),
            Msg::AdminWatchStart => f.write_str("AdminWatchStart"),
            Msg::AdminWatchStop => f.write_str("AdminWatchStop"),
            Msg::SignOut => f.write_str("SignOut"),
            Msg::Navigate(path) => write!(f, "Navigate({path})"),
            Msg::Module(_) => f.write_str("Module(..)"),
        }
    }
}

/// Who may see a screen or a nav link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Access {
    /// Any signed-in, unexpired session.
    SignedIn,
    /// Signed in with at least one of these roles. The server still makes the final decision.
    Roles(&'static [&'static str]),
}

impl Access {
    fn allows(self, session: &Session) -> bool {
        match self {
            Access::SignedIn => true,
            Access::Roles(roles) => session.has_any_role(roles),
        }
    }
}

/// One entry in the header navigation.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct NavLink {
    pub label: &'static str,
    pub path: &'static str,
    pub access: Access,
}

impl NavLink {
    /// A header link. Build one with this, not a struct literal, so new fields can be added
    /// without breaking modules.
    pub const fn new(label: &'static str, path: &'static str, access: Access) -> Self {
        Self {
            label,
            path,
            access,
        }
    }
}

/// A screen's view: builds the body from the route parameters.
type ScreenView = Rc<dyn Fn(&Params) -> UITree<Msg>>;

/// One route a module provides. The shell wraps the view in the session and role guard.
#[non_exhaustive]
pub struct Screen {
    pub pattern: &'static str,
    pub access: Access,
    view: ScreenView,
}

impl Screen {
    pub fn new(
        pattern: &'static str,
        access: Access,
        view: impl Fn(&Params) -> UITree<Msg> + 'static,
    ) -> Self {
        Self {
            pattern,
            access,
            view: Rc::new(view),
        }
    }
}

/// What a module did with a message it was offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Update {
    /// Not this module's message. The next module is offered it.
    Ignored,
    /// Handled. Stay on the current screen.
    Stay,
    /// Handled. Move to this path.
    Go(&'static str),
}

/// A domain feature: nav links, screens, and the messages those screens send.
///
/// Modules are compiled into the app. The core never loads code at run time.
pub trait Module {
    /// Stable id, unique across the modules in one build. Used in diagnostics.
    fn id(&self) -> &'static str;

    /// Header links this module adds. Each link is shown only when its access allows it.
    fn nav(&self) -> Vec<NavLink> {
        Vec::new()
    }

    /// The screens this module adds. Called once, when the route table is built.
    fn screens(&self, state: &AppState) -> Vec<Screen>;

    /// Handle a module message. Downcast `payload` to the module's own message type. Return
    /// [`Update::Ignored`] for messages that belong to another module.
    fn update(&self, _state: &AppState, _payload: &dyn Any) -> Update {
        Update::Ignored
    }
}

/// The frame every signed-in screen shares: a header with who is signed in, the nav, and the body.
fn shell(
    header_text: &str,
    session: Option<&Session>,
    nav: &[NavLink],
    body: UITree<Msg>,
) -> UITree<Msg> {
    let header = UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(1, header_text.to_string());
        if let Some(session) = session {
            c.text(format!(
                "Signed in as {} · tenant {}",
                session.subject(),
                session.tenant()
            ));
            c.button("Sign out").on_click(Msg::SignOut);
        }
    });
    // Links only to screens the role can use: a viewer never sees a control that would fail.
    let nav_tree = UITree::container(|c: &mut ContainerBuilder<Msg>| {
        for link in nav {
            if session.is_some_and(|s| link.access.allows(s)) {
                c.button(link.label)
                    .on_click(Msg::Navigate(link.path.to_string()));
            }
        }
    });
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.with(header);
        if session.is_some() {
            c.with(nav_tree);
        }
        c.with(body);
    })
}

/// Whether this build offers the development token sign-in (spec 6.2). Debug builds (`trunk serve`,
/// `trunk build`) offer it. Release builds, which are the production builds, do not: the token
/// field is left out and `Msg::SignIn` does nothing. Production sign-in is OIDC (spec M2).
pub const DEV_SIGN_IN: bool = cfg!(debug_assertions);

/// The sign-in screen. `oidc` offers the provider sign-in (M2). The token form is offered only in
/// debug builds. A build with neither says sign-in is not available.
pub fn sign_in_view(
    header_text: &str,
    draft: &str,
    error: Option<&str>,
    oidc: bool,
) -> UITree<Msg> {
    let form = UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Sign in".to_string());
        if oidc {
            c.text("You will be sent to your sign-in provider and brought back here.");
            c.button("Sign in with your organisation")
                .on_click(Msg::OidcSignIn);
        }
        if DEV_SIGN_IN {
            c.text("Development sign-in: paste an access token issued for your tenant.");
            c.input(draft.to_string())
                .aria("label", "Access token")
                .on_input(Msg::TokenDraft);
            c.button("Sign in").on_click(Msg::SignIn);
        } else if !oidc {
            c.text("Sign-in is not available in this build.");
        }
        if let Some(message) = error {
            c.with(ui::alert(message));
        }
    });
    shell(header_text, None, &[], form)
}

/// The diagnostics screen body (spec 14): recent failures, newest first. Each entry shows what
/// went wrong and when. Request bodies, tokens and server detail are never kept, so none show.
fn diagnostics_body(state: &AppState) -> UITree<Msg> {
    let entries: Vec<(u64, String)> = state.diagnostics.with(|ring| {
        ring.newest_first()
            .map(|entry| (entry.at_unix, entry.error.user_message()))
            .collect()
    });
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Diagnostics".to_string());
        c.text(
            "Recent failures in this session, newest first. Request bodies, tokens and server \
             detail are not kept.",
        );
        if entries.is_empty() {
            c.text("No failures recorded in this session.");
        } else {
            // A wrapper scrolls sideways on a narrow screen; the table keeps its columns.
            c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                t.data_grid(
                    ["Time (Unix seconds)", "What happened"],
                    entries
                        .iter()
                        .map(|(at, message)| [at.to_string(), message.clone()]),
                );
            }))
            .class("table-scroll");
        }
    })
}

fn not_allowed_view(
    header_text: &str,
    session: &Session,
    nav: &[NavLink],
    access: Access,
) -> UITree<Msg> {
    let reason = match access {
        Access::SignedIn => "Sign in to continue.".to_string(),
        Access::Roles(roles) => format!(
            "This screen needs one of these roles: {}.",
            roles.join(", ")
        ),
    };
    shell(
        header_text,
        Some(session),
        nav,
        UITree::container(|c: &mut ContainerBuilder<Msg>| {
            c.heading(2, "Not allowed".to_string());
            c.text(reason.as_str());
        }),
    )
}

fn not_found_view() -> UITree<Msg> {
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Page not found".to_string());
        c.button("Go to the start page")
            .on_click(Msg::Navigate("/".to_string()));
    })
}

/// The signed-in, unexpired session for a guarded route. `None` means show the sign-in prompt.
fn session_for(state: &AppState) -> Option<Session> {
    state
        .session
        .current()
        .filter(|s| !s.is_expired(now_unix()))
}

/// The prompt shown in place of a guarded screen when there is no usable session.
fn sign_in_prompt(state: &AppState) -> UITree<Msg> {
    sign_in_view(
        state.header_text,
        "",
        Some("Sign in to continue."),
        state.oidc_available(),
    )
}

/// The page shown on the way back from the provider (M2). Sign-in finishes in the background;
/// this page only waits, or shows why it failed.
fn callback_view(state: &AppState) -> UITree<Msg> {
    let error = state.sign_in_error.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Signing you in".to_string());
        if let Some(message) = error {
            c.with(ui::alert(&message));
        } else {
            c.text("Completing sign-in. This page will move on shortly.");
        }
    })
}

/// Run a module screen behind the shared guard: session first, then the screen's access rule.
/// The server still enforces both. These checks only keep the UI honest.
fn guarded(
    state: &AppState,
    nav: &[NavLink],
    access: Access,
    params: &Params,
    view: &dyn Fn(&Params) -> UITree<Msg>,
) -> UITree<Msg> {
    let header = state.header_text;
    match session_for(state) {
        None => sign_in_prompt(state),
        Some(s) if !access.allows(&s) => not_allowed_view(header, &s, nav, access),
        Some(s) => shell(header, Some(&s), nav, view(params)),
    }
}

/// Current time in whole seconds since the Unix epoch. Used only for the local expiry check.
pub fn now_unix() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Handle one message. Returns the path the app should now show, if it should move.
pub fn apply(state: &AppState, modules: &[Box<dyn Module>], msg: Msg) -> Option<String> {
    match msg {
        Msg::TokenDraft(text) => {
            state.token_draft.set(text);
            None
        }
        Msg::SignIn if !DEV_SIGN_IN => None,
        Msg::SignIn => {
            let draft = state.token_draft.get();
            match Session::from_token(&draft) {
                Ok(session) => {
                    state.session.sign_in(session);
                    state.token_draft.set(String::new());
                    state.sign_in_error.set(None);
                    Some("/gl".to_string())
                }
                Err(_) => {
                    // The reason is deliberately generic: a token is never echoed back.
                    state
                        .sign_in_error
                        .set(Some("That does not look like a valid token.".into()));
                    None
                }
            }
        }
        Msg::OidcSignIn => {
            let Some(SignInMode::Oidc(endpoints)) = state.sign_in_mode.get() else {
                return None;
            };
            #[cfg(target_arch = "wasm32")]
            if let Err(error) = oidc::browser::start_login(&endpoints, state.oidc_client_id) {
                state.sign_in_error.set(Some(error.user_message()));
            }
            #[cfg(not(target_arch = "wasm32"))]
            let _ = endpoints;
            None
        }
        Msg::AdminWatchStart => {
            start_admin_watch(state);
            None
        }
        Msg::AdminWatchStop => {
            stop_admin_watch(state);
            None
        }
        Msg::SignOut => {
            stop_admin_watch(state);
            state.session.sign_out();
            Some("/signin".to_string())
        }
        Msg::Navigate(path) => Some(path),
        Msg::Module(payload) => {
            for module in modules {
                match module.update(state, payload.as_ref()) {
                    Update::Ignored => continue,
                    Update::Stay => return None,
                    Update::Go(path) => return Some(path.to_string()),
                }
            }
            None
        }
    }
}

/// Start reading the admin event stream. Only a browser build reads it. A new start supersedes any
/// reader already running.
pub fn start_admin_watch(state: &AppState) {
    let generation = state.watch_generation.get() + 1;
    state.watch_generation.set(generation);
    state.watching.set(true);
    state.event_error.set(None);
    #[cfg(target_arch = "wasm32")]
    if let Some(session) = state.session.current() {
        let token = session.token().to_string();
        let reader_state = state.clone();
        crate::api::spawn(async move { run_admin_watch(reader_state, generation, token).await });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = generation;
}

/// Stop reading the admin event stream. The reader stops at its next chunk.
pub fn stop_admin_watch(state: &AppState) {
    let generation = state.watch_generation.get() + 1;
    state.watch_generation.set(generation);
    state.watching.set(false);
}

#[cfg(target_arch = "wasm32")]
async fn run_admin_watch(state: AppState, generation: u64, token: String) {
    let still_current = state.clone();
    let collect = state.clone();
    let result = events::browser::watch(
        crate::config::API_BASE,
        &token,
        move || still_current.watch_generation.get() == generation,
        move |batch| {
            let mut log = collect.admin_events.get();
            for event in batch {
                log.push(event);
            }
            collect.admin_events.set(log);
            collect.redraw();
        },
    )
    .await;
    if let Err(status) = result {
        if status == 401 {
            state.session.sign_out();
        }
        state.event_error.set(Some(match status {
            401 => "Your session has ended. Sign in again.".into(),
            403 => "Your role does not allow the event stream.".into(),
            _ => "The event stream could not be read.".into(),
        }));
    }
    if state.watch_generation.get() == generation {
        state.watching.set(false);
    }
    state.redraw();
}

/// The admin event view body (M5). The stream is cross-tenant, and the screen says so.
fn admin_events_body(state: &AppState) -> UITree<Msg> {
    let log = state.admin_events.get();
    let watching = state.watching.get();
    let error = state.event_error.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Event stream".to_string());
        c.with(ui::alert(events::CROSS_TENANT_NOTICE));
        if watching {
            c.button("Stop watching").on_click(Msg::AdminWatchStop);
        } else {
            c.button("Start watching").on_click(Msg::AdminWatchStart);
        }
        if let Some(message) = error {
            c.with(ui::alert(&message));
        }
        if log.is_empty() {
            c.text("No events yet. Press Start watching to follow the stream.");
        } else {
            // One block per event, so each reads on its own line. The payload keeps its line
            // breaks (`.event` in styles/app.css).
            for event in log.newest_first() {
                c.with(UITree::container(|e: &mut ContainerBuilder<Msg>| {
                    e.text(format!("{} · {}", event.at, event.subject));
                    e.text(event.payload.clone());
                }))
                .class("event");
            }
        }
    })
}

/// The admin event route: signed in, and the `admin` role.
fn events_route(state: &AppState, nav: &[NavLink]) -> UITree<Msg> {
    let header = state.header_text;
    let access = Access::Roles(&["admin"]);
    match session_for(state) {
        None => sign_in_prompt(state),
        Some(s) if !access.allows(&s) => not_allowed_view(header, &s, nav, access),
        Some(s) => shell(header, Some(&s), nav, admin_events_body(state)),
    }
}

/// The route patterns the modules mount, kept for the run so a screen can ask whether a path is
/// served (kit K10). Set when the route table is built.
#[derive(Default)]
pub struct MountedRoutes {
    patterns: RefCell<Vec<&'static str>>,
}

impl MountedRoutes {
    /// The mounted patterns, in table order.
    pub fn patterns(&self) -> Vec<&'static str> {
        self.patterns.borrow().clone()
    }
}

/// Build the route table: the core screens, then every module's screens, then not-found.
pub fn route_table(
    state: AppState,
    modules: &[Box<dyn Module>],
) -> Result<RouteTable<Msg>, String> {
    let nav: Rc<Vec<NavLink>> = Rc::new(modules.iter().flat_map(|m| m.nav()).collect());
    *state.module_state::<MountedRoutes>().patterns.borrow_mut() =
        mounted_patterns(&state, modules);

    let root_state = state.clone();
    let root_nav = nav.clone();
    let signin_state = state.clone();
    let diagnostics_state = state.clone();
    let diagnostics_nav = nav.clone();

    let mut table = RouteTable::new()
        .route("/", move |_| match root_state.session.current() {
            Some(s) => shell(
                root_state.header_text,
                Some(&s),
                &root_nav,
                UITree::container(|c: &mut ContainerBuilder<Msg>| {
                    c.text("Choose a screen above.");
                }),
            ),
            None => sign_in_view(
                root_state.header_text,
                "",
                None,
                root_state.oidc_available(),
            ),
        })?
        .route("/diagnostics", move |_| {
            match session_for(&diagnostics_state) {
                None => sign_in_prompt(&diagnostics_state),
                Some(s) => shell(
                    diagnostics_state.header_text,
                    Some(&s),
                    &diagnostics_nav,
                    diagnostics_body(&diagnostics_state),
                ),
            }
        })?
        .route("/signin", move |_| {
            let draft = signin_state.token_draft.get();
            let error = signin_state.sign_in_error.get();
            sign_in_view(
                signin_state.header_text,
                &draft,
                error.as_deref(),
                signin_state.oidc_available(),
            )
        })?;
    let callback_state = state.clone();
    table = table.route(oidc::CALLBACK_PATH, move |_| callback_view(&callback_state))?;
    let events_state = state.clone();
    let events_nav = nav.clone();
    table = table.route(events::VIEW_PATH, move |_| {
        events_route(&events_state, &events_nav)
    })?;

    for module in modules {
        for screen in module.screens(&state) {
            let st = state.clone();
            let nav = nav.clone();
            let Screen {
                pattern,
                access,
                view,
            } = screen;
            table = table.route(pattern, move |params| {
                guarded(&st, &nav, access, params, &*view)
            })?;
        }
    }

    Ok(table.fallback(not_found_view))
}

/// Every route pattern the modules mount, in table order, without the core's own screens. A link
/// helper (kit K10) uses this to tell whether a path is served before it draws a link to it.
pub fn mounted_patterns(state: &AppState, modules: &[Box<dyn Module>]) -> Vec<&'static str> {
    modules
        .iter()
        .flat_map(|m| m.screens(state))
        .map(|screen| screen.pattern)
        .collect()
}

/// Whether `path` matches one of `patterns`. A segment written `:name` matches any one non-empty
/// segment; every other segment must match exactly. Query strings and trailing slashes are
/// ignored, so `/gl/accounts/1/` matches `/gl/accounts/:id`.
pub fn is_mounted(patterns: &[&str], path: &str) -> bool {
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    patterns.iter().any(|pattern| {
        let want: Vec<&str> = pattern.trim_matches('/').split('/').collect();
        let want_is_root = pattern.trim_matches('/').is_empty();
        let got_is_root = path.trim_matches('/').is_empty();
        if want_is_root || got_is_root {
            return want_is_root && got_is_root;
        }
        want.len() == segments.len()
            && want.iter().zip(&segments).all(|(w, g)| {
                if let Some(_name) = w.strip_prefix(':') {
                    !g.is_empty()
                } else {
                    w == g
                }
            })
    })
}

/// Build and mount the app into the page with the given modules. Called once from the wasm entry
/// point.
#[cfg(target_arch = "wasm32")]
pub fn mount(modules: Vec<Box<dyn Module>>, state: AppState) -> Result<(), wasm_bindgen::JsValue> {
    use tpt_appfront::core::Router;
    use wasm_bindgen::JsValue;

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("no document"))?;
    let body = document
        .body()
        .ok_or_else(|| JsValue::from_str("no body"))?;
    let container = document.create_element("div")?;
    body.append_child(&container)?;

    document.set_title(state.app_name);
    let table = route_table(state.clone(), &modules).map_err(|e| JsValue::from_str(&e))?;
    let path = window.location().pathname().unwrap_or_else(|_| "/".into());
    let router = Router::new(table, &path);

    let modules = Rc::new(modules);
    let dispatch_state = state.clone();
    let dispatch_router = router.clone();
    let dispatch: Rc<dyn Fn(Msg)> = Rc::new(move |msg| {
        let moved_to = apply(&dispatch_state, modules.as_slice(), msg);
        let target = moved_to.unwrap_or_else(|| dispatch_router.current_path());
        dispatch_router.navigate(&target);
    });

    let redraw_dispatch = dispatch.clone();
    let redraw_router = router.clone();
    state.set_redraw(Rc::new(move || {
        redraw_dispatch(Msg::Navigate(redraw_router.current_path()));
    }));
    let boot_state = state.clone();
    let boot_dispatch = dispatch.clone();
    crate::api::spawn(async move { boot_sign_in(boot_state, boot_dispatch, path).await });
    tpt_appfront::dom::mount_router(&container, &router, dispatch)?;
    Ok(())
}

/// Read the server's sign-in mode, then finish an OIDC login if this page is the callback (M2).
/// Runs in the background after mount. Either way the page is asked to render again, so the
/// sign-in screen picks up the mode.
#[cfg(target_arch = "wasm32")]
async fn boot_sign_in(state: AppState, dispatch: Rc<dyn Fn(Msg)>, path: String) {
    use crate::api::{ApiClient, ApiError, DefaultTransport, Method};

    let loaded: Result<SignInMode, ApiError> = ApiClient::<DefaultTransport>::default_client()
        .call(Method::Get, "/auth/config", None, None)
        .await
        .and_then(|body| oidc::parse_auth_config(&body).map_err(ApiError::Decode));
    if let Ok(mode) = loaded {
        state.sign_in_mode.set(Some(mode));
    }

    if path != oidc::CALLBACK_PATH {
        dispatch(Msg::Navigate(path));
        return;
    }
    let mode = state.sign_in_mode.get();
    let result = match mode {
        Some(SignInMode::Oidc(endpoints)) => {
            oidc::browser::finish_login(&endpoints, state.oidc_client_id).await
        }
        _ => Err(oidc::LoginError::NotConfigured(
            "this server does not use a sign-in provider".into(),
        )),
    };
    match result {
        Ok(session) => {
            state.session.sign_in(session);
            state.sign_in_error.set(None);
            dispatch(Msg::Navigate("/gl".into()));
        }
        Err(error) => {
            state.sign_in_error.set(Some(error.user_message()));
            dispatch(Msg::Navigate("/signin".into()));
        }
    }
}

#[cfg(test)]
mod route_tests {
    use super::is_mounted;

    const PATTERNS: &[&str] = &["/gl", "/gl/accounts/:id", "/gl/journal/new"];

    #[test]
    fn exact_patterns_match() {
        assert!(is_mounted(PATTERNS, "/gl"));
        assert!(is_mounted(PATTERNS, "/gl/journal/new"));
    }

    #[test]
    fn parameter_segments_match_any_non_empty_value() {
        assert!(is_mounted(PATTERNS, "/gl/accounts/42"));
        assert!(!is_mounted(PATTERNS, "/gl/accounts/"));
        assert!(!is_mounted(PATTERNS, "/gl/accounts/42/extra"));
    }

    #[test]
    fn query_strings_and_trailing_slashes_are_ignored() {
        assert!(is_mounted(PATTERNS, "/gl/accounts/42/?x=1"));
        assert!(is_mounted(PATTERNS, "/gl/journal/new#top"));
    }

    #[test]
    fn unknown_paths_are_not_mounted() {
        assert!(!is_mounted(PATTERNS, "/gl/journal"));
        assert!(!is_mounted(PATTERNS, "/ar"));
        assert!(!is_mounted(&[], "/gl"));
    }

    #[test]
    fn root_only_matches_root() {
        assert!(is_mounted(&["/"], "/"));
        assert!(!is_mounted(&["/"], "/gl"));
        assert!(!is_mounted(PATTERNS, "/"));
    }
}

#[cfg(test)]
mod oidc_offer_tests {
    use super::*;
    use crate::auth::oidc::Endpoints;

    fn oidc_mode() -> SignInMode {
        SignInMode::Oidc(Endpoints {
            issuer: None,
            authorization_endpoint: "https://id.example.com/authorize".into(),
            token_endpoint: Some("https://id.example.com/token".into()),
        })
    }

    #[test]
    fn the_provider_sign_in_needs_an_oidc_server_and_a_client_id() {
        let state = AppState::new().with_oidc_client_id("client-1");
        assert!(!state.oidc_available(), "mode not loaded yet");

        state.sign_in_mode.set(Some(oidc_mode()));
        assert!(state.oidc_available());

        state.sign_in_mode.set(Some(SignInMode::Token));
        assert!(
            !state.oidc_available(),
            "a token-mode server offers no provider"
        );

        let no_client = AppState::new();
        no_client.sign_in_mode.set(Some(oidc_mode()));
        assert!(
            !no_client.oidc_available(),
            "a build without a client id cannot start one"
        );
    }
}
