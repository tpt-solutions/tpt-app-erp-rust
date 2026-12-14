//! The job log (`/fsm/jobs/:id/log`): the time a technician spent on site and the parts they used on one job.
//! The server reads nothing here; it takes `POST /fsm/jobs/{id}/time` with `{start, end}` and
//! `POST /fsm/jobs/{id}/parts` with `{sku, quantity, unit_price, unit_cost}`. The screen checks the form before it
//! sends anything: a time is `YYYY-MM-DDTHH:MM:SS`, the end is after the start, a part has a SKU, a positive quantity
//! and non-negative money. The server's refusals (a closed period, a job not on site) are shown as sent. The screen
//! keeps the typed values after a refusal, and clears the part fields after a part is accepted.

use std::any::Any;
use std::rc::Rc;

use serde_json::json;
use tpt_app_erp_core::api::Method;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::dates::{format_ymd, parse_ymd};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may log time and parts. Mirrors the server's technician roles for the job routes.
pub const LOG_ROLES: &[&str] = &["technician", "dispatcher", "admin"];

/// The log form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogDraft {
    pub start: String,
    pub end: String,
    pub sku: String,
    pub quantity: String,
    pub unit_price: String,
    pub unit_cost: String,
    pub signature: String,
}

/// What the last log action said.
#[derive(Clone, Debug, PartialEq)]
pub enum LogPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum LogMsg {
    /// A form box changed. `field` is one of the [`LogDraft`] field names.
    Typed { field: &'static str, text: String },
    /// Record the time in the form against this job.
    Time { id: String },
    /// Record the part in the form against this job.
    Part { id: String },
    /// Store the sign-off reference in the form against this job.
    Signoff { id: String },
}

/// The per-app state of the job log.
pub struct LogState {
    pub job: Signal<String>,
    pub draft: Signal<LogDraft>,
    pub post: Signal<LogPost>,
}

impl Default for LogState {
    fn default() -> Self {
        Self {
            job: Signal::new(String::new()),
            draft: Signal::new(LogDraft::default()),
            post: Signal::new(LogPost::Idle),
        }
    }
}

/// The job log module at `/fsm/jobs/:id/log`. Reached from the handheld job list.
pub struct LogModule;

impl Module for LogModule {
    fn id(&self) -> &'static str {
        "fsm-job-log"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/fsm/jobs/:id/log",
            Access::Roles(LOG_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&log_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<LogMsg>() else {
            return Update::Ignored;
        };
        let st = log_of(state);
        match message {
            LogMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                let slot = match *field {
                    "start" => &mut draft.start,
                    "end" => &mut draft.end,
                    "sku" => &mut draft.sku,
                    "quantity" => &mut draft.quantity,
                    "unit_price" => &mut draft.unit_price,
                    "signature" => &mut draft.signature,
                    _ => &mut draft.unit_cost,
                };
                *slot = text.clone();
                st.draft.set(draft);
            }
            LogMsg::Time { id } => match time_request(&st.draft.get()) {
                Ok(body) => send(state, id, "time", body, "Recorded the time on site."),
                Err(message) => st.post.set(LogPost::Failed(message)),
            },
            LogMsg::Part { id } => match part_request(&st.draft.get()) {
                Ok(body) => send(state, id, "parts", body, "Recorded the part."),
                Err(message) => st.post.set(LogPost::Failed(message)),
            },
            LogMsg::Signoff { id } => match signoff_request(&st.draft.get()) {
                Ok(body) => send(state, id, "signoff", body, "Recorded the sign-off."),
                Err(message) => st.post.set(LogPost::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The job log state of this app.
pub fn log_of(state: &AppState) -> Rc<LogState> {
    state.module_state::<LogState>()
}

/// Post one entry against the job. The form's part fields are cleared only when the server accepts a part.
fn send(state: &AppState, id: &str, what: &'static str, body: String, done: &'static str) {
    let st = log_of(state);
    st.post.set(LogPost::InFlight);
    let post = st.post.clone();
    let draft = st.draft.clone();
    let path = format!("/fsm/jobs/{}/{what}", percent_encode(id));
    call_server(
        state,
        Method::Post,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                if what == "parts" {
                    let mut current = draft.get();
                    current.sku.clear();
                    current.quantity.clear();
                    current.unit_price.clear();
                    current.unit_cost.clear();
                    draft.set(current);
                }
                post.set(LogPost::Done(done.into()));
            }
            Err(error) => post.set(LogPost::Failed(error.user_message())),
        },
    );
}

/// A date and time as the server reads it, `YYYY-MM-DDTHH:MM:SS`, or `None` when it is not one. The date is written
/// back in the same form so that two stamps compare in time order as text.
pub fn stamp(text: &str) -> Option<String> {
    let (day, time) = text.trim().split_once('T')?;
    let day = format_ymd(parse_ymd(day)?);
    let fields: Vec<&str> = time.split(':').collect();
    if fields.len() != 3
        || fields
            .iter()
            .any(|f| f.len() != 2 || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let (h, m, s): (u32, u32, u32) = (
        fields[0].parse().ok()?,
        fields[1].parse().ok()?,
        fields[2].parse().ok()?,
    );
    if h > 23 || m > 59 || s > 59 {
        return None;
    }
    Some(format!("{day}T{h:02}:{m:02}:{s:02}"))
}

/// Check the time on site and build the body: `{start, end}`. The end must be after the start.
pub fn time_request(draft: &LogDraft) -> Result<String, String> {
    let start = stamp(&draft.start).ok_or_else(|| {
        "Enter the start as YYYY-MM-DDTHH:MM:SS, for example 2026-12-15T09:00:00.".to_string()
    })?;
    let end = stamp(&draft.end).ok_or_else(|| {
        "Enter the end as YYYY-MM-DDTHH:MM:SS, for example 2026-12-15T11:30:00.".to_string()
    })?;
    if end <= start {
        return Err("The end must be after the start.".into());
    }
    Ok(json!({ "start": start, "end": end }).to_string())
}

/// Check the part and build the body: a SKU, a positive quantity and non-negative money, each money as the server's
/// `{amount, currency}` object in USD.
pub fn part_request(draft: &LogDraft) -> Result<String, String> {
    let sku = draft.sku.trim();
    if sku.is_empty() {
        return Err("Enter the part's SKU.".into());
    }
    let quantity = draft.quantity.trim();
    match quantity.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => {}
        _ => return Err("Enter the quantity as a positive number.".into()),
    }
    let price = money_field(&draft.unit_price, "unit price")?;
    let cost = money_field(&draft.unit_cost, "unit cost")?;
    Ok(json!({
        "sku": sku,
        "quantity": quantity,
        "unit_price": { "amount": price, "currency": "USD" },
        "unit_cost": { "amount": cost, "currency": "USD" },
    })
    .to_string())
}

/// Check the sign-off reference and build the body `{signature}`. The server takes a reference of up to 200
/// characters to the customer's signature or photo; the app keeps no media.
pub fn signoff_request(draft: &LogDraft) -> Result<String, String> {
    let reference = draft.signature.trim();
    if reference.is_empty() {
        return Err("Enter the reference to the customer's signature or photo.".into());
    }
    if reference.chars().count() > 200 {
        return Err("The sign-off reference is at most 200 characters.".into());
    }
    Ok(json!({ "signature": reference }).to_string())
}

fn money_field(text: &str, label: &str) -> Result<String, String> {
    let text = text.trim();
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() && value >= 0.0 => Ok(text.to_string()),
        _ => Err(format!("Enter the {label} as a number, zero or more.")),
    }
}

/// The job log screen for the job in the route: the time and part boxes and their send buttons.
pub fn screen(st: &LogState, id: &str) -> UITree<Msg> {
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, LogPost::InFlight);
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, format!("Log for job {id}"));
        c.text("Record the time you were on site, and each part you used. Times are YYYY-MM-DDTHH:MM:SS.".to_string());
        c.heading(3, "Time on site".to_string());
        typed_box(c, "start", "Start", &draft.start);
        typed_box(c, "end", "End", &draft.end);
        let time = c
            .button("Record time")
            .on_click(msg(LogMsg::Time { id: id.clone() }));
        if in_flight {
            time.attr("disabled", "disabled");
        }
        c.heading(3, "Part used".to_string());
        typed_box(c, "sku", "Part SKU", &draft.sku);
        typed_box(c, "quantity", "Quantity", &draft.quantity);
        typed_box(c, "unit_price", "Unit price (USD)", &draft.unit_price);
        typed_box(c, "unit_cost", "Unit cost (USD)", &draft.unit_cost);
        let part = c
            .button("Record part")
            .on_click(msg(LogMsg::Part { id: id.clone() }));
        if in_flight {
            part.attr("disabled", "disabled");
        }
        c.heading(3, "Customer sign-off".to_string());
        typed_box(
            c,
            "signature",
            "Signature or photo reference",
            &draft.signature,
        );
        let signoff = c
            .button("Record sign-off")
            .on_click(msg(LogMsg::Signoff { id: id.clone() }));
        if in_flight {
            signoff.attr("disabled", "disabled");
        }
        match post {
            LogPost::Idle | LogPost::InFlight => {}
            LogPost::Done(text) => {
                c.with(ui::live_text(&text));
            }
            LogPost::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

fn typed_box(c: &mut ContainerBuilder<Msg>, field: &'static str, label: &str, value: &str) {
    c.input(value.to_string())
        .aria("label", label)
        .on_input(move |text| msg(LogMsg::Typed { field, text }));
}

fn msg(message: LogMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(start: &str, end: &str) -> LogDraft {
        LogDraft {
            start: start.into(),
            end: end.into(),
            ..LogDraft::default()
        }
    }

    #[test]
    fn a_stamp_is_checked_and_written_back_in_full() {
        assert_eq!(
            stamp("2026-12-15T09:00:00").as_deref(),
            Some("2026-12-15T09:00:00")
        );
        assert_eq!(
            stamp(" 2026-12-15T09:05:07 ").as_deref(),
            Some("2026-12-15T09:05:07")
        );
        assert_eq!(stamp("2026-12-15 09:00:00"), None, "the separator is T");
        assert_eq!(stamp("2026-12-15T9:00:00"), None, "hours have two digits");
        assert_eq!(stamp("2026-12-15T24:00:00"), None);
        assert_eq!(stamp("2026-12-15T09:60:00"), None);
    }

    #[test]
    fn the_end_must_be_after_the_start() {
        let body = time_request(&draft("2026-12-15T09:00:00", "2026-12-15T11:30:00")).unwrap();
        assert_eq!(
            body,
            r#"{"end":"2026-12-15T11:30:00","start":"2026-12-15T09:00:00"}"#
        );
        assert_eq!(
            time_request(&draft("2026-12-15T11:00:00", "2026-12-15T09:00:00")).unwrap_err(),
            "The end must be after the start."
        );
        assert!(time_request(&draft("", "2026-12-15T09:00:00"))
            .unwrap_err()
            .contains("start"));
    }

    #[test]
    fn a_sign_off_needs_a_reference_of_at_most_200_characters() {
        let mut form = LogDraft::default();
        assert!(signoff_request(&form).unwrap_err().contains("reference"));
        form.signature = "photo-8841".into();
        assert_eq!(
            signoff_request(&form).unwrap(),
            r#"{"signature":"photo-8841"}"#
        );
        form.signature = "x".repeat(201);
        assert!(signoff_request(&form).unwrap_err().contains("200"));
    }

    #[test]
    fn a_part_needs_a_sku_a_positive_quantity_and_money() {
        let mut part = LogDraft {
            sku: "PUMP-2".into(),
            quantity: "2".into(),
            unit_price: "120.00".into(),
            unit_cost: "80".into(),
            ..LogDraft::default()
        };
        let body: serde_json::Value = serde_json::from_str(&part_request(&part).unwrap()).unwrap();
        assert_eq!(body["sku"], "PUMP-2");
        assert_eq!(body["unit_price"]["amount"], "120.00");
        assert_eq!(body["unit_cost"]["currency"], "USD");

        part.quantity = "0".into();
        assert!(part_request(&part).unwrap_err().contains("quantity"));
        part.quantity = "2".into();
        part.unit_cost = "-1".into();
        assert!(part_request(&part).unwrap_err().contains("unit cost"));
        part.unit_cost = "80".into();
        part.sku = " ".into();
        assert!(part_request(&part).unwrap_err().contains("SKU"));
    }
}
