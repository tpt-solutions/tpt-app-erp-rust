//! The values the browser needs for the authorization-code flow with PKCE (spec 6.2, RFC 7636):
//! a random code verifier, its S256 challenge, a random `state`, the check that a returned `state`
//! is the one sent, and the authorization URL.
//!
//! This module makes no network calls and holds no secrets. The verifier and state live in memory
//! only, like the session (spec 6.4). Redirect handling and the token exchange are separate work.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};

/// Bytes of randomness behind a verifier. 32 bytes encode to 43 characters, the RFC 7636 minimum.
pub const VERIFIER_BYTES: usize = 32;

/// A code verifier, kept private to the browser until the token exchange.
#[derive(Clone, PartialEq, Eq)]
pub struct Verifier(String);

// Hand-written so the verifier never reaches a log line through `{:?}`.
impl std::fmt::Debug for Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Verifier(<redacted>)")
    }
}

impl Verifier {
    /// The verifier text, for the token request only.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The S256 challenge sent with the authorization request.
    pub fn challenge(&self) -> String {
        challenge_for(&self.0)
    }
}

/// Encode 32 random bytes as a verifier. Any other length is refused, so the result always
/// satisfies the RFC 7636 length rule.
pub fn verifier_from_bytes(bytes: &[u8]) -> Option<Verifier> {
    (bytes.len() == VERIFIER_BYTES).then(|| Verifier(URL_SAFE_NO_PAD.encode(bytes)))
}

/// A fresh verifier from the platform's random source.
pub fn random_verifier() -> Result<Verifier, getrandom::Error> {
    let mut bytes = [0u8; VERIFIER_BYTES];
    getrandom::getrandom(&mut bytes)?;
    Ok(verifier_from_bytes(&bytes).expect("VERIFIER_BYTES is the length checked above"))
}

/// The S256 challenge for a verifier: base64url(SHA-256(verifier)), without padding.
pub fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// A fresh `state` value: 16 random bytes, base64url.
pub fn random_state() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Whether the `state` that came back matches the one sent. The comparison takes the same time
/// whatever the first differing byte is, so a response cannot be probed one character at a time.
pub fn states_match(expected: &str, received: &str) -> bool {
    let (a, b) = (expected.as_bytes(), received.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The URL that starts the sign-in: the authorization endpoint with the PKCE and state parameters.
pub fn authorize_url(
    endpoint: &str,
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
    challenge: &str,
) -> String {
    let query = [
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("scope", scope),
        ("state", state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ]
    .iter()
    .map(|(key, value)| format!("{key}={}", percent_encode(value)))
    .collect::<Vec<_>>()
    .join("&");
    let separator = if endpoint.contains('?') { '&' } else { '?' };
    format!("{endpoint}{separator}{query}")
}

/// Percent-encode everything outside the RFC 3986 unreserved set.
pub(super) fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 7636, Appendix B: the worked example.
    #[test]
    fn matches_the_rfc_7636_example() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            challenge_for(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn verifier_is_43_unreserved_characters() {
        let verifier = verifier_from_bytes(&[7u8; VERIFIER_BYTES]).unwrap();
        assert_eq!(verifier.as_str().len(), 43);
        assert!(verifier
            .as_str()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    }

    #[test]
    fn refuses_a_verifier_of_the_wrong_length() {
        assert!(verifier_from_bytes(&[0u8; 31]).is_none());
        assert!(verifier_from_bytes(&[0u8; 33]).is_none());
    }

    #[test]
    fn random_verifiers_differ() {
        let a = random_verifier().unwrap();
        let b = random_verifier().unwrap();
        assert_ne!(a.as_str(), b.as_str());
    }

    #[test]
    fn debug_never_prints_the_verifier() {
        let verifier = verifier_from_bytes(&[9u8; VERIFIER_BYTES]).unwrap();
        assert!(!format!("{verifier:?}").contains(verifier.as_str()));
    }

    #[test]
    fn states_must_be_identical() {
        assert!(states_match("abc123", "abc123"));
        assert!(!states_match("abc123", "abc124"));
        assert!(!states_match("abc123", "abc12"));
        assert!(!states_match("", "x"));
    }

    #[test]
    fn authorize_url_encodes_each_parameter() {
        let url = authorize_url(
            "https://id.example/authorize",
            "tpt app",
            "https://app.example/callback",
            "openid profile",
            "s1",
            "c1",
        );
        assert!(url.starts_with("https://id.example/authorize?response_type=code&"));
        assert!(url.contains("client_id=tpt%20app"));
        assert!(url.contains("redirect_uri=https%3A%2F%2Fapp.example%2Fcallback"));
        assert!(url.contains("scope=openid%20profile"));
        assert!(url.contains("code_challenge_method=S256"));
    }

    #[test]
    fn authorize_url_extends_an_endpoint_that_already_has_a_query() {
        let url = authorize_url(
            "https://id.example/authorize?tenant=t1",
            "c",
            "r",
            "s",
            "st",
            "ch",
        );
        assert!(url.starts_with("https://id.example/authorize?tenant=t1&response_type=code"));
    }

    #[test]
    fn random_state_is_unique_and_url_safe() {
        let a = random_state().unwrap();
        let b = random_state().unwrap();
        assert_ne!(a, b);
        assert!(a
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || x == b'-' || x == b'_'));
    }
}
