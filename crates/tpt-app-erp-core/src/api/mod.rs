//! Thin client for erp-server. Every call returns `Result<_, ApiError>`.
//!
//! The network is behind [`Transport`]. Tests use a fake. The browser transport (`fetch`) is not
//! written yet; it lands with milestone M1 (spec section 5.2). Until then [`UnconnectedTransport`]
//! reports every call as a network failure, so the screens show a clear message, not a fake answer.

pub mod error;
pub mod gl;

pub use error::ApiError;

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

/// Sends requests. Implementations: the browser (M1), and fakes in tests.
pub trait Transport {
    /// Send the request. `Err` means no response was received at all.
    fn send(&self, request: Request) -> Result<Response, ApiError>;
}

/// The transport used until the browser one exists. Refuses every call.
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct UnconnectedTransport;

impl Transport for UnconnectedTransport {
    fn send(&self, _request: Request) -> Result<Response, ApiError> {
        Err(ApiError::Network)
    }
}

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

    /// The client the running app uses: the configured base and the not-yet-connected transport.
    pub fn default_client() -> ApiClient<UnconnectedTransport> {
        ApiClient::new(config::API_BASE, UnconnectedTransport)
    }

    /// Send a request and return the body of a 2xx response. Every other status becomes an
    /// [`ApiError`] through the error model.
    pub fn call(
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
        let response = self.transport.send(request)?;
        if (200..300).contains(&response.status) {
            Ok(response.body)
        } else {
            Err(ApiError::from_response(response.status, &response.body))
        }
    }
}
