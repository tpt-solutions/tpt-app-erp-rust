//! Where the session lives while the app runs.
//!
//! Memory only, by decision (spec section 6.4). A page reload signs the user out. The token is
//! never written to `localStorage` or `sessionStorage`, so script running on the page cannot read
//! it from storage after the fact.

use std::rc::Rc;

use tpt_appfront::prelude::Store;

use super::Session;

/// The one session for the running app, observable so views can react to sign-in and sign-out.
#[derive(Clone)]
#[non_exhaustive]
pub struct SessionStore {
    inner: Rc<Store<Option<Session>>>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(Store::new(None)),
        }
    }

    /// The current session, if any. Returns a clone; the token is copied, not shared.
    pub fn current(&self) -> Option<Session> {
        self.inner.get()
    }

    pub fn sign_in(&self, session: Session) {
        self.inner.set(Some(session));
    }

    pub fn sign_out(&self) {
        self.inner.set(None);
    }

    /// The underlying store, for subscriptions.
    pub fn store(&self) -> &Store<Option<Session>> {
        &self.inner
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}
