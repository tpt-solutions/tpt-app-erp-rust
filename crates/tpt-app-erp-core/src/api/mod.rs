//! Thin client for erp-server. Every call returns `Result<_, ApiError>`.
//!
//! The network is behind [`Transport`]. Calls are `async`: the browser transport ([`FetchTransport`],
//! wasm only) awaits `fetch`, and screens load through [`load_into`] (spec 4.1, 5.2). Tests use a
//! fake transport and [`block_on`]. Host builds have no network, so their default transport,
//! [`UnconnectedTransport`], reports every call as a network failure.

pub mod error;
pub mod gl;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::FetchTransport;

pub use error::ApiError;

use std::future::Future;

use crate::config;

/// HTTP methods the app uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Method {
    Get,
    Post,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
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
}

/// A raw response: status and body text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Response {
    pub status: u16,
    pub body: String,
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
        let request = Request {
            method,
            path: format!("{}{}", self.base, path),
            bearer: bearer.map(str::to_string),
            body,
        };
        let response = self.transport.send(request).await?;
        if (200..300).contains(&response.status) {
            Ok(response.body)
        } else {
            Err(ApiError::from_response(response.status, &response.body))
        }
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

/// Run a future to completion on the current thread. Host tests only: the futures here finish
/// without waiting on anything, so a plain poll loop is enough.
#[cfg(test)]
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}
