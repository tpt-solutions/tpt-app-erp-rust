//! The signed-in session, read from the token the user supplies.
//!
//! Decoding is not verification. The browser cannot check the signature without the secret, and
//! must not try. The server verifies every request. The app reads the claims only to show who is
//! signed in and to hide controls the role does not allow. The server remains the authority.

pub mod oidc;
pub mod pkce;
pub mod store;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Deserialize;

/// Roles that may post journal entries (`examples/gl/src/http.rs`, `POSTING_ROLES`).
pub const POSTING_ROLES: &[&str] = &["accountant", "admin"];

/// Roles that may read the chart of accounts and balances.
pub const READING_ROLES: &[&str] = &["accountant", "viewer", "admin"];

/// Why a token could not be read as a session.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SessionError {
    /// Not three dot-separated parts.
    Malformed,
    /// The payload part is not URL-safe base64.
    NotBase64,
    /// The payload is not JSON with the expected claims.
    BadClaims(String),
    /// The `sub` claim is missing or empty. The server requires it.
    MissingSubject,
    /// The `tenant` claim is missing or empty. The server selects the ledger from it.
    MissingTenant,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    tenant: String,
    #[serde(default)]
    roles: Vec<String>,
    exp: Option<u64>,
}

/// A signed-in user. Holds the token so it can be sent as a bearer credential.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Session {
    token: String,
    subject: String,
    tenant: String,
    roles: Vec<String>,
    expires_at: Option<u64>,
}

// Hand-written so the token never reaches a log line through `{:?}`.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("subject", &self.subject)
            .field("tenant", &self.tenant)
            .field("roles", &self.roles)
            .field("expires_at", &self.expires_at)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl Session {
    /// Read a session from a compact JWT. Reads the claims only; the signature is not checked.
    pub fn from_token(token: &str) -> Result<Self, SessionError> {
        let token = token.trim();
        let mut parts = token.split('.');
        let (Some(_header), Some(payload), Some(_sig), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(SessionError::Malformed);
        };
        let bytes = URL_SAFE_NO_PAD
            .decode(payload)
            .map_err(|_| SessionError::NotBase64)?;
        let claims: Claims =
            serde_json::from_slice(&bytes).map_err(|e| SessionError::BadClaims(e.to_string()))?;
        if claims.sub.trim().is_empty() {
            return Err(SessionError::MissingSubject);
        }
        if claims.tenant.trim().is_empty() {
            return Err(SessionError::MissingTenant);
        }
        Ok(Self {
            token: token.to_string(),
            subject: claims.sub,
            tenant: claims.tenant,
            roles: claims.roles,
            expires_at: claims.exp,
        })
    }

    /// The compact token, for the `Authorization` header only.
    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }

    pub fn tenant(&self) -> &str {
        &self.tenant
    }

    pub fn roles(&self) -> &[String] {
        &self.roles
    }

    /// True when the token's `exp` is at or before `now_unix` (seconds since the epoch).
    /// A token with no `exp` never expires on this check; the server still enforces its own.
    pub fn is_expired(&self, now_unix: u64) -> bool {
        matches!(self.expires_at, Some(exp) if exp <= now_unix)
    }

    /// True when the session holds at least one of `roles`.
    pub fn has_any_role(&self, roles: &[&str]) -> bool {
        self.roles.iter().any(|r| roles.contains(&r.as_str()))
    }

    pub fn can_read_ledger(&self) -> bool {
        self.has_any_role(READING_ROLES)
    }

    pub fn can_post(&self) -> bool {
        self.has_any_role(POSTING_ROLES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an unsigned token with the given payload JSON. The signature part is ignored.
    fn token_with(payload: &str) -> String {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let body = URL_SAFE_NO_PAD.encode(payload.as_bytes());
        format!("{header}.{body}.signature")
    }

    #[test]
    fn reads_subject_tenant_roles_and_expiry() {
        let token =
            token_with(r#"{"sub":"ada","tenant":"acme","roles":["accountant"],"exp":2000000000}"#);
        let session = Session::from_token(&token).unwrap();
        assert_eq!(session.subject(), "ada");
        assert_eq!(session.tenant(), "acme");
        assert_eq!(session.roles(), ["accountant".to_string()]);
        assert!(session.can_post());
        assert!(session.can_read_ledger());
    }

    #[test]
    fn viewer_can_read_but_not_post() {
        let token = token_with(r#"{"sub":"v","tenant":"acme","roles":["viewer"]}"#);
        let session = Session::from_token(&token).unwrap();
        assert!(session.can_read_ledger());
        assert!(!session.can_post());
    }

    #[test]
    fn no_recognised_role_grants_nothing() {
        let token = token_with(r#"{"sub":"x","tenant":"acme","roles":["auditor"]}"#);
        let session = Session::from_token(&token).unwrap();
        assert!(!session.can_read_ledger());
        assert!(!session.can_post());
    }

    #[test]
    fn missing_roles_claim_means_no_roles() {
        let token = token_with(r#"{"sub":"x","tenant":"acme"}"#);
        let session = Session::from_token(&token).unwrap();
        assert!(session.roles().is_empty());
    }

    #[test]
    fn expiry_is_checked_against_now() {
        let token = token_with(r#"{"sub":"x","tenant":"acme","exp":1000}"#);
        let session = Session::from_token(&token).unwrap();
        assert!(!session.is_expired(999));
        assert!(session.is_expired(1000));
        assert!(session.is_expired(5000));
    }

    #[test]
    fn token_without_exp_does_not_expire_locally() {
        let token = token_with(r#"{"sub":"x","tenant":"acme"}"#);
        let session = Session::from_token(&token).unwrap();
        assert!(!session.is_expired(u64::MAX));
    }

    #[test]
    fn rejects_malformed_tokens() {
        assert_eq!(Session::from_token("abc"), Err(SessionError::Malformed));
        assert_eq!(Session::from_token("a.b.c.d"), Err(SessionError::Malformed));
        assert_eq!(Session::from_token("a.!!!.c"), Err(SessionError::NotBase64));
    }

    #[test]
    fn rejects_missing_subject_and_tenant() {
        let no_sub = token_with(r#"{"sub":"  ","tenant":"acme"}"#);
        assert_eq!(
            Session::from_token(&no_sub),
            Err(SessionError::MissingSubject)
        );
        let no_tenant = token_with(r#"{"sub":"ada","tenant":""}"#);
        assert_eq!(
            Session::from_token(&no_tenant),
            Err(SessionError::MissingTenant)
        );
    }

    #[test]
    fn debug_output_never_shows_the_token() {
        let token = token_with(r#"{"sub":"ada","tenant":"acme"}"#);
        let session = Session::from_token(&token).unwrap();
        let shown = format!("{session:?}");
        assert!(!shown.contains(&token));
        assert!(shown.contains("<redacted>"));
    }
}
