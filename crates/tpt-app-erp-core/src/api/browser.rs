//! The browser transport: one `fetch` call per request (spec 5.2). Wasm only.
//!
//! Relative paths (for example `/api/gl/accounts`) go to the same origin, so the browser never
//! makes a cross-origin call (spec 3.2). The token is sent as a bearer header and is never logged
//! or put in the URL.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request as JsRequest, RequestInit, Response as JsResponse};

use super::{ApiError, Request, Response, Transport};

/// Sends each request with the browser's `fetch`.
#[derive(Debug, Default, Clone, Copy)]
pub struct FetchTransport;

impl Transport for FetchTransport {
    async fn send(&self, request: Request) -> Result<Response, ApiError> {
        let window = web_sys::window().ok_or(ApiError::Network)?;
        let headers = Headers::new().map_err(|_| ApiError::Network)?;
        headers
            .set("Accept", "application/json")
            .map_err(|_| ApiError::Network)?;
        if request.body.is_some() {
            headers
                .set("Content-Type", "application/json")
                .map_err(|_| ApiError::Network)?;
        }
        if let Some(version) = &request.if_match {
            headers
                .set("If-Match", version)
                .map_err(|_| ApiError::Network)?;
        }
        if let Some(token) = &request.bearer {
            headers
                .set("Authorization", &format!("Bearer {token}"))
                .map_err(|_| ApiError::Network)?;
        }

        let init = RequestInit::new();
        init.set_method(request.method.as_str());
        init.set_headers(headers.as_ref());
        if let Some(body) = &request.body {
            init.set_body(&JsValue::from_str(body));
        }

        let js_request = JsRequest::new_with_str_and_init(&request.path, &init)
            .map_err(|_| ApiError::Network)?;
        let value = JsFuture::from(window.fetch_with_request(&js_request))
            .await
            .map_err(|_| ApiError::Network)?;
        let response: JsResponse = value.dyn_into().map_err(|_| ApiError::Network)?;
        let status = response.status();
        let text = JsFuture::from(response.text().map_err(|_| ApiError::Network)?)
            .await
            .map_err(|_| ApiError::Network)?;

        let etag = response.headers().get("ETag").ok().flatten();
        let mut reply = Response::new(status, text.as_string().unwrap_or_default());
        if let Some(etag) = etag {
            reply = reply.with_etag(etag);
        }
        Ok(reply)
    }
}
