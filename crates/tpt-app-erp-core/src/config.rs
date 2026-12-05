//! Build-time configuration. Holds no secrets: the bundle is public.

/// Base URL for API calls. The default `/api` is a same-origin path that the dev server (and the
/// production reverse proxy) forwards to erp-server. Set `TPT_API_URL` at build time to point at
/// another origin; that origin then needs CORS, which erp-server does not send yet (spec A1).
pub const API_BASE: &str = match option_env!("TPT_API_URL") {
    Some(url) => url,
    None => "/api",
};
