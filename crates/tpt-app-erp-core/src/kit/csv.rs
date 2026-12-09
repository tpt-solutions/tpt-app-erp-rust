//! K8: CSV export and import (shared-kit.md).
//!
//! Export is a plain link to `<route>/export.csv` with the current filters and sort. It reads every
//! page, so the paging is left out. A plain link is correct here: it downloads a file and does not
//! move within the app.
//!
//! Import posts a file and shows the server's per-row errors. No mounted route answers an import
//! yet, so the report shape below is the kit's assumption. It must be checked against the first
//! route that uses it.

use serde::Deserialize;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use super::paging::Listing;

/// The export link for a list route, with the current filters and sort.
pub fn export_path(route: &str, listing: &Listing) -> String {
    let query = listing.export_query();
    if query.is_empty() {
        format!("{route}/export.csv")
    } else {
        format!("{route}/export.csv?{query}")
    }
}

/// The export link as a view.
pub fn export_link<Msg: Clone + 'static>(href: &str) -> UITree<Msg> {
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.link(href.to_string(), "Export CSV");
    })
}

/// One row the server rejected on import.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RowError {
    /// The line in the file, counting the header as line 1.
    pub line: u64,
    pub message: String,
}

/// The result of an import: how many rows were accepted, and the rows that were not.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ImportReport {
    pub imported: u64,
    #[serde(default)]
    pub errors: Vec<RowError>,
}

impl ImportReport {
    /// Read the import response. Assumed shape: `{"imported": n, "errors": [{"line", "message"}]}`.
    pub fn parse(body: &str) -> Result<Self, String> {
        serde_json::from_str(body).map_err(|e| e.to_string())
    }

    /// The text for the summary line.
    pub fn summary(&self) -> String {
        match self.errors.len() {
            0 => format!("{} rows imported.", self.imported),
            n => format!("{} rows imported, {n} rejected.", self.imported),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_keeps_filters_and_leaves_out_paging() {
        let mut listing = Listing::new();
        listing.go_to_page(3);
        assert_eq!(
            export_path("/crm/accounts", &listing),
            "/crm/accounts/export.csv"
        );
        listing.set_filter("status", "open");
        assert_eq!(
            export_path("/crm/accounts", &listing),
            "/crm/accounts/export.csv?status=open"
        );
    }

    #[test]
    fn the_import_report_lists_rejected_rows() {
        let report = ImportReport::parse(
            r#"{"imported":2,"errors":[{"line":4,"message":"amount is not a number"}]}"#,
        )
        .unwrap();
        assert_eq!(report.errors[0].line, 4);
        assert_eq!(report.summary(), "2 rows imported, 1 rejected.");
    }

    #[test]
    fn an_import_with_no_errors_has_a_clean_summary() {
        let report = ImportReport::parse(r#"{"imported":5}"#).unwrap();
        assert_eq!(report.summary(), "5 rows imported.");
        assert!(ImportReport::parse("not json").is_err());
    }
}
