# Changelog

All notable changes to `tpt-app-erp-gl` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- `GlModule`, the general-ledger module (`id` `"gl"`), with three nav links and three screens:
  chart of accounts (`/gl`), account balance (`/gl/accounts/:id`) and the journal entry form
  (`/gl/journal/new`, roles `accountant` and `admin`).
- `GlMsg`, the screen messages, applied in `Module::update`.
- Data wiring through `tpt_app_erp_core::api::gl`: the chart of accounts and account balance load
  from the server, and the journal draft posts to it. The module never computes a balance.
- Journal draft checks: a live, advisory balance check and `blocking_reason`, which says why the
  draft cannot post. The server repeats the check.
- Submit guard: a second submit is ignored while a post is in flight.
- Loading, empty, error and ready states on every screen.
- Screen functions `accounts`, `balance` and `journal` for callers that build a view directly.
- Split out of the app package into its own crate, as the first module on the core's `Module`
  trait.
- Host tests for the screens in `tests/gl_screens.rs` and the module's routes and roles in
  `tests/modules.rs`.

### Changed
- Journal leg fields have visible labels, and amount errors are tied to their fields.
- The screens fit narrow (360 px) layouts.
