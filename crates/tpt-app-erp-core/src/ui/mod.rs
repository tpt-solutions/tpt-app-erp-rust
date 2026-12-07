//! Shared pieces used by every screen.

use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// A status line that announces itself to assistive technology when it appears.
pub fn alert<Msg: Clone + 'static>(message: &str) -> UITree<Msg> {
    alert_region(None, message)
}

/// A message in a wrapper element with `role="alert"`. Attributes cannot be set on a text node:
/// the DOM renders it as bare text, so the wrapper is what carries the role and the id.
fn alert_region<Msg: Clone + 'static>(id: Option<&str>, message: &str) -> UITree<Msg> {
    let mut node = UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.text(message.to_string());
    });
    let attrs = &mut node.meta_mut().attrs;
    attrs.push(("role".to_string(), "alert".to_string()));
    if let Some(id) = id {
        attrs.push(("id".to_string(), id.to_string()));
    }
    node
}

/// Text that screen readers announce when it changes (`aria-live="polite"`). Wrapped for the same
/// reason as [`alert`].
pub fn live_text<Msg: Clone + 'static>(message: &str) -> UITree<Msg> {
    let mut node = UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.text(message.to_string());
    });
    node.meta_mut()
        .attrs
        .push(("aria-live".to_string(), "polite".to_string()));
    node
}

/// An error for one field. The field names it with `aria-describedby="id"`, so a screen reader
/// reads it with the field. Page-level errors (server banners) use [`alert`] instead.
pub fn field_error<Msg: Clone + 'static>(id: &str, message: &str) -> UITree<Msg> {
    alert_region(Some(id), message)
}

/// Shown in place of data while the server has not answered, or cannot be reached.
pub fn not_connected<Msg: Clone + 'static>(what: &str) -> UITree<Msg> {
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, what.to_string());
        c.text("The server connection is not available in this build yet. No data is shown.");
    })
}
