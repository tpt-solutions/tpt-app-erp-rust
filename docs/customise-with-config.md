# Customise a build with config

This build's settings live in `tpt-app-erp.toml` at the repository root. `build.rs` reads them at
build time and generates the constants in `src/config.rs`. A change takes effect on the next build.
Nothing here is secret: every value ends up in the public bundle.

Written for: an operator or developer who wants to rename the app, change the header, or choose
which modules a build ships.

## The keys

```toml
app_name = "TPT ERP"          # the browser tab title
header_text = "TPT ERP"       # the heading on every screen
enabled_modules = ["gl"]      # modules compiled into this build, in nav order

[nav_labels]                  # header link text, keyed by route path
"/gl" = "Chart of accounts"
"/gl/journal/new" = "Post journal entry"
```

- `enabled_modules` takes module ids. Known ids are listed in the file's comment. An unknown id
  fails the build, so a typo cannot ship a build without its screens.
- `[nav_labels]` keys are route paths. A path that no enabled module links to is ignored.
- Values must be valid strings. A bad value fails the build with a message naming the key.

## Choose the modules

Put the module ids in `enabled_modules`, in the order you want them in the header. A module that
is not listed is left out of the route table and the header, so its screens and links do not
appear.

Optional modules also have a cargo feature, and their code is compiled only when that feature is
on. `gl` is always compiled in. The others are `rates` and `wms`:

```sh
trunk build --release --features rates,wms   # or set TRUNK_BUILD_FEATURES=rates,wms
```

A build that lists a module without its feature fails with a message that names the feature. A
build without the features keeps the bundle small, so add a feature only for a build that ships
its module.

Adding a module with a new id also needs its constructor in `src/app.rs` (`module_for`). See
[write a module](write-a-module.md).

## Point the app at a server

The API base URL is set at build time with the environment variable `TPT_API_URL`:

- Unset: `/api`, a same-origin path. The dev server and the production reverse proxy forward it to
  `erp-server` (see [deploy](deploy.md)). This is the right choice for almost every build.
- Set to another origin: the browser then makes cross-origin calls, which `erp-server` does not
  allow yet (spec A1). Do not set it unless CORS is enabled on the server.

No token or client secret belongs in config or in the environment of a build.

## Check the result

After a change to `tpt-app-erp.toml`:

1. `cargo test --workspace` runs `tests/config.rs`. It checks the enabled modules, their order, and
   the nav labels.
2. `trunk build --release` produces the bundle.
3. `scripts/wasm-size.sh` checks the bundle size against the baseline. Adding a module grows the
   bundle; see the baseline comment for the reason and the limit.

## What not to put here

- Secrets, tokens, client secrets, or private URLs.
- Tenant data. Tenants come from the token's `tenant` claim at sign-in, not from config.
- Feature flags for screens a role must not see. Roles are enforced by the server; config only
  decides what a build contains.
