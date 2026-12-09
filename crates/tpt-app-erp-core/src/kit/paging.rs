//! K1 (paged, sortable listing) and K2 (filter state) for CRUD list screens.
//!
//! The list contract (README F2) takes `page`, `per_page`, a sort, and filter fields. Changing a
//! filter resets to page 1 (K2). The listing holds that state and writes the query string.

use std::collections::BTreeMap;

use crate::auth::pkce::percent_encode;

/// The default page size (README F2).
pub const DEFAULT_PER_PAGE: u32 = 20;
/// The largest page size a request may ask for (README F2).
pub const MAX_PER_PAGE: u32 = 1000;
/// Above this many rows, a table switches to virtual scrolling (spec 13). Not built yet; the
/// threshold is here so every table uses the same number.
pub const VIRTUAL_SCROLL_ABOVE: usize = 200;

/// Which page of a list is shown, and how many rows a page holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paging {
    page: u32,
    per_page: u32,
}

impl Paging {
    /// Page `page` (from 1) with `per_page` rows. Out-of-range values are brought into range:
    /// the page is at least 1, and the page size is between 1 and [`MAX_PER_PAGE`], with 0
    /// taking the default.
    pub fn new(page: u32, per_page: u32) -> Self {
        let per_page = match per_page {
            0 => DEFAULT_PER_PAGE,
            n => n.min(MAX_PER_PAGE),
        };
        Self {
            page: page.max(1),
            per_page,
        }
    }

    pub fn page(&self) -> u32 {
        self.page
    }

    pub fn per_page(&self) -> u32 {
        self.per_page
    }

    /// The number of pages for `total` rows. An empty list still has one page.
    pub fn total_pages(&self, total: u64) -> u32 {
        let per_page = u64::from(self.per_page);
        let pages = total.div_ceil(per_page).max(1);
        u32::try_from(pages).unwrap_or(u32::MAX)
    }

    pub fn has_previous(&self) -> bool {
        self.page > 1
    }

    pub fn has_next(&self, total: u64) -> bool {
        self.page < self.total_pages(total)
    }

    /// The same page size, on page `page`. Clamped to at least 1.
    pub fn go_to(self, page: u32) -> Self {
        Self {
            page: page.max(1),
            ..self
        }
    }
}

impl Default for Paging {
    fn default() -> Self {
        Self::new(1, DEFAULT_PER_PAGE)
    }
}

/// The direction of a sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ascending,
    Descending,
}

/// A sort on one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sort {
    pub key: String,
    pub direction: Direction,
}

/// The state of one list screen: the page, the sort, and the filter values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    paging: Paging,
    sort: Option<Sort>,
    filters: BTreeMap<String, String>,
}

impl Listing {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn paging(&self) -> Paging {
        self.paging
    }

    pub fn sort(&self) -> Option<&Sort> {
        self.sort.as_ref()
    }

    pub fn filter(&self, name: &str) -> Option<&str> {
        self.filters.get(name).map(String::as_str)
    }

    /// Move to another page.
    pub fn go_to_page(&mut self, page: u32) {
        self.paging = self.paging.go_to(page);
    }

    /// Set a filter. Blank values remove the filter. Any change resets to page 1 (K2).
    pub fn set_filter(&mut self, name: &str, value: &str) {
        let value = value.trim();
        if value.is_empty() {
            self.filters.remove(name);
        } else {
            self.filters.insert(name.to_string(), value.to_string());
        }
        self.paging = self.paging.go_to(1);
    }

    /// Sort by `key`. Choosing the sorted column again flips its direction. Sorting keeps the
    /// current page, so a user who sorts on page 3 stays on page 3.
    pub fn sort_by(&mut self, key: &str) {
        let direction = match &self.sort {
            Some(current) if current.key == key && current.direction == Direction::Ascending => {
                Direction::Descending
            }
            _ => Direction::Ascending,
        };
        self.sort = Some(Sort {
            key: key.to_string(),
            direction,
        });
    }

