//! OpenID Connect sign-in with PKCE (spec 6.2, milestone M2).
//!
//! The flow: the app reads `GET /auth/config` from erp-server. In `oidc` mode it sends the user to
//! the provider's authorization endpoint with a PKCE challenge and a `state` value. The provider
//! returns the browser to [`CALLBACK_PATH`] with `code` and `state`. The app checks `state`, then
//! exchanges the code and verifier at the token endpoint for an access token. The token is held in
//! memory like any other session (spec 6.4).
//!
//! The PKCE verifier and state must survive the redirect, so they are kept in `sessionStorage` for
//! the length of the round trip only. They are removed as soon as the callback is read, and they
//! are never the token.
//!
//! Everything above the `browser` section is plain logic and is tested on the host.

use super::pkce;
use super::Session;

/// The route the provider redirects to. Registered with the provider as the redirect URI.
pub const CALLBACK_PATH: &str = "/auth/callback";

/// The `sessionStorage` key for the pending login, between the redirect out and the return.
pub const PENDING_KEY: &str = "tpt-erp.pkce";

/// The scope asked of the provider. `openid` is required for OIDC; the app reads no claims beyond
/// the access token's `sub`, `tenant`, `roles` and `exp`.
pub const SCOPE: &str = "openid";

/// How this server wants the user to sign in, from `GET /auth/config`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignInMode {
    /// No provider. The user pastes a token (development sign-in).
    Token,
    /// Sign in through the provider at these endpoints.
    Oidc(Endpoints),
}

/// The provider endpoints the server published. The client id is not among them; it is build
/// configuration on the client (ask A5).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Endpoints {
    pub issuer: Option<String>,
    pub authorization_endpoint: String,
    pub token_endpoint: Option<String>,
}

/// Read the body of `GET /auth/config`.
pub fn parse_auth_config(body: &str) -> Result<SignInMode, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "the sign-in settings were not JSON".to_string())?;
    match value.get("mode").and_then(|m| m.as_str()) {
        Some("token") => Ok(SignInMode::Token),
        Some("oidc") => {
            let authorization_endpoint = value
                .get("authorization_endpoint")
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .ok_or("the server gave no authorization endpoint")?
                .to_string();
            let text = |key: &str| {
                value
                    .get(key)
                    .and_then(|v| v.as_str())
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
            };
            Ok(SignInMode::Oidc(Endpoints {
                issuer: text("issuer"),
                authorization_endpoint,
                token_endpoint: text("token_endpoint"),
            }))
        }
        _ => Err("the server named no known sign-in mode".to_string()),
    }
}

/// A login the app started and has not yet completed. Kept in `sessionStorage` across the redirect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub state: String,
    pub verifier: String,
}

impl Pending {
    /// `state.verifier`. Both parts are base64url, which has no `.`, so the first `.` splits them.
    pub fn encode(&self) -> String {
        format!("{}.{}", self.state, self.verifier)
    }

    pub fn decode(text: &str) -> Option<Self> {
        let (state, verifier) = text.split_once('.')?;
        if state.is_empty() || verifier.is_empty() {
            return None;
        }
        Some(Self {
            state: state.to_string(),
            verifier: verifier.to_string(),
        })
    }
}

/// The parts of the redirect back to the app that matter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callback {
    pub code: String,
    pub state: String,
}

/// Why a sign-in could not be completed. The messages are safe to show.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoginError {
    /// The provider sent back an error (for example the user cancelled). Carries its code only.
    Denied(String),
    /// The redirect had no `code` or no `state`.
    MissingCallback,
    /// No login was started in this browser tab, or it already completed.
    NoPendingLogin,
    /// The `state` in the redirect is not the one the app sent. The redirect is rejected.
    StateMismatch,
    /// The server's settings do not allow an OIDC sign-in from this build.
    NotConfigured(String),
    /// The token exchange failed or returned no usable token.
    TokenExchange(String),
}

impl LoginError {
    /// The message shown on the sign-in screen.
    pub fn user_message(&self) -> String {
        match self {
            LoginError::Denied(_) => "Sign-in was cancelled or refused. Try again.".into(),
            LoginError::MissingCallback => "The sign-in response was incomplete. Try again.".into(),
            LoginError::NoPendingLogin => "That sign-in link has expired. Start again.".into(),
            LoginError::StateMismatch => {
                "The sign-in response did not match this browser. Start again.".into()
            }
            LoginError::NotConfigured(reason) => format!("Sign-in is not set up: {reason}."),
            LoginError::TokenExchange(_) => "Could not complete sign-in. Try again.".into(),
        }
    }
}

