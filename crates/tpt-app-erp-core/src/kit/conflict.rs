//! K7: the version conflict on an edit (shared-kit.md).
//!
//! The server answers 412 when the record changed since the form was opened. The form then shows
//! that the record changed, offers a reload, and keeps the user's edits so they can compare.
//!
//! The generic edit screens send `If-Match` with the `ETag` they read the record with (K7), and show
//! this view on a 412. The reload re-reads the record and keeps the user's edits in the form.

use tpt_appfront::prelude::UITree;

use crate::ui;

/// The message shown when a save hits a version conflict.
pub const CONFLICT_MESSAGE: &str =
    "This record changed since you opened it. Your edits are kept below so you can compare.";

/// The conflict notice: the message as an alert, a reload control that keeps the user's edits, and a
/// control that replaces the edits with the server's version. `on_reload` re-reads the record and keeps
/// the edits; `on_use_server` re-reads it and replaces them with the server's values.
pub fn conflict_view<Msg: Clone + 'static>(on_reload: Msg, on_use_server: Msg) -> UITree<Msg> {
    use tpt_appfront::prelude::ContainerBuilder;
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.with(ui::alert(CONFLICT_MESSAGE));
        c.button("Reload the record").on_click(on_reload);
        c.button("Use the server's version (replaces your edits)")
            .on_click(on_use_server);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::ApiError;

    #[test]
    fn a_412_is_the_version_changed_error() {
        assert_eq!(
            ApiError::from_response(412, r#"{"error":"stale"}"#),
            ApiError::VersionChanged
        );
        assert!(ApiError::VersionChanged
            .user_message()
            .contains("changed since you opened it"));
    }

    #[test]
    fn the_conflict_view_builds_for_any_message_type() {
        #[derive(Clone)]
        struct Reload;
        let _tree: UITree<Reload> = conflict_view(Reload, Reload);
    }
}
