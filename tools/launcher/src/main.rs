//! One-click local start for TPT ERP, the Windows counterpart of `scripts/start-local.ps1`.
//!
//! It builds and starts `erp-server` from the tpt-erp-rust checkout, starts the app's dev
//! server (trunk) with `tpt-app-erp.dev.toml` and every module's feature, mints a development
//! token signed with this run's secret, copies it to the clipboard and opens the app.
//! Ctrl+C in the console window (or closing it) stops both servers.
//!
//! Usage: `tpt-erp [--server <tpt-erp-rust checkout>] [--repo <tpt-app-erp checkout>]
//!                 [--roles <comma list>] [--no-browser]`
//! By default the repo is the folder this exe is in, and the server is `../tpt-erp-rust`.

use sha2::{Digest, Sha256};
use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Every domain module's feature, the same list as `just serve-all` and the PowerShell launcher.
const FEATURES: &str = "rates,wms,inv,oms,pos,tms,ar,ap,proc,mes,qms,cmms,crm,subs,fa,psa,fsm,con,re,rent,brew,scrap,aqua,marina,nurs";
const DEFAULT_ROLES: &str = "admin,accountant,project_manager,foreman,accounts,dockmaster";
const SERVER_PORT: u16 = 3000;
const APP_PORT: u16 = 8080;

type Result<T> = std::result::Result<T, String>;

struct Options {
    server: Option<PathBuf>,
    repo: Option<PathBuf>,
    roles: String,
    open_browser: bool,
}

