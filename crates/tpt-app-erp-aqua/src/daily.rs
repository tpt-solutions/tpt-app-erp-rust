//! The daily round (`/aqua/daily`): for each batch, record the feed given, the deaths, and a weighed sample. Each
//! entry posts to the batch's own route: `POST /aqua/batches/{id}/feed` (`kilograms`), `/mortality` (`count`) and
//! `/sample` (`count`, `mean_weight_g`). The server checks the live count and the batch's state; its refusal text
//! is shown as sent. The screen checks that each number is a number before it is sent. After an accepted entry the
//! batch list reloads, so the counts on screen stay current.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who records the daily round. Mirrors the server's `TECH_ROLES` for `aqua`.
pub const DAILY_ROLES: &[&str] = &["technician", "farm_manager", "admin"];

/// One batch on the round. Only the fields the round shows are read.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batch {
    pub id: Value,
    pub species: String,
    pub count: u64,
    pub mean_weight_g: Value,
    pub status: Value,
}

/// The batch list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Batches {
    pub batches: Vec<Batch>,
}

/// Which of a batch's three entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Feed,
    Mortality,
    SampleCount,
    SampleMean,
}

/// What a batch's entry boxes hold as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    pub feed: String,
    pub mortality: String,
    pub sample_count: String,
    pub sample_mean: String,
}

/// Which record a submit sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Feed,
    Mortality,
    Sample,
}

/// What the last record said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum DailyMsg {
    /// Load the batches (`GET /aqua/batches`).
    Load,
    /// A box changed.
    Typed {
        batch: String,
        entry: Entry,
        text: String,
    },
    /// Send one record for a batch.
    Record { batch: String, record: Record },
}

/// The per-app state of the daily round.
pub struct DailyState {
    pub batches: Rc<Report<Batches>>,
    pub typed: Signal<HashMap<String, Typed>>,
    pub post: Signal<Post>,
}

