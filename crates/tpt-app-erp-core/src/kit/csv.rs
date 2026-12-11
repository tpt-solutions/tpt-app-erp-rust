//! K8: CSV export and import (shared-kit.md), as the server answers them.
//!
//! Export is `GET <route>/export.csv` with the current filters, and it reads every page. The server
//! needs the bearer token, and a plain link cannot send one, so the app fetches the text and offers it
//! as a download: a `data:` link with a `download` name. No file API is needed for that.
//!
//! Import is `POST <route>/import.csv` with the rows as the body. The server parses and validates
//! every row before it writes anything, and a bad file is refused with one 400 message. It does not
//! report per-row errors, so the report is only the count of rows created. Rows are then created one
//! at a time, so a failure part-way through can leave earlier rows stored (the server's own note).

use serde::Deserialize;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use super::paging::Listing;
use crate::auth::pkce::percent_encode;

/// The export path for a list route, with the current filters and sort (from a [`Listing`]).
pub fn export_path(route: &str, listing: &Listing) -> String {
    let query = listing.export_query();
    if query.is_empty() {
        format!("{route}/export.csv")
    } else {
        format!("{route}/export.csv?{query}")
    }
}

/// The export path for a route with the filter values that are set. Paging is left out: the export
/// reads every page.
pub fn export_path_for(route: &str, filters: &[(String, String)]) -> String {
    if filters.is_empty() {
        return format!("{route}/export.csv");
    }
    let query: Vec<String> = filters
        .iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value)))
        .collect();
    format!("{route}/export.csv?{}", query.join("&"))
}

/// The download link for exported CSV text: a `data:` URL the browser saves under `file_name`.
pub fn download_href(text: &str) -> String {
    format!("data:text/csv;charset=utf-8,{}", percent_encode(text))
}

/// The download link as a view.
pub fn export_link<Msg: Clone + 'static>(text: &str, file_name: &str) -> UITree<Msg> {
    let href = download_href(text);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.link(href, "Download CSV").attr("download", file_name);
    })
}

/// The result of an import the server accepted: how many rows it created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ImportReport {
    pub created: u64,
}

impl ImportReport {
    /// Read the import response: `{"created": n}`.
    pub fn parse(body: &str) -> Result<Self, String> {
        serde_json::from_str(body).map_err(|e| e.to_string())
    }

    /// The text for the summary line.
    pub fn summary(&self) -> String {
        match self.created {
            0 => "No rows were created.".to_string(),
            1 => "1 row created.".to_string(),
            n => format!("{n} rows created."),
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
    fn the_export_path_for_set_filters_is_encoded_and_has_no_paging() {
        assert_eq!(
            export_path_for("/ar/customers", &[]),
            "/ar/customers/export.csv"
        );
        let filters = [("name_contains".to_string(), "Ada & Co".to_string())];
        assert_eq!(
            export_path_for("/ar/customers", &filters),
            "/ar/customers/export.csv?name_contains=Ada%20%26%20Co"
        );
    }

    #[test]
    fn the_download_is_a_csv_data_url_with_the_text_encoded() {
        let href = download_href("name,total\nAda,\"1,000\"\n");
        assert!(href.starts_with("data:text/csv;charset=utf-8,"));
        assert!(!href.contains('\n') && !href.contains(' '));
        assert!(href.contains("%2C") && href.contains("%22"));
    }

    #[test]
    fn the_import_report_is_the_count_of_rows_created() {
        let report = ImportReport::parse(r#"{"created":5}"#).unwrap();
        assert_eq!(report.summary(), "5 rows created.");
        assert_eq!(
            ImportReport::parse(r#"{"created":1}"#).unwrap().summary(),
            "1 row created."
        );
        assert_eq!(
            ImportReport::parse(r#"{"created":0}"#).unwrap().summary(),
            "No rows were created."
        );
        assert!(ImportReport::parse("not json").is_err());
    }
}
