//! Checks that `tpt-app-erp.toml` reaches the build: the enabled modules, the nav labels and the
//! names. The file itself is validated by `build.rs`, which fails the build on a bad value.

use tpt_app_erp_rust::app::{initial_state, modules};
use tpt_app_erp_rust::config;

#[test]
fn the_build_ships_exactly_the_enabled_modules_in_order() {
    let ids: Vec<&str> = modules().iter().map(|m| m.id()).collect();
    assert_eq!(ids, config::ENABLED_MODULES);
}

#[test]
fn nav_labels_come_from_the_config() {
    let links: Vec<_> = modules().iter().flat_map(|m| m.nav()).collect();
    assert!(!links.is_empty(), "the GL module contributes nav links");
    for link in &links {
        if let Some((_, label)) = config::NAV_LABELS.iter().find(|(p, _)| *p == link.path) {
            assert_eq!(link.label, *label, "label for {}", link.path);
        }
    }
    // Every configured override names a link some module actually has. A stale override would
    // otherwise be silently ignored.
    for (path, _) in config::NAV_LABELS {
        assert!(
            links.iter().any(|l| l.path == *path),
            "nav_labels key {path} matches no module link"
        );
    }
}

#[test]
fn the_names_reach_the_starting_state() {
    let state = initial_state();
    assert_eq!(state.app_name, config::APP_NAME);
    assert_eq!(state.header_text, config::HEADER_TEXT);
    assert!(!config::APP_NAME.trim().is_empty());
}