impl Default for DailyState {
    fn default() -> Self {
        Self {
            batches: Rc::new(Report::default()),
            typed: Signal::new(HashMap::new()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The daily round module at `/aqua/daily`.
pub struct DailyModule;

impl Module for DailyModule {
    fn id(&self) -> &'static str {
        "aqua-daily"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Daily round",
            "/aqua/daily",
            Access::Roles(DAILY_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/aqua/daily",
            Access::Roles(DAILY_ROLES),
            move |_: &Params| screen(&daily_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<DailyMsg>() else {
            return Update::Ignored;
        };
        match message {
            DailyMsg::Load => load(state),
            DailyMsg::Typed { batch, entry, text } => {
                let st = daily_of(state);
                let mut typed = st.typed.get();
                let slot = typed.entry(batch.clone()).or_default();
                match entry {
                    Entry::Feed => slot.feed = text.clone(),
                    Entry::Mortality => slot.mortality = text.clone(),
                    Entry::SampleCount => slot.sample_count = text.clone(),
                    Entry::SampleMean => slot.sample_mean = text.clone(),
                }
                st.typed.set(typed);
            }
            DailyMsg::Record { batch, record } => record_for(state, batch, *record),
        }
        Update::Stay
    }
}

/// The daily round state of this app.
pub fn daily_of(state: &AppState) -> Rc<DailyState> {
    state.module_state::<DailyState>()
}

pub fn load(state: &AppState) {
    Report::load(&daily_of(state).batches, state, "/aqua/batches", decode);
}

/// Check the typed boxes for one record and build its path and body. A box that is not a number is refused here,
/// with the message the screen shows, and nothing is sent.
pub fn request_for(batch: &str, record: Record, typed: &Typed) -> Result<(String, Value), String> {
    let base = format!("/aqua/batches/{}", percent_encode(batch));
    match record {
        Record::Feed => {
            let kg = typed.feed.trim();
            if kg.is_empty() || kg.parse::<f64>().is_err() {
                return Err("Enter the feed in kilograms as a number.".into());
            }
            Ok((format!("{base}/feed"), json!({ "kilograms": kg })))
        }
        Record::Mortality => {
            let count: u32 = typed
                .mortality
                .trim()
                .parse()
                .map_err(|_| "Enter the number of deaths as a whole number.".to_string())?;
            Ok((format!("{base}/mortality"), json!({ "count": count })))
        }
        Record::Sample => {
            let count: u32 = typed
                .sample_count
                .trim()
                .parse()
                .map_err(|_| "Enter the sample count as a whole number.".to_string())?;
            let mean = typed.sample_mean.trim();
            if mean.is_empty() || mean.parse::<f64>().is_err() {
                return Err("Enter the sample mean weight in grams as a number.".into());
            }
            Ok((
                format!("{base}/sample"),
                json!({ "count": count, "mean_weight_g": mean }),
            ))
        }
    }
}

fn record_for(state: &AppState, batch: &str, record: Record) {
    let st = daily_of(state);
    let typed = st.typed.get().get(batch).cloned().unwrap_or_default();
    let (path, body) = match request_for(batch, record, &typed) {
        Ok(request) => request,
        Err(message) => {
            st.post.set(Post::Failed(message));
            return;
        }
    };
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let label = match record {
        Record::Feed => "feed",
        Record::Mortality => "deaths",
        Record::Sample => "sample",
    };
    call_server(
        state,
        Method::Post,
        path,
        Some(body.to_string()),
        move |result| match result {
            Ok(_) => {
                post.set(Post::Done(format!("Recorded the {label}.")));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The daily round body: each batch with its three entries.
pub fn screen(st: &DailyState) -> UITree<Msg> {
    let slot = st.batches.slot.get();
    let typed = st.typed.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Daily round".to_string());
        c.text(
            "Feed, deaths and samples for each batch. Each entry is sent on its own.".to_string(),
        );
        c.button("Load batches").on_click(msg(DailyMsg::Load));
        match &slot {
            Slot::Ready(list) if list.batches.is_empty() => {
                c.text("No batches yet.".to_string());
            }
            Slot::Ready(list) => {
                for batch in &list.batches {
                    let id = plain(&batch.id);
                    let mine = typed.get(&id).cloned().unwrap_or_default();
                    c.heading(3, format!("Batch {id}, {}", batch.species));
                    c.text(format!(
                        "{} fish alive, mean {} g, {}.",
                        batch.count,
                        plain(&batch.mean_weight_g),
                        plain(&batch.status)
                    ));
                    field(c, &id, Entry::Feed, "Feed (kg)", &mine.feed);
                    let feed = c
                        .button(format!("Record feed for batch {id}"))
                        .on_click(msg(DailyMsg::Record {
                            batch: id.clone(),
                            record: Record::Feed,
                        }));
                    if in_flight {
                        feed.attr("disabled", "disabled");
                    }
                    field(c, &id, Entry::Mortality, "Deaths", &mine.mortality);
                    let deaths = c
                        .button(format!("Record deaths for batch {id}"))
                        .on_click(msg(DailyMsg::Record {
                            batch: id.clone(),
                            record: Record::Mortality,
                        }));
                    if in_flight {
                        deaths.attr("disabled", "disabled");
                    }
                    field(
                        c,
                        &id,
                        Entry::SampleCount,
                        "Sample count",
                        &mine.sample_count,
                    );
                    field(
                        c,
                        &id,
                        Entry::SampleMean,
                        "Sample mean weight (g)",
                        &mine.sample_mean,
                    );
                    let sample = c
                        .button(format!("Record sample for batch {id}"))
                        .on_click(msg(DailyMsg::Record {
                            batch: id.clone(),
                            record: Record::Sample,
                        }));
                    if in_flight {
                        sample.attr("disabled", "disabled");
                    }
                }
            }
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        match post {
            Post::Idle | Post::InFlight => {}
            Post::Done(text) => {
                c.with(ui::live_text(&text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

fn field(c: &mut ContainerBuilder<Msg>, batch: &str, entry: Entry, label: &str, value: &str) {
    let batch = batch.to_string();
    c.input(value.to_string())
        .aria("label", format!("{label} for batch {batch}"))
        .on_input(move |text| {
            msg(DailyMsg::Typed {
                batch: batch.clone(),
                entry,
                text,
            })
        });
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: DailyMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Batches, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_batch_list_decodes_each_batch() {
        let text = r#"{"batches":[{"id":"b1","species":"Atlantic salmon","count":4800,"mean_weight_g":"312.5","status":"growing"}]}"#;
        let list = decode(text).expect("the server shape decodes");
        assert_eq!(list.batches[0].count, 4800);
        assert_eq!(plain(&list.batches[0].mean_weight_g), "312.5");
    }

    #[test]
    fn a_feed_entry_is_sent_to_the_feed_route_as_kilograms() {
        let typed = Typed {
            feed: " 12.5 ".into(),
            ..Typed::default()
        };
        let (path, body) = request_for("b1", Record::Feed, &typed).expect("a number is sent");
        assert_eq!(path, "/aqua/batches/b1/feed");
        assert_eq!(body, json!({ "kilograms": "12.5" }));
    }

    #[test]
    fn a_mortality_must_be_a_whole_number_and_nothing_is_sent_otherwise() {
        let typed = Typed {
            mortality: "two".into(),
            ..Typed::default()
        };
        assert!(request_for("b1", Record::Mortality, &typed).is_err());
        let typed = Typed {
            mortality: "2".into(),
            ..Typed::default()
        };
        let (path, body) = request_for("b1", Record::Mortality, &typed).expect("sent");
        assert_eq!(path, "/aqua/batches/b1/mortality");
        assert_eq!(body, json!({ "count": 2 }));
    }

    #[test]
    fn a_sample_needs_a_count_and_a_mean_weight() {
        let typed = Typed {
            sample_count: "30".into(),
            sample_mean: "".into(),
            ..Typed::default()
        };
        assert!(request_for("b1", Record::Sample, &typed).is_err());
        let typed = Typed {
            sample_count: "30".into(),
            sample_mean: "310".into(),
            ..Typed::default()
        };
        let (path, body) = request_for("b1", Record::Sample, &typed).expect("sent");
        assert_eq!(path, "/aqua/batches/b1/sample");
        assert_eq!(body, json!({ "count": 30, "mean_weight_g": "310" }));
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
