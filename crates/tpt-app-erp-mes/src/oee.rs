//! The machine OEE screen (`/mes/machines/:id/oee`): the availability, performance, quality and OEE of a machine's latest
//! run, and a form to record a new run. The server reads `GET /mes/machines/{id}/oee` (404 until a run is recorded) and
//! takes `PUT /mes/machines/{id}/run` with the run's inputs; the latest run replaces the one before it. The screen checks
//! the inputs before it sends anything: the planned time is positive, the run time and ideal cycle time are not negative,
//! and the good count is no more than the total. Operators record runs; everyone with a plant role reads the figures.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::json;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::unit::{roles_of, UNIT_ROLES};

/// The four factors of a machine's OEE, each from 0 to 1 as the server computes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Oee {
    pub availability: f64,
    pub performance: f64,
    pub quality: f64,
    pub oee: f64,
}

/// The run form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunDraft {
    pub planned: String,
    pub run: String,
    pub ideal: String,
    pub total: String,
    pub good: String,
}

/// What the last recorded run said.
#[derive(Clone, Debug, PartialEq)]
pub enum RunPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum OeeMsg {
    /// Load the figures of this machine id.
    Load(String),
    /// A form box changed. `field` is `planned`, `run`, `ideal`, `total` or `good`.
    Typed { field: &'static str, text: String },
    /// Record the run in the form for this machine, then read the figures again.
    Record { machine: String },
}

/// The per-app state of the OEE screen.
pub struct OeeState {
    pub machine: Signal<String>,
    pub oee: Rc<Report<Oee>>,
    pub draft: Signal<RunDraft>,
    pub post: Signal<RunPost>,
}

impl Default for OeeState {
    fn default() -> Self {
        Self {
            machine: Signal::new(String::new()),
            oee: Rc::new(Report::default()),
            draft: Signal::new(RunDraft::default()),
            post: Signal::new(RunPost::Idle),
        }
    }
}

/// The OEE module at `/mes/machines/:id/oee`. Reached from a machine, so it has no nav link of its own.
pub struct OeeModule;

impl Module for OeeModule {
    fn id(&self) -> &'static str {
        "mes-oee"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/mes/machines/:id/oee",
            Access::Roles(UNIT_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                let can_record = roles_of(&screen_state).operate;
                screen(&oee_of(&screen_state), &id, can_record)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<OeeMsg>() else {
            return Update::Ignored;
        };
        let st = oee_of(state);
        match message {
            OeeMsg::Load(id) => {
                st.machine.set(id.clone());
                load(state, id);
            }
            OeeMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                let slot = match *field {
                    "planned" => &mut draft.planned,
                    "run" => &mut draft.run,
                    "ideal" => &mut draft.ideal,
                    "total" => &mut draft.total,
                    _ => &mut draft.good,
                };
                *slot = text.clone();
                st.draft.set(draft);
            }
            OeeMsg::Record { machine } => match run_request(&st.draft.get()) {
                Ok(body) => record(state, machine, body),
                Err(message) => st.post.set(RunPost::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The OEE state of this app.
pub fn oee_of(state: &AppState) -> Rc<OeeState> {
    state.module_state::<OeeState>()
}

fn load(state: &AppState, machine: &str) {
    let path = format!("/mes/machines/{}/oee", percent_encode(machine));
    Report::load(&oee_of(state).oee, state, &path, decode);
}

/// Put the run, then read the figures again. The figures are read only when the server accepts the run.
fn record(state: &AppState, machine: &str, body: String) {
    let st = oee_of(state);
    st.post.set(RunPost::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let machine = machine.to_string();
    let path = format!("/mes/machines/{}/run", percent_encode(&machine));
    call_server(
        state,
        Method::Put,
        path,
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(RunPost::Done("Recorded the run.".into()));
                load(&reload_state, &machine);
            }
            Err(error) => post.set(RunPost::Failed(error.user_message())),
        },
    );
}

/// Check the run form and build the body. Times are seconds, counts are whole numbers, and the good count cannot be
/// more than the total.
pub fn run_request(draft: &RunDraft) -> Result<String, String> {
    let planned = seconds(&draft.planned, "planned time")?;
    if planned <= 0.0 {
        return Err("The planned time must be more than zero seconds.".into());
    }
    let run = seconds(&draft.run, "run time")?;
    let ideal = seconds(&draft.ideal, "ideal cycle time")?;
    let total = count(&draft.total, "total count")?;
    let good = count(&draft.good, "good count")?;
    if good > total {
        return Err("The good count cannot be more than the total count.".into());
    }
    Ok(json!({
        "planned_time_secs": planned,
        "run_time_secs": run,
        "ideal_cycle_time_secs": ideal,
        "total_count": total,
        "good_count": good,
    })
    .to_string())
}

fn seconds(text: &str, label: &str) -> Result<f64, String> {
    match text.trim().parse::<f64>() {
        Ok(value) if value.is_finite() && value >= 0.0 => Ok(value),
        _ => Err(format!("Enter the {label} in seconds, zero or more.")),
    }
}

fn count(text: &str, label: &str) -> Result<u64, String> {
    text.trim()
        .parse::<u64>()
        .map_err(|_| format!("Enter the {label} as a whole number."))
}

/// A factor as a percentage with one decimal place.
pub fn percent(factor: f64) -> String {
    format!("{:.1} percent", factor * 100.0)
}

/// The OEE screen body: the latest figures, and the run form when the viewer may record runs.
pub fn screen(st: &OeeState, id: &str, can_record: bool) -> UITree<Msg> {
    let asked = st.machine.get();
    let report = st.oee.slot.get();
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, RunPost::InFlight);
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, format!("OEE for machine {id}"));
        c.button("Load figures")
            .on_click(msg(OeeMsg::Load(id.clone())));
        match &report {
            Slot::Ready(oee) if asked == id => {
                c.text(format!("Availability {}.", percent(oee.availability)));
                c.text(format!("Performance {}.", percent(oee.performance)));
                c.text(format!("Quality {}.", percent(oee.quality)));
                c.text(format!("OEE {}.", percent(oee.oee)));
            }
            Slot::Ready(_) => {}
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        if can_record {
            c.heading(3, "Record a run".to_string());
            let fields: [(&'static str, &str, &str); 5] = [
                ("planned", "Planned time (seconds)", draft.planned.as_str()),
                ("run", "Run time (seconds)", draft.run.as_str()),
                ("ideal", "Ideal cycle time (seconds)", draft.ideal.as_str()),
                ("total", "Total units", draft.total.as_str()),
                ("good", "Good units", draft.good.as_str()),
            ];
            for (field, label, value) in fields {
                c.input(value.to_string())
                    .aria("label", label)
                    .on_input(move |text| msg(OeeMsg::Typed { field, text }));
            }
            let record = c.button("Record run").on_click(msg(OeeMsg::Record {
                machine: id.clone(),
            }));
            if in_flight {
                record.attr("disabled", "disabled");
            }
        }
        match post {
            RunPost::Idle | RunPost::InFlight => {}
            RunPost::Done(text) => {
                c.with(ui::live_text(&text));
            }
            RunPost::Failed(text) => {
                c.with(ui::alert(&text));
            }
        }
    })
}

fn msg(message: OeeMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Oee, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(planned: &str, run: &str, ideal: &str, total: &str, good: &str) -> RunDraft {
        RunDraft {
            planned: planned.into(),
            run: run.into(),
            ideal: ideal.into(),
            total: total.into(),
            good: good.into(),
        }
    }

    #[test]
    fn a_run_is_sent_with_its_inputs() {
        let body = run_request(&draft("28800", "25000", "30", "800", "760")).unwrap();
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["total_count"], 800);
        assert_eq!(body["good_count"], 760);
        assert_eq!(body["ideal_cycle_time_secs"], 30.0);
    }

    #[test]
    fn a_run_is_refused_before_it_is_sent_when_its_inputs_cannot_hold() {
        assert!(run_request(&draft("0", "1", "1", "1", "1"))
            .unwrap_err()
            .contains("more than zero"));
        assert!(run_request(&draft("10", "-1", "1", "1", "1"))
            .unwrap_err()
            .contains("run time"));
        assert!(run_request(&draft("10", "1", "1", "1.5", "1"))
            .unwrap_err()
            .contains("whole number"));
        assert!(run_request(&draft("10", "1", "1", "5", "6"))
            .unwrap_err()
            .contains("cannot be more"));
    }

    #[test]
    fn the_figures_decode_and_show_as_percentages() {
        let oee =
            decode(r#"{"availability":0.9,"performance":0.8,"quality":0.95,"oee":0.684}"#).unwrap();
        assert_eq!(percent(oee.oee), "68.4 percent");
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
