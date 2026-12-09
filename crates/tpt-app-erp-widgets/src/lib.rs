//! Optional widgets for domain modules (spec 5.1, kit K11 to K15).
//!
//! The core kit (K1 to K10) lives in `tpt-app-erp-core`. These widgets are specific enough that
//! only some domains need them, so they sit in their own crate and a module opts in by depending
//! on it. A module that does not need a widget does not pull it in.
//!
//! Status:
//! - K11 scale and weight entry ([`scale`]), K12 trace tree ([`lineage`]), K13 booking grid
//!   ([`booking`]) and K14 time series ([`series`]) are built as logic, tested on the host.
//! - K14 has no drawn chart yet: AppFront has no SVG element. It gives the table and the scaled
//!   coordinates a drawing would use.
//! - K15 rate card editor ([`rate_card`]): wire model, draft editor and local checks, preview
//!   request and breakdown, rules and breakdown views. The editor screens are in [`rates_module`]
//!   (module `rates`), which a build ships by listing `"rates"` in `enabled_modules`.
//!
//! Each widget depends on `tpt-app-erp-core` only, the same rule as the domain modules.

pub mod booking;
pub mod lineage;
pub mod rate_card;
pub mod rates_module;
pub mod scale;
pub mod series;
