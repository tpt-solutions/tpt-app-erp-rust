//! Thin client for erp-server. Every call returns `Result<_, ApiError>`.
//!
//! The network is behind [`Transport`]. Calls are `async`: the browser transport ([`FetchTransport`],
//! wasm only) awaits `fetch`, and screens load through [`load_into`] (spec 4.1, 5.2). Tests use a
//! fake transport and [`block_on`]. Host builds have no network, so their default transport,
//! [`UnconnectedTransport`], reports every call as a network failure.

pub mod diagnostics;
pub mod error;
pub mod gl;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::FetchTransport;

pub use error::ApiError;

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use crate::auth::store::SessionStore;
use crate::config;

/// HTTP methods the app uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Method {
    Get,
    Post,
    /// Used by the versioned edits (K7), which send `If-Match`.
    Put,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
        }
    }
}

/// One request, fully described. A transport only sends it; it adds no logic of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Request {
    pub method: Method,
    /// Path relative to the API base, for example `/gl/accounts`.
    pub path: String,
    /// Sent as `Authorization: Bearer <token>` when present.
    pub bearer: Option<String>,
    /// JSON body, for POST.
    pub body: Option<String>,
    /// Sent as `If-Match` when present: the version the caller last read (kit K7).
    pub if_match: Option<String>,
}

/// A raw response: status, body text, and the `ETag` header when the server sent one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Response {
    pub status: u16,
    pub body: String,
    pub etag: Option<String>,
}

impl Response {
    /// Build a response. Transports and fakes use this; the struct is non-exhaustive.
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
            etag: None,
        }
    }

    /// The same response with its `ETag`.
    pub fn with_etag(mut self, etag: impl Into<String>) -> Self {
        self.etag = Some(etag.into());
        self
    }
}

/// A successful reply: the body and the version tag, if the server sent one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub body: String,
    pub etag: Option<String>,
}

/// Sends requests. Implementations: the browser ([`FetchTransport`]) and fakes in tests.
pub trait Transport {
    /// Send the request. `Err` means no response was received at all.
    fn send(&self, request: Request) -> impl Future<Output = Result<Response, ApiError>>;
}

/// The transport for host builds. It has no network, so it refuses every call.
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct UnconnectedTransport;

impl Transport for UnconnectedTransport {
    async fn send(&self, _request: Request) -> Result<Response, ApiError> {
        Err(ApiError::Network)
    }
}

/// A boxed future, for the object-safe transport below.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// The object-safe form of [`Transport`]. `AppState` holds one of these, so a test can swap in a
/// fake server for the whole app. Every [`Transport`] is a `DynTransport` by the blanket impl.
pub trait DynTransport {
    fn send_dyn(&self, request: Request) -> BoxFuture<'_, Result<Response, ApiError>>;
}

impl<T: Transport> DynTransport for T {
    fn send_dyn(&self, request: Request) -> BoxFuture<'_, Result<Response, ApiError>> {
        Box::pin(self.send(request))
    }
}

impl Transport for Rc<dyn DynTransport> {
    async fn send(&self, request: Request) -> Result<Response, ApiError> {
        // Call through the trait object. A plain `self.send_dyn` would resolve to the blanket
        // impl for `Rc` itself, which calls back into `send`, and recurse forever.
        let inner: &dyn DynTransport = &**self;
        inner.send_dyn(request).await
    }
}

/// Run a background future. The browser spawns it on the event loop. Host builds run it to
/// completion before returning, which suits tests: their transports answer without waiting.
pub fn spawn(future: impl Future<Output = ()> + 'static) {
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(future);
    #[cfg(not(target_arch = "wasm32"))]
    block_on(future);
}

/// The transport the running app uses: `fetch` in the browser, and [`UnconnectedTransport`] on
/// the host, where there is no server to reach.
#[cfg(target_arch = "wasm32")]
pub type DefaultTransport = FetchTransport;
/// The transport the running app uses: `fetch` in the browser, and [`UnconnectedTransport`] on
/// the host, where there is no server to reach.
#[cfg(not(target_arch = "wasm32"))]
pub type DefaultTransport = UnconnectedTransport;

/// Client bound to one API base URL and one transport.
#[non_exhaustive]
pub struct ApiClient<T: Transport> {
    base: String,
    transport: T,
}

impl<T: Transport> ApiClient<T> {
    pub fn new(base: impl Into<String>, transport: T) -> Self {
        Self {
            base: base.into(),
            transport,
        }
    }

