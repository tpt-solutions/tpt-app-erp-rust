//! The core of TPT App ERP: the shell every domain build shares.
//!
//! The core owns sessions, the erp-server client, exact money handling, shared UI pieces, and the
//! [`app::Module`] contract. A domain is a set of modules. Each module declares its nav links and
//! screens, and the core applies the session and role guards to them.
//!
//! The core never links the server's crates and never reads the server's storage. Every rule that
//! matters is enforced by the server; the app mirrors some of them so a person sees the problem
//! before a request is sent (spec.txt section 0).

pub mod api;
pub mod app;
pub mod auth;
pub mod config;
pub mod events;
pub mod kit;
pub mod lines;
pub mod money;
pub mod ui;
