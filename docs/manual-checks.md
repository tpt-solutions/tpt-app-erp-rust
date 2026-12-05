# Recorded checks

Written for: the maintainers, to see which checks were run by hand and what they showed.

A TODO item is ticked only when its acceptance check passes in CI or in an entry here. Each entry
names the machine, the commands and the result. An entry is not a substitute for the CI run.

## 2026-12-05, Windows 11, Rust 1.97.0 (rust-toolchain.toml)

Commit: none. The repository has no commits yet, so these results are for the working tree.

| Check | Command | Result |
|-------|---------|--------|
| Formatting | `cargo fmt --all -- --check` | pass |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| Tests | `cargo test --workspace --all-targets` | pass: 34 core unit tests, 4 docs checks, and the screen and module tests |
| Docs check | `cargo test --test docs` | pass: 25 domain docs, template headings, links, kit ids, ask ids |
| Licences, bans, sources, advisories | `cargo deny check` | pass |
| Advisories | `cargo audit` | exit 0, 69 crates scanned, 1617 advisories loaded |
| Release bundle | `trunk build --release` | pass: 226,968 bytes raw, 98,077 bytes gzip -9 |
| Size gate, pass case | `bash scripts/wasm-size.sh dist` | PASS at baseline 98,077 (limit 107,884) |
| Size gate, fail case | `bash scripts/wasm-size.sh <dir with a 300 KB random .wasm>` | FAIL, exit 1 |
| SBOM | `just sbom` | pass: three CycloneDX files in `sbom/`; a second run is idempotent |
| CSP generation | `bash scripts/csp-header.sh dist` | prints a policy with the loader's sha256 hash |
| Bundle contents | grep of `dist/*_bg.wasm` for `TPT_`, secret and key markers, and URLs | no matches |

Findings from these checks:

- `cargo deny check --all-features` is not a valid command in cargo-deny. The CI deny job passed
  `--all-features` as an argument, so it would have failed on every run. The flag is removed. The
  all-features graph is set in `deny.toml` under `[graph]`, and `cargo deny check` covers it.
- Trunk's inline module loader is not allowed by the spec's CSP (`default-src 'self'; connect-src
  'self'`). The policy in `scripts/csp-header.sh` adds the loader's hash and `'wasm-unsafe-eval'`.
  See `docs/deploy.md`. Not yet tested in a browser.

## 2026-12-05, build-time config

| Check | Command | Result |
|-------|---------|--------|
| Config tests | `cargo test --test config` | pass: enabled modules in order, nav labels from config, names reach the state |
| Unknown module | `enabled_modules = ["nope"]`, then `cargo build` | build fails: `unknown module nope`; file restored |
| Empty header | `header_text = ""`, then `cargo build` | build fails: `must not be empty`; file restored |
| Wasm type-check | `cargo check --target wasm32-unknown-unknown` and clippy with `-D warnings` | pass |
| Release bundle | `trunk build --release`, `scripts/wasm-size.sh dist` | 98,713 bytes gzip -9, +0.65% over baseline, PASS |
| Bundle contents | grep for config names, secrets and URLs | no matches |

Not checked: the page title and header in a browser.

## 2026-12-05, dev server (trunk serve, port 8099)

| Check | Result |
|-------|--------|
| `index.html` served with the page title and the CSP comment | pass |
| Wasm bundle served as `application/wasm` | pass |
| `/api/...` forwarded through the dev proxy | pass: a 401 `missing bearer token` came back, so the proxy works |

Not checked: the page itself in a browser. No browser tool was available, so the CSP and the sign-in screen have not run.

Not run here: the GitHub Actions workflow (`.github/workflows/ci.yml`). Its YAML parses. Its jobs,
the tagged release and the nginx example have not run anywhere yet.
