# Write a module

A module is a domain feature: its nav links, its screens, and the messages those screens send.
The core shell applies the session and role guards, so a module only says which roles a screen
needs. A module can live in its own repository and needs no edits to the core.

Written for: developers adding a domain (for example `ar` or `inv`) to a build of this app.

## What a module provides

Implement `tpt_app_erp_core::app::Module`:

| Method | Purpose |
|--------|---------|
| `id()` | A stable id, unique in the build. Used in diagnostics. |
| `nav()` | Header links. Each is shown only when its `Access` allows the signed-in role. |
| `screens(&AppState)` | The routes. Called once when the route table is built. |
| `update(&AppState, &dyn Any)` | Handles the module's own messages. Return `Update::Ignored` for anything else. |

A screen is `Screen::new(pattern, access, view)`. The pattern uses `:name` for a parameter
(`/gl/accounts/:id`). `Access::SignedIn` needs any valid session; `Access::Roles(&[...])` needs one
of the listed roles. The guard runs before the view: a screen the role cannot use shows
"Not allowed" and never runs the view.

## Keep state in `AppState`, not in the module

`modules()` builds a new module value for each route and each message. Anything held in the
module struct is lost. Keep a module's state with `AppState::module_state::<T>()`:

```rust
#[derive(Default)]
pub struct ArState { /* signals, loaded slots, drafts */ }

let ar = state.module_state::<ArState>(); // the same Rc<ArState> for the whole run
```

`module_state` creates the value on first use and returns the same one afterwards. Values are
`tpt_appfront` `Signal`s, so a change re-renders the screens that read them.

## Messages

Define one enum for your module's messages. Send it as `Msg::Module(Rc::new(...))` and handle it in
`update` by downcasting:

```rust
fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
    let Some(message) = payload.downcast_ref::<ArMsg>() else {
        return Update::Ignored;
    };
    // apply `message` to the module state, then:
    Update::Stay // or Update::Go("/ar/invoices")
}
```

The shell carries your message without reading it. Only your module ever looks inside.

## Calling the server

Use the session-aware client, never `fetch` directly:

- `ApiClient::new(config::API_BASE, state.transport.clone())`
- `client.call_session(&state.session, now_unix(), Method::Get, "/ar/invoices", None)`

`call_session` takes the bearer from the session, refuses to send an expired session, and signs out
on a 401. Failures map onto `ApiError` (see `api::error`), and their text is the fixed
`user_message()`. Run the future with `api::spawn`: the browser spawns it, and host tests run it to
completion. Record a failure with `api::diagnostics::record_failure` so it appears on the
diagnostics screen.

Show the server's answer. Do not compute totals or balances in the client; refresh from the server
after a write (spec 5.4).

## Each screen covers its states

Every screen needs a loading state, an empty state where the list can be empty, an error state
with the `user_message()`, and a forbidden case when the role is limited. The GL screens in
`crates/tpt-app-erp-gl/src/views.rs` are the reference.

## Test a module without a browser

Build the real route table with a fake server, as `tests/gl_screens.rs` does:

- `AppState::new().with_transport(Rc::new(fake))` puts a fake server behind every request.
- `route_table(state.clone()).resolve("/ar/invoices")` renders a screen.
- `tpt_appfront::test::assert_accessible(&ui)` runs the accessibility lint.
- `apply(&state, Msg::Module(Rc::new(ArMsg::...)))` sends a message.

`tests/modules.rs` shows a module written outside the core, with its own role-gated screen and
message.

## Add it to a build

1. Put the module crate in the workspace or depend on it. It depends on `tpt-app-erp-core` only.
2. Add its id and constructor in `src/app.rs` (`module_for`), so `build.rs` and the build agree.
3. Add the id to `enabled_modules` in `tpt-app-erp.toml`, and any nav labels to `[nav_labels]`.
4. Run `cargo test --workspace`, `cargo clippy -- -D warnings`, and `trunk build --release`.

See [customise with config](customise-with-config.md) for the config keys.

## Rules a module must keep

- Depend on `tpt-app-erp-core` only, never on another module or on the server's crates.
- Money is `rust_decimal::Decimal` and never a float. Use `core::money` for parsing and display.
- Never put a token in a URL, a log line, or local storage.
- No new licence that is Apache-only (see `deny.toml`). Run `cargo deny check`.
- Do not build a screen before its server routes exist (`docs/domains/README.md`).