/// Stops the children when dropped, so an early error does not leave servers running.
struct Running(Vec<(&'static str, Child)>);

impl Drop for Running {
    fn drop(&mut self) {
        for (_, child) in self.0.iter_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        println!("==> Stopped.");
    }
}

fn main() {
    if let Err(message) = run() {
        eprintln!("\nERROR: {message}");
        eprintln!("\nPress Enter to close this window.");
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        process::exit(1);
    }
}

fn run() -> Result<()> {
    let options = parse_args(env::args().skip(1).collect())?;
    let repo = match options.repo {
        Some(path) => path,
        None => exe_dir()?,
    };
    let repo = canonical(&repo)?;
    if !repo.join("tpt-app-erp.dev.toml").is_file() {
        return Err(format!(
            "{} is not the tpt-app-erp checkout (no tpt-app-erp.dev.toml). Pass --repo.",
            repo.display()
        ));
    }
    let server_dir = match options.server {
        Some(path) => path,
        None => repo.join("..").join("tpt-erp-rust"),
    };
    if !server_dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "No tpt-erp-rust checkout at {}. Clone it next to this repository, or pass --server.",
            server_dir.display()
        ));
    }
    let server_dir = canonical(&server_dir)?;
    validate_roles(&options.roles)?;

    for port in [SERVER_PORT, APP_PORT] {
        if port_in_use(port) {
            return Err(format!(
                "Port {port} is already in use. Stop the program using it, then start again."
            ));
        }
    }

    let logs = repo.join("logs");
    fs::create_dir_all(&logs).map_err(|e| format!("cannot create {}: {e}", logs.display()))?;

    let mut running = Running(Vec::new());

    // 1. The server: build it, then run it with a fresh secret.
    println!("==> Building erp-server (the first build can take a few minutes)");
    let build_log = log_file(&logs, "server-build.log")?;
    let status = Command::new("cargo")
        .args(["build", "-p", "erp-server"])
        .current_dir(&server_dir)
        .stdout(build_log.try_clone().map_err(io_err)?)
        .stderr(build_log)
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cargo build failed. See {}.",
            logs.join("server-build.log").display()
        ));
    }

    let secret = random_hex(32)?;

    println!("==> Starting erp-server on 127.0.0.1:{SERVER_PORT}");
    let server_exe = server_dir
        .join("target")
        .join("debug")
        .join(exe_name("erp-server"));
    let server = Command::new(&server_exe)
        .current_dir(&server_dir)
        .env("TPT_JWT_SECRET", &secret)
        .env("TPT_BIND", format!("127.0.0.1:{SERVER_PORT}"))
        .stdin(Stdio::null())
        .stdout(log_file(&logs, "server.log")?)
        .stderr(log_file(&logs, "server-error.log")?)
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", server_exe.display()))?;
    running.0.push(("erp-server", server));
    wait_until(60, "erp-server to answer /health", || {
        http_status(SERVER_PORT, "/health", None) == Ok(200)
    })?;

    // 2. The app: trunk dev server with the every-module config and the /api proxy.
    let trunk = find_trunk().ok_or("trunk is not installed. Run: cargo install trunk")?;
    println!("==> Starting the app dev server on http://127.0.0.1:{APP_PORT} (the first build can take a few minutes)");
    let app = Command::new(&trunk)
        .args(["serve", "--features", FEATURES])
        .current_dir(&repo)
        .env("TPT_APP_ERP_CONFIG", "tpt-app-erp.dev.toml")
        .stdin(Stdio::null())
        .stdout(log_file(&logs, "app.log")?)
        .stderr(log_file(&logs, "app-error.log")?)
        .spawn()
        .map_err(|e| format!("cannot start trunk at {}: {e}", trunk.display()))?;
    running.0.push(("trunk", app));
    wait_until(600, "the app to answer on port 8080", || {
        http_status(APP_PORT, "/", None) == Ok(200)
    })?;

    // 3. A development token, signed with this run's secret (HS256, as erp-server checks it).
    let token = make_token(&secret, &options.roles)?;

    // Check the token against the running server through the proxy before handing it out.
    match http_status(APP_PORT, "/api/gl/accounts", Some(&token)) {
        Ok(200) => {}
        Ok(code) => {
            return Err(format!(
                "The token was refused by the server (HTTP {code})."
            ))
        }
        Err(e) => return Err(format!("The token check could not reach the app: {e}")),
    }

    let copied = copy_to_clipboard(&token);
    let app_url = format!("http://127.0.0.1:{APP_PORT}/");
    println!();
    println!("TPT ERP is running.");
    println!("  App:     {app_url}");
    println!("  Server:  http://127.0.0.1:{SERVER_PORT}");
    println!("  Logs:    {}", logs.display());
    println!("  Roles:   {}", options.roles);
    println!(
        "  Sign in: paste the token (it is {}):",
        if copied {
            "copied to the clipboard"
        } else {
            "NOT copied; copy it from below"
        }
    );
    println!();
    println!("{token}");
    println!();
    println!("Press Ctrl+C in this window to stop both servers.");

    if options.open_browser {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", &app_url])
            .spawn();
    }

    // Keep running until one of the servers stops.
    loop {
        for (name, child) in running.0.iter_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                println!(
                    "==> {name} stopped ({status}). See the logs in {}.",
                    logs.display()
                );
                return Ok(());
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn parse_args(args: Vec<String>) -> Result<Options> {
    let mut options = Options {
        server: None,
        repo: None,
        roles: DEFAULT_ROLES.to_string(),
        open_browser: true,
    };
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--server" => options.server = Some(PathBuf::from(next_value(&mut iter, "--server")?)),
            "--repo" => options.repo = Some(PathBuf::from(next_value(&mut iter, "--repo")?)),
            "--roles" => options.roles = next_value(&mut iter, "--roles")?,
            "--no-browser" => options.open_browser = false,
            "-h" | "--help" => {
                println!("Usage: tpt-erp [--server <path>] [--repo <path>] [--roles <list>] [--no-browser]");
                process::exit(0);
            }
            other => return Err(format!("Unknown option '{other}'. Try --help.")),
        }
    }
    Ok(options)
}

fn next_value(iter: &mut impl Iterator<Item = String>, flag: &str) -> Result<String> {
    iter.next().ok_or_else(|| format!("{flag} needs a value"))
}

