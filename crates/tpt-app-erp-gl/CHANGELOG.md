# Changelog

All notable changes to `tpt-app-erp-gl` are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- `GlModule`, the general-ledger module (`id` `"gl"`), with three nav links and three screens:
  chart of accounts (`/gl`), account balance (`/gl/accounts/:id`) and the journal entry form
  (`/gl/journal/new`, roles `accountant` and `admin`).
- Screen functions `accounts`, `balance` and `journal`. They return frames only.
- Split out of the app package into its own crate, as the first module on the core's `Module`
  trait. Uses `NavLink::new`.

### Not yet
- Screens are not wired to `tpt_app_erp_core::api::gl`. Until they are, the GL screens show frames.
