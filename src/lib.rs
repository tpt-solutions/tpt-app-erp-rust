//! TPT App ERP: this build of the browser client for tpt-erp-rust's `erp-server`.
//!
//! The shell, the API client, and the money rules live in `tpt-app-erp-core`. Domain screens
//! live in modules (for example `tpt-app-erp-gl`). This crate chooses which modules to ship in
//! [`app::modules`], so a different domain build replaces only that list.
//!
//! Layout follows `spec.txt` section 5.1, as amended by section 5.6.

pub mod app;
pub mod config;

/// Browser entry point. `trunk` loads the wasm module and runs this once.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    console_error_panic_hook::set_once();
    app::mount()
}