    /// The query string for the list request: `page`, `per_page`, `sort` (a leading `-` means
    /// descending), then each filter as `name=value`, in name order.
    pub fn query(&self) -> String {
        let mut pairs = vec![
            format!("page={}", self.paging.page()),
            format!("per_page={}", self.paging.per_page()),
        ];
        if let Some(sort) = &self.sort {
            let prefix = match sort.direction {
                Direction::Ascending => "",
                Direction::Descending => "-",
            };
            pairs.push(format!(
                "sort={}",
                percent_encode(&format!("{prefix}{}", sort.key))
            ));
        }
        pairs.extend(
            self.filters
                .iter()
                .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value))),
        );
        pairs.join("&")
    }

    /// The query string for an export (K8). Exports read every page, so paging is left out and
    /// the filters and sort still apply.
    pub fn export_query(&self) -> String {
        let mut pairs = Vec::new();
        if let Some(sort) = &self.sort {
            let prefix = match sort.direction {
                Direction::Ascending => "",
                Direction::Descending => "-",
            };
            pairs.push(format!(
                "sort={}",
                percent_encode(&format!("{prefix}{}", sort.key))
            ));
        }
        pairs.extend(
            self.filters
                .iter()
                .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value))),
        );
        pairs.join("&")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_size_defaults_and_is_capped() {
        assert_eq!(Paging::default().per_page(), 20);
        assert_eq!(Paging::new(1, 0).per_page(), 20);
        assert_eq!(Paging::new(1, 5000).per_page(), 1000);
        assert_eq!(Paging::new(0, 10).page(), 1);
    }

    #[test]
    fn total_pages_counts_partial_pages_and_never_drops_to_zero() {
        let paging = Paging::new(1, 20);
        assert_eq!(paging.total_pages(0), 1);
        assert_eq!(paging.total_pages(20), 1);
        assert_eq!(paging.total_pages(21), 2);
        assert_eq!(paging.total_pages(41), 3);
    }

    #[test]
    fn previous_and_next_follow_the_page() {
        let first = Paging::new(1, 20);
        assert!(!first.has_previous());
        assert!(first.has_next(25));
        assert!(!first.has_next(20));
        let last = first.go_to(2);
        assert!(last.has_previous());
        assert!(!last.has_next(25));
    }

    #[test]
    fn a_filter_change_resets_to_page_one() {
        let mut listing = Listing::new();
        listing.go_to_page(4);
        listing.set_filter("status", "open");
        assert_eq!(listing.paging().page(), 1);
        assert_eq!(listing.filter("status"), Some("open"));
    }

    #[test]
    fn blank_filter_values_remove_the_filter() {
        let mut listing = Listing::new();
        listing.set_filter("name", "  acme ");
        assert_eq!(listing.filter("name"), Some("acme"));
        listing.set_filter("name", "   ");
        assert_eq!(listing.filter("name"), None);
    }

    #[test]
    fn sorting_the_same_column_flips_its_direction_and_keeps_the_page() {
        let mut listing = Listing::new();
        listing.go_to_page(3);
        listing.sort_by("name");
        assert_eq!(listing.sort().unwrap().direction, Direction::Ascending);
        listing.sort_by("name");
        assert_eq!(listing.sort().unwrap().direction, Direction::Descending);
        listing.sort_by("code");
        assert_eq!(listing.sort().unwrap().direction, Direction::Ascending);
        assert_eq!(listing.paging().page(), 3);
    }

    #[test]
    fn query_has_paging_sort_and_filters() {
        let mut listing = Listing::new();
        listing.sort_by("name");
        listing.sort_by("name");
        listing.set_filter("name", "a&b");
        listing.set_filter("code", "10");
        assert_eq!(
            listing.query(),
            "page=1&per_page=20&sort=-name&code=10&name=a%26b"
        );
    }

    #[test]
    fn export_query_leaves_out_paging() {
        let mut listing = Listing::new();
        listing.go_to_page(2);
        listing.set_filter("status", "open");
        assert_eq!(listing.export_query(), "status=open");
    }
}