/// Read `code` and `state` (or `error`) from a query string such as `?code=abc&state=xyz`.
pub fn read_callback(query: &str) -> Result<Callback, LoginError> {
    let params = parse_query(query);
    let get = |key: &str| {
        params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    if let Some(error) = get("error") {
        return Err(LoginError::Denied(error));
    }
    match (get("code"), get("state")) {
        (Some(code), Some(state)) => Ok(Callback { code, state }),
        _ => Err(LoginError::MissingCallback),
    }
}

/// Check the redirect against the login that was started. Returns the code and the verifier to
/// exchange. The `state` check is constant-time (spec 6.2, forged redirects are rejected).
pub fn verify(
    pending: Option<Pending>,
    callback: Callback,
) -> Result<(String, String), LoginError> {
    let pending = pending.ok_or(LoginError::NoPendingLogin)?;
    if !pkce::states_match(&pending.state, &callback.state) {
        return Err(LoginError::StateMismatch);
    }
    Ok((callback.code, pending.verifier))
}

/// The URL that starts the login, for a new pending login.
pub fn authorize_url(
    endpoints: &Endpoints,
    client_id: &str,
    redirect_uri: &str,
    pending: &Pending,
) -> String {
    pkce::authorize_url(
        &endpoints.authorization_endpoint,
        client_id,
        redirect_uri,
        SCOPE,
        &pending.state,
        &pkce::challenge_for(&pending.verifier),
    )
}

/// The form body for the token request (RFC 6749 section 4.1.3 with the PKCE verifier).
pub fn token_request_body(
    code: &str,
    verifier: &str,
    client_id: &str,
    redirect_uri: &str,
) -> String {
    [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("code_verifier", verifier),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
    ]
    .iter()
    .map(|(k, v)| format!("{k}={}", pkce::percent_encode(v)))
    .collect::<Vec<_>>()
    .join("&")
}

/// The access token from a token response. Never shown; the caller turns it into a session.
pub fn access_token(body: &str) -> Result<String, LoginError> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| LoginError::TokenExchange("token response was not JSON".into()))?;
    value
        .get("access_token")
        .and_then(|t| t.as_str())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .ok_or_else(|| LoginError::TokenExchange("no access_token in the response".into()))
}

/// Turn a token response into a session, checking the token's claims like any pasted token.
pub fn session_from_response(body: &str) -> Result<Session, LoginError> {
    let token = access_token(body)?;
    Session::from_token(&token)
        .map_err(|_| LoginError::TokenExchange("token claims were not usable".into()))
}

