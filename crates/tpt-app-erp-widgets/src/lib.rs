//! Optional widgets for domain modules (spec 5.1, kit K11 to K15).
//!
//! The core kit (K1 to K10) lives in `tpt-app-erp-core`. These widgets are specific enough that
//! only some domains need them, so they sit in their own crate and a module opts in by depending
//! on it. A module that does not need a widget does not pull it in.
//!
//! Status: the crate is in place. No widget is built yet. Planned, in build order:
//! - K15 rate card editor, first (needs the rate-card ask A34 on the server);
//! - K11 scale ticket, K12 lot trace, K13 booking grid, K14 time series.
//!
//! Each widget depends on `tpt-app-erp-core` only, the same rule as the domain modules.
