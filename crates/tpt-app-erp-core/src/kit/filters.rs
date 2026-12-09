//! K2: the filter fields of a list route, read from its OpenAPI document (README F1).
//!
//! A route that adds a query parameter gets a filter without code: the filter bar is built from
//! the `in: query` parameters of the route's `get` operation. Paging and sort parameters are not
//! filters, so they are left out. The result is data; a view turns each field into an input.

use serde_json::Value;

/// Query parameters the list contract uses for paging and sorting, not for filtering (K1).
const CONTRACT_PARAMETERS: &[&str] = &["page", "per_page", "sort", "limit", "cursor"];

/// What kind of value a filter takes, from the parameter's schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterKind {
    /// Free text (`type: string` with no enumeration).
    Text,
    /// A whole number (`type: integer`).
    Integer,
    /// One of a fixed set (`enum` in the schema).
    Choice(Vec<String>),
}

/// One filter the list accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterField {
    pub name: String,
    pub kind: FilterKind,
    pub required: bool,
}

/// The filter fields of the `get` operation at `path` in an OpenAPI document, in document order.
///
/// Errors when the document is not JSON, or the path has no `get` operation. A path with no
/// filter parameters gives an empty list, which is a valid list with no filter bar.
pub fn filter_fields(openapi: &str, path: &str) -> Result<Vec<FilterField>, String> {
    let document: Value =
        serde_json::from_str(openapi).map_err(|e| format!("openapi document: {e}"))?;
    let operation = document
        .get("paths")
        .and_then(|paths| paths.get(path))
        .and_then(|item| item.get("get"))
        .ok_or_else(|| format!("no GET operation at {path}"))?;
    let parameters = operation
        .get("parameters")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut fields = Vec::new();
    for parameter in parameters {
        if parameter.get("in").and_then(Value::as_str) != Some("query") {
            continue;
        }
        let Some(name) = parameter.get("name").and_then(Value::as_str) else {
            continue;
        };
        if CONTRACT_PARAMETERS.contains(&name) {
            continue;
        }
        let schema = parameter.get("schema").unwrap_or(&Value::Null);
        fields.push(FilterField {
            name: name.to_string(),
            kind: kind_of(schema),
            required: parameter
                .get("required")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    Ok(fields)
}

fn kind_of(schema: &Value) -> FilterKind {
    if let Some(values) = schema.get("enum").and_then(Value::as_array) {
        let choices: Vec<String> = values
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        if !choices.is_empty() {
            return FilterKind::Choice(choices);
        }
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("integer") => FilterKind::Integer,
        _ => FilterKind::Text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape erp-server serves for `GET /gl/journal` (openapi.rs, the period and limit
    /// parameters), with a status filter added to show an enumeration.
    const DOCUMENT: &str = r#"{
        "paths": {
            "/gl/journal": {
                "get": {
                    "parameters": [
                        { "name": "period", "in": "query", "required": false, "schema": { "type": "string" } },
                        { "name": "limit", "in": "query", "required": false, "schema": { "type": "integer" } },
                        { "name": "page", "in": "query", "required": false, "schema": { "type": "integer" } },
                        { "name": "Idempotency-Key", "in": "header", "required": false, "schema": { "type": "string" } },
                        { "name": "state", "in": "query", "required": true, "schema": { "type": "string", "enum": ["draft", "posted"] } },
                        { "name": "min_total", "in": "query", "required": false, "schema": { "type": "integer" } }
                    ]
                }
            },
            "/gl/periods": { "post": {} }
        }
    }"#;

    #[test]
    fn query_parameters_become_filters_in_document_order() {
        let fields = filter_fields(DOCUMENT, "/gl/journal").unwrap();
        let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["period", "state", "min_total"]);
    }

    #[test]
    fn paging_headers_and_path_parameters_are_not_filters() {
        let fields = filter_fields(DOCUMENT, "/gl/journal").unwrap();
        assert!(fields.iter().all(|f| f.name != "page" && f.name != "limit"));
        assert!(fields.iter().all(|f| f.name != "Idempotency-Key"));
    }

    #[test]
    fn kinds_follow_the_schema() {
        let fields = filter_fields(DOCUMENT, "/gl/journal").unwrap();
        assert_eq!(fields[0].kind, FilterKind::Text);
        assert_eq!(
            fields[1].kind,
            FilterKind::Choice(vec!["draft".into(), "posted".into()])
        );
        assert_eq!(fields[2].kind, FilterKind::Integer);
        assert!(fields[1].required);
        assert!(!fields[0].required);
    }

    #[test]
    fn a_path_without_a_get_operation_is_an_error() {
        let err = filter_fields(DOCUMENT, "/gl/periods").unwrap_err();
        assert!(err.contains("/gl/periods"), "{err}");
        assert!(filter_fields(DOCUMENT, "/gl/missing").is_err());
    }

    #[test]
    fn a_document_that_is_not_json_is_an_error() {
        assert!(filter_fields("<html>", "/gl/journal").is_err());
    }

    #[test]
    fn an_operation_with_no_parameters_has_no_filters() {
        let doc = r#"{"paths":{"/x":{"get":{}}}}"#;
        assert_eq!(filter_fields(doc, "/x").unwrap(), Vec::new());
    }
}