    /// The client the running app uses: the configured base and [`DefaultTransport`].
    pub fn default_client() -> ApiClient<DefaultTransport> {
        ApiClient::new(config::API_BASE, DefaultTransport::default())
    }

    /// Send a request and return the body of a 2xx response. Every other status becomes an
    /// [`ApiError`] through the error model.
    pub async fn call(
        &self,
        method: Method,
        path: &str,
        bearer: Option<&str>,
        body: Option<String>,
    ) -> Result<String, ApiError> {
        self.call_with(method, path, bearer, body, None)
            .await
            .map(|reply| reply.body)
    }

    /// Like [`ApiClient::call`], with an optional `If-Match` version (kit K7). The reply keeps the
    /// `ETag` so the caller can send it back on the next edit.
    pub async fn call_with(
        &self,
        method: Method,
        path: &str,
        bearer: Option<&str>,
        body: Option<String>,
        if_match: Option<&str>,
    ) -> Result<Reply, ApiError> {
        let request = Request {
            method,
            path: format!("{}{}", self.base, path),
            bearer: bearer.map(str::to_string),
            body,
            if_match: if_match.map(str::to_string),
        };
        let response = self.transport.send(request).await?;
        if (200..300).contains(&response.status) {
            Ok(Reply {
                body: response.body,
                etag: response.etag,
            })
        } else {
            Err(ApiError::from_response(response.status, &response.body))
        }
    }

    /// Send a request as the signed-in session (spec 6.3, 5.3).
    ///
    /// The bearer comes from the session, not from the caller. An expired or missing session is
    /// signed out and the request is never sent. A 401 from the server also signs out. Either way
    /// the caller gets [`ApiError::Unauthorized`] and decides where to go next.
    /// Like [`ApiClient::call_session`], with an optional `If-Match` version. The reply keeps the
    /// `ETag`, so the caller can send it back on the next edit (kit K7). A 412 is
    /// [`ApiError::VersionChanged`].
    pub async fn call_session_with(
        &self,
        sessions: &SessionStore,
        now_unix: u64,
        method: Method,
        path: &str,
        body: Option<String>,
        if_match: Option<&str>,
    ) -> Result<Reply, ApiError> {
        let session = match sessions.current() {
            Some(session) if !session.is_expired(now_unix) => session,
            _ => {
                sessions.sign_out();
                return Err(ApiError::Unauthorized);
            }
        };
        let result = self
            .call_with(method, path, Some(session.token()), body, if_match)
            .await;
        if matches!(result, Err(ApiError::Unauthorized)) {
            sessions.sign_out();
        }
        result
    }

    pub async fn call_session(
        &self,
        sessions: &SessionStore,
        now_unix: u64,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<String, ApiError> {
        let session = match sessions.current() {
            Some(session) if !session.is_expired(now_unix) => session,
            _ => {
                sessions.sign_out();
                return Err(ApiError::Unauthorized);
            }
        };
        let result = self.call(method, path, Some(session.token()), body).await;
        if matches!(result, Err(ApiError::Unauthorized)) {
            sessions.sign_out();
        }
        result
    }
}

/// Start loading a screen's data into `resource` (spec 5.4). The call runs in the background. Its
/// result is stored only if no newer load has started, so a slow response never replaces the
/// answer to a newer request. Read the resource with `state()`, `is_loading()` and so on.
#[cfg(target_arch = "wasm32")]
pub fn load_into<T: Clone + 'static>(
    resource: &tpt_appfront::core::Resource<Result<T, ApiError>>,
    call: impl Future<Output = Result<T, ApiError>> + 'static,
) {
    resource.load_async(
        |target, generation, loader| {
            wasm_bindgen_futures::spawn_local(async move {
                let result = loader.await;
                if target.is_current(generation) {
                    target.set_result(result);
                }
            });
        },
        async move { Ok::<_, String>(call.await) },
    );
}

/// Run a future to completion on the current thread. Host builds only: the futures here finish
/// without waiting on anything, so a plain poll loop is enough.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

#[cfg(test)]
mod session_tests {
    use std::cell::RefCell;

    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;

    use super::*;
    use crate::auth::Session;

    /// Records the bearer it was sent with and answers with a fixed status.
    struct Recorder {
        status: u16,
        bearers: RefCell<Vec<Option<String>>>,
    }

    impl Transport for Recorder {
        async fn send(&self, request: Request) -> Result<Response, ApiError> {
            self.bearers.borrow_mut().push(request.bearer);
            Ok(Response::new(self.status, "{}"))
        }
    }