/// Parse `a=1&b=two%20words` into decoded pairs. A leading `?` is allowed.
fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .trim_start_matches('?')
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            other => out.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoints() -> Endpoints {
        Endpoints {
            issuer: Some("https://id.example.com".into()),
            authorization_endpoint: "https://id.example.com/authorize".into(),
            token_endpoint: Some("https://id.example.com/token".into()),
        }
    }

    fn pending() -> Pending {
        Pending {
            state: "state-abc".into(),
            verifier: "verifier-xyz".into(),
        }
    }

    #[test]
    fn config_token_mode_and_oidc_mode_parse() {
        assert_eq!(
            parse_auth_config(r#"{"mode":"token"}"#),
            Ok(SignInMode::Token)
        );
        let body = r#"{"mode":"oidc","issuer":"https://id.example.com",
            "authorization_endpoint":"https://id.example.com/authorize",
            "token_endpoint":"https://id.example.com/token"}"#;
        assert_eq!(parse_auth_config(body), Ok(SignInMode::Oidc(endpoints())));
    }

    #[test]
    fn config_oidc_without_an_authorization_endpoint_is_refused() {
        assert!(parse_auth_config(r#"{"mode":"oidc"}"#).is_err());
        assert!(parse_auth_config(r#"{"mode":"oidc","authorization_endpoint":""}"#).is_err());
        assert!(parse_auth_config(r#"{"mode":"saml"}"#).is_err());
        assert!(parse_auth_config("not json").is_err());
    }

    #[test]
    fn pending_round_trips_through_its_text_form() {
        let text = pending().encode();
        assert_eq!(Pending::decode(&text), Some(pending()));
        assert_eq!(Pending::decode("no-separator"), None);
        assert_eq!(Pending::decode(".verifier"), None);
        assert_eq!(Pending::decode("state."), None);
    }

    #[test]
    fn callback_reads_code_and_state_and_decodes_them() {
        let got = read_callback("?code=a%2Fb&state=s+1").unwrap();
        assert_eq!(
            got,
            Callback {
                code: "a/b".into(),
                state: "s 1".into()
            }
        );
    }

    #[test]
    fn callback_with_a_provider_error_is_denied() {
        assert_eq!(
            read_callback("?error=access_denied&state=s"),
            Err(LoginError::Denied("access_denied".into()))
        );
    }

    #[test]
    fn callback_missing_code_or_state_is_incomplete() {
        assert_eq!(read_callback("?code=c"), Err(LoginError::MissingCallback));
        assert_eq!(read_callback("?state=s"), Err(LoginError::MissingCallback));
        assert_eq!(read_callback(""), Err(LoginError::MissingCallback));
    }

    #[test]
    fn a_matching_state_returns_the_code_and_verifier() {
        let callback = Callback {
            code: "code-1".into(),
            state: "state-abc".into(),
        };
        assert_eq!(
            verify(Some(pending()), callback),
            Ok(("code-1".into(), "verifier-xyz".into()))
        );
    }

    #[test]
    fn a_forged_state_is_rejected() {
        let forged = Callback {
            code: "code-1".into(),
            state: "state-forged".into(),
        };
        assert_eq!(
            verify(Some(pending()), forged),
            Err(LoginError::StateMismatch)
        );
        let short = Callback {
            code: "code-1".into(),
            state: "x".into(),
        };
        assert_eq!(
            verify(Some(pending()), short),
            Err(LoginError::StateMismatch)
        );
    }

    #[test]
    fn a_callback_with_no_pending_login_is_rejected() {
        let callback = Callback {
            code: "c".into(),
            state: "state-abc".into(),
        };
        assert_eq!(verify(None, callback), Err(LoginError::NoPendingLogin));
    }

    #[test]
    fn authorize_url_carries_pkce_and_state() {
        let url = authorize_url(
            &endpoints(),
            "client-1",
            "https://app.example.com/auth/callback",
            &pending(),
        );
        assert!(url.starts_with("https://id.example.com/authorize?response_type=code"));
        assert!(url.contains("client_id=client-1"));
        assert!(url.contains("state=state-abc"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("redirect_uri=https%3A%2F%2Fapp.example.com%2Fauth%2Fcallback"));
    }

    #[test]
    fn token_request_body_is_form_encoded() {
        let body = token_request_body("c o/de", "ver", "client-1", "https://a/cb");
        assert!(body.starts_with("grant_type=authorization_code&code=c%20o%2Fde&code_verifier=ver"));
        assert!(body.contains("client_id=client-1"));
        assert!(body.contains("redirect_uri=https%3A%2F%2Fa%2Fcb"));
    }

    #[test]
    fn token_response_without_a_token_is_an_exchange_error() {
        assert!(matches!(
            access_token(r#"{"error":"x"}"#),
            Err(LoginError::TokenExchange(_))
        ));
        assert!(matches!(
            access_token(""),
            Err(LoginError::TokenExchange(_))
        ));
    }

    #[test]
    fn a_token_response_becomes_a_session_with_its_claims() {
        let token = "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ1MSIsInRlbmFudCI6InQxIiwicm9sZXMiOlsiYWNjb3VudGFudCJdfQ.sig";
        let body = format!(r#"{{"access_token":"{token}","token_type":"Bearer"}}"#);
        let session = session_from_response(&body).unwrap();
        assert_eq!(session.subject(), "u1");
        assert_eq!(session.tenant(), "t1");
    }

    #[test]
    fn every_login_error_has_a_message_without_detail() {
        let errors = [
            LoginError::Denied("secret-code".into()),
            LoginError::MissingCallback,
            LoginError::NoPendingLogin,
            LoginError::StateMismatch,
            LoginError::NotConfigured("no client id".into()),
            LoginError::TokenExchange("server said x".into()),
        ];
        for error in errors {
            let message = error.user_message();
            assert!(!message.is_empty());
            assert!(!message.contains("secret-code") && !message.contains("server said"));
        }
    }
}

/// The browser side: `sessionStorage`, the redirect, and the token request. Wasm only.
#[cfg(target_arch = "wasm32")]
pub mod browser {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestInit, Response};

    use super::*;

    /// The app's own URL for the callback, from the page origin.
    fn redirect_uri() -> Result<String, LoginError> {
        let window =
            web_sys::window().ok_or_else(|| LoginError::NotConfigured("no window".into()))?;
        let origin = window
            .location()
            .origin()
            .map_err(|_| LoginError::NotConfigured("no page origin".into()))?;
        Ok(format!("{origin}{CALLBACK_PATH}"))
    }

    fn session_storage() -> Option<web_sys::Storage> {
        web_sys::window()?.session_storage().ok().flatten()
    }

    /// Start a login: remember the pending state, then send the browser to the provider.
    pub fn start_login(endpoints: &Endpoints, client_id: &str) -> Result<(), LoginError> {
        if client_id.is_empty() {
            return Err(LoginError::NotConfigured(
                "this build has no client id".into(),
            ));
        }
        let pending = Pending {
            state: pkce::random_state()
                .map_err(|_| LoginError::NotConfigured("no randomness".into()))?,
            verifier: pkce::random_verifier()
                .map_err(|_| LoginError::NotConfigured("no randomness".into()))?
                .as_str()
                .to_string(),
        };
        let storage = session_storage()
            .ok_or_else(|| LoginError::NotConfigured("no session storage".into()))?;
        storage
            .set_item(PENDING_KEY, &pending.encode())
            .map_err(|_| LoginError::NotConfigured("session storage is full or blocked".into()))?;
        let url = authorize_url(endpoints, client_id, &redirect_uri()?, &pending);
        web_sys::window()
            .ok_or_else(|| LoginError::NotConfigured("no window".into()))?
            .location()
            .assign(&url)
            .map_err(|_| LoginError::NotConfigured("could not redirect".into()))
    }

    /// Complete a login on the callback page: check the redirect, exchange the code, and return
    /// the session. The pending login is removed whatever the outcome.
    pub async fn finish_login(
        endpoints: &Endpoints,
        client_id: &str,
    ) -> Result<Session, LoginError> {
        let window =
            web_sys::window().ok_or_else(|| LoginError::NotConfigured("no window".into()))?;
        let search = window.location().search().unwrap_or_default();
        let storage = session_storage();
        let pending = storage
            .as_ref()
            .and_then(|s| s.get_item(PENDING_KEY).ok().flatten())
            .and_then(|text| Pending::decode(&text));
        if let Some(storage) = &storage {
            let _ = storage.remove_item(PENDING_KEY);
        }
        let callback = read_callback(&search)?;
        let (code, verifier) = verify(pending, callback)?;
        let token_endpoint = endpoints.token_endpoint.as_deref().ok_or_else(|| {
            LoginError::NotConfigured("the server published no token endpoint".into())
        })?;
        let body = token_request_body(&code, &verifier, client_id, &redirect_uri()?);
        let text = post_form(token_endpoint, &body).await?;
        session_from_response(&text)
    }

    /// POST a form body. Cross-origin is possible here: the provider's token endpoint is on the
    /// provider's origin, which must allow this origin (standard for public PKCE clients).
    async fn post_form(url: &str, body: &str) -> Result<String, LoginError> {
        let exchange = |_: &JsValue| LoginError::TokenExchange("request failed".into());
        let window =
            web_sys::window().ok_or_else(|| LoginError::NotConfigured("no window".into()))?;
        let headers = Headers::new().map_err(|e| exchange(&e))?;
        headers
            .set("Accept", "application/json")
            .map_err(|e| exchange(&e))?;
        headers
            .set("Content-Type", "application/x-www-form-urlencoded")
            .map_err(|e| exchange(&e))?;
        let init = RequestInit::new();
        init.set_method("POST");
        init.set_headers(headers.as_ref());
        init.set_body(&JsValue::from_str(body));
        let request = Request::new_with_str_and_init(url, &init).map_err(|e| exchange(&e))?;
        let value = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|e| exchange(&e))?;
        let response: Response = value.dyn_into().map_err(|e| exchange(&e))?;
        if !response.ok() {
            return Err(LoginError::TokenExchange(format!(
                "status {}",
                response.status()
            )));
        }
        let text = JsFuture::from(response.text().map_err(|e| exchange(&e))?)
            .await
            .map_err(|e| exchange(&e))?;
        Ok(text.as_string().unwrap_or_default())
    }
}
