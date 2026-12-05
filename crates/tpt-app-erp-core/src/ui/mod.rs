//! Shared pieces used by every screen.

use tpt_appfront::prelude::{ContainerBuilder, UITree};

/// A status line that announces itself to assistive technology when it appears.
pub fn alert<Msg: Clone + 'static>(message: &str) -> UITree<Msg> {
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.text(message).aria("role", "alert");
    })
}

/// Shown in place of data while the server has not answered, or cannot be reached.
pub fn not_connected<Msg: Clone + 'static>(what: &str) -> UITree<Msg> {
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, what.to_string());
        c.text("The server connection is not available in this build yet. No data is shown.");
    })
}
