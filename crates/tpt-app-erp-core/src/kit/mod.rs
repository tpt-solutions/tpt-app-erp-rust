//! The shared UI kit (docs/domains/shared-kit.md, K1 to K10). Built once, used by every domain.
//!
//! Each piece is split in two. The logic (paging, filters, pickers, state rules, URLs) is plain
//! Rust and is tested on the host. Where a piece has a view, the view is a small function that
//! returns a `UITree`. K9, the lines editor, is the existing [`crate::lines::Lines`] type.

pub mod conflict;
pub mod csv;
pub mod dates;
pub mod filters;
pub mod form;
pub mod links;
pub mod money_wire;
pub mod paging;
pub mod picker;
pub mod report;
pub mod status;
pub mod virtual_rows;