/// Roles go into the token's JSON unescaped, so only plain role names are allowed.
fn validate_roles(roles: &str) -> Result<()> {
    let ok = roles.split(',').all(|role| {
        let role = role.trim();
        !role.is_empty() && role.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    if ok {
        Ok(())
    } else {
        Err(format!(
            "Roles must be comma-separated names like admin,accounts. Got '{roles}'."
        ))
    }
}

fn exe_dir() -> Result<PathBuf> {
    let exe = env::current_exe().map_err(|e| format!("cannot find this exe: {e}"))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot find this exe's folder".to_string())
}

fn canonical(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path)
        .map(|p| strip_verbatim(&p))
        .map_err(|e| format!("cannot open {}: {e}", path.display()))
}

/// `canonicalize` returns `\\?\C:\...` on Windows; plain paths read better and work everywhere here.
fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path.to_path_buf(),
    }
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn find_trunk() -> Option<PathBuf> {
    let probe = Command::new("trunk")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if matches!(probe, Ok(status) if status.success()) {
        return Some(PathBuf::from("trunk"));
    }
    let home = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME"))?;
    let candidate = PathBuf::from(home)
        .join(".cargo")
        .join("bin")
        .join(exe_name("trunk"));
    candidate.is_file().then_some(candidate)
}

fn log_file(logs: &Path, name: &str) -> Result<File> {
    File::create(logs.join(name))
        .map_err(|e| format!("cannot write {}: {e}", logs.join(name).display()))
}

fn io_err(e: io::Error) -> String {
    e.to_string()
}

fn port_in_use(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
        || TcpListener::bind(addr).is_err()
}

fn wait_until(seconds: u64, what: &str, mut check: impl FnMut() -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        if check() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err(format!("Timed out waiting for {what}."))
}

/// Minimal HTTP/1.1 GET on 127.0.0.1; returns the status code only.
fn http_status(port: u16, path: &str, bearer: Option<&str>) -> Result<u16> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(io_err)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(io_err)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(io_err)?;
    let auth = bearer
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}Connection: close\r\n\r\n"
    )
    .map_err(io_err)?;
    let mut status_line = String::new();
    BufReader::new(stream)
        .read_line(&mut status_line)
        .map_err(io_err)?;
    status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| format!("unexpected response: {}", status_line.trim()))
}

fn random_hex(len: usize) -> Result<String> {
    let mut bytes = vec![0u8; len];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("cannot read random bytes: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn make_token(secret: &str, roles: &str) -> Result<String> {
    let header = base64url(br#"{"alg":"HS256","typ":"JWT"}"#);
    let role_list = roles
        .split(',')
        .map(|role| format!("\"{}\"", role.trim()))
        .collect::<Vec<_>>()
        .join(",");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("the system clock is wrong: {e}"))?
        .as_secs();
    let exp = now + 8 * 3600;
    let payload = base64url(
        format!(r#"{{"sub":"local","tenant":"acme","roles":[{role_list}],"exp":{exp}}}"#)
            .as_bytes(),
    );
    let signing_input = format!("{header}.{payload}");
    let signature = base64url(&hmac_sha256(secret.as_bytes(), signing_input.as_bytes()));
    Ok(format!("{signing_input}.{signature}"))
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut key_block = [0u8; BLOCK];
    if key.len() > BLOCK {
        key_block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(key_block.map(|b| b ^ 0x36));
    inner.update(message);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(key_block.map(|b| b ^ 0x5c));
    outer.update(inner);
    outer.finalize().into()
}

/// Base64url without padding, the JWT encoding.
fn base64url(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(input.len() * 4 / 3 + 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 0x3f) as usize] as char);
        }
    }
    out
}

/// Puts the text on the clipboard with the Windows `clip` tool. Returns false if that failed.
fn copy_to_clipboard(text: &str) -> bool {
    let Ok(mut child) = Command::new("clip")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            return false;
        }
    }
    matches!(child.wait(), Ok(status) if status.success())
}