    fn token(exp: Option<u64>) -> String {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256"}"#);
        let claims = match exp {
            Some(exp) => {
                format!(r#"{{"sub":"ada","tenant":"acme","roles":["viewer"],"exp":{exp}}}"#)
            }
            None => r#"{"sub":"ada","tenant":"acme","roles":["viewer"]}"#.to_string(),
        };
        let body = URL_SAFE_NO_PAD.encode(claims.as_bytes());
        format!("{header}.{body}.sig")
    }

    fn signed_in(exp: Option<u64>) -> SessionStore {
        let store = SessionStore::new();
        store.sign_in(Session::from_token(&token(exp)).unwrap());
        store
    }

    fn client(status: u16) -> ApiClient<Recorder> {
        ApiClient::new(
            "/api",
            Recorder {
                status,
                bearers: RefCell::new(Vec::new()),
            },
        )
    }

    #[test]
    fn sends_the_session_token_as_the_bearer() {
        let store = signed_in(Some(2_000));
        let api = client(200);
        let body = block_on(api.call_session(&store, 1_000, Method::Get, "/gl/accounts", None));
        assert_eq!(body, Ok("{}".to_string()));
        let sent = api.transport.bearers.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0], Some(store.current().unwrap().token().to_string()));
    }

    #[test]
    fn expired_session_is_signed_out_and_nothing_is_sent() {
        let store = signed_in(Some(1_000));
        let api = client(200);
        let result = block_on(api.call_session(&store, 1_000, Method::Get, "/gl/accounts", None));
        assert_eq!(result, Err(ApiError::Unauthorized));
        assert!(store.current().is_none());
        assert!(api.transport.bearers.borrow().is_empty());
    }

    #[test]
    fn no_session_is_refused_without_sending() {
        let store = SessionStore::new();
        let api = client(200);
        let result = block_on(api.call_session(&store, 1_000, Method::Get, "/gl/accounts", None));
        assert_eq!(result, Err(ApiError::Unauthorized));
        assert!(api.transport.bearers.borrow().is_empty());
    }

    #[test]
    fn server_401_signs_out() {
        let store = signed_in(None);
        let api = client(401);
        let result = block_on(api.call_session(&store, 1_000, Method::Get, "/gl/accounts", None));
        assert_eq!(result, Err(ApiError::Unauthorized));
        assert!(store.current().is_none());
    }

    #[test]
    fn other_errors_keep_the_session() {
        let store = signed_in(None);
        let api = client(403);
        let result = block_on(api.call_session(&store, 1_000, Method::Get, "/gl/journal", None));
        assert_eq!(result, Err(ApiError::Forbidden));
        assert!(store.current().is_some());
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;
    use std::cell::RefCell;

    /// Answers with a fixed response and records what it was asked to send.
    struct Versioned {
        response: Response,
        seen: RefCell<Vec<Request>>,
    }

    impl Transport for Versioned {
        async fn send(&self, request: Request) -> Result<Response, ApiError> {
            self.seen.borrow_mut().push(request);
            Ok(self.response.clone())
        }
    }

    #[test]
    fn the_version_is_sent_as_if_match_and_the_etag_comes_back() {
        let transport = Versioned {
            response: Response::new(200, "{}").with_etag("\"v7\""),
            seen: RefCell::new(Vec::new()),
        };
        let client = ApiClient::new("/api", transport);
        let reply = block_on(client.call_with(
            Method::Put,
            "/crm/accounts/1",
            Some("t"),
            Some("{}".into()),
            Some("\"v6\""),
        ))
        .unwrap();
        assert_eq!(reply.etag.as_deref(), Some("\"v7\""));
        assert_eq!(
            client.transport.seen.borrow()[0].if_match.as_deref(),
            Some("\"v6\"")
        );
    }

    #[test]
    fn a_plain_call_sends_no_if_match() {
        let transport = Versioned {
            response: Response::new(200, "{}"),
            seen: RefCell::new(Vec::new()),
        };
        let client = ApiClient::new("/api", transport);
        block_on(client.call(Method::Get, "/gl/accounts", None, None)).unwrap();
        assert_eq!(client.transport.seen.borrow()[0].if_match, None);
    }

    #[test]
    fn a_stale_version_is_the_version_changed_error() {
        let transport = Versioned {
            response: Response::new(412, r#"{"error":"stale"}"#),
            seen: RefCell::new(Vec::new()),
        };
        let client = ApiClient::new("/api", transport);
        let result = block_on(client.call_with(
            Method::Put,
            "/crm/accounts/1",
            Some("t"),
            None,
            Some("\"v6\""),
        ));
        assert_eq!(result, Err(ApiError::VersionChanged));
    }
}
