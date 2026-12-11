//! K10: a link to another screen, offered only when some mounted module serves it.
//!
//! A module points at another domain by path, without depending on its crate (README rule 6). If
//! no mounted module serves the path, the helper returns `None` and the caller shows plain text
//! instead of a link that would lead to "Page not found".

use crate::app::{is_mounted, AppState, MountedRoutes};
use crate::auth::pkce::percent_encode;

/// The route patterns the modules mount, as the route table recorded them (K10).
pub fn mounted_routes(state: &AppState) -> Vec<&'static str> {
    state.module_state::<MountedRoutes>().patterns()
}

/// Join `(name, value)` pairs into a query string, with each value percent-encoded.
pub fn join_query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Fill a route template such as `/gl/accounts/:id` from `params` and return the path, if it is
/// served by one of `patterns`. Returns `None` when a `:name` has no value, or when the path is
/// not mounted. Values are percent-encoded, so a value cannot add a path segment.
pub fn link_to(patterns: &[&str], template: &str, params: &[(&str, &str)]) -> Option<String> {
    let mut segments = Vec::new();
    for segment in template.trim_matches('/').split('/') {
        match segment.strip_prefix(':') {
            Some(name) => {
                let (_, value) = params.iter().find(|(key, _)| *key == name)?;
                if value.is_empty() {
                    return None;
                }
                segments.push(percent_encode(value));
            }
            None => segments.push(segment.to_string()),
        }
    }
    let path = format!("/{}", segments.join("/"));
    is_mounted(patterns, &path).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATTERNS: &[&str] = &["/gl", "/gl/accounts/:id"];

    #[test]
    fn a_mounted_path_gets_its_parameters_filled_in() {
        assert_eq!(
            link_to(PATTERNS, "/gl/accounts/:id", &[("id", "42")]).as_deref(),
            Some("/gl/accounts/42")
        );
    }

    #[test]
    fn an_unmounted_path_gets_no_link() {
        assert_eq!(link_to(PATTERNS, "/ar/invoices/:id", &[("id", "1")]), None);
    }

    #[test]
    fn a_missing_or_empty_parameter_gets_no_link() {
        assert_eq!(link_to(PATTERNS, "/gl/accounts/:id", &[]), None);
        assert_eq!(link_to(PATTERNS, "/gl/accounts/:id", &[("id", "")]), None);
    }

    #[test]
    fn a_value_cannot_add_a_path_segment() {
        assert_eq!(
            link_to(PATTERNS, "/gl/accounts/:id", &[("id", "1/../2")]).as_deref(),
            Some("/gl/accounts/1%2F..%2F2")
        );
    }

    #[test]
    fn the_query_helper_encodes_values() {
        assert_eq!(join_query(&[("a", "x y"), ("b", "1")]), "a=x%20y&b=1");
    }
}
