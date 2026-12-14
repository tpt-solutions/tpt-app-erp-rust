//! The inspection runner (`/qms/inspections/:id/run`): an inspector works through one open inspection, item by item.
//! The server reads `GET /qms/inspections/{id}`, records answers with `PUT /qms/inspections/{id}` (`{"results": [...]}`
//! for some or all items) and completes it with `POST /qms/inspections/{id}/complete`. A pass-fail item takes a pass or
//! a fail; a number item takes a finite number, and the server marks it a fail when it is outside its limits (recorded,
//! not refused); a text item takes any non-blank answer. The screen checks each answer's shape before it sends
//! anything. The server's refusals (a completed inspection, an item left unanswered at completion) are shown as sent.

use std::any::Any;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who runs inspections. Mirrors the server's `INSPECTOR` roles for `qms`.
pub const RUNNER_ROLES: &[&str] = &["inspector", "admin"];

/// One item of the inspection. The server's `kind` is `pass_fail`, `number` or `text`; `result` is kept as sent.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Item {
    pub index: u32,
    pub text: String,
    pub kind: String,
    #[serde(default)]
    pub min: Value,
    #[serde(default)]
    pub max: Value,
    #[serde(default)]
    pub result: Value,
}

/// One inspection, as the runner needs it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Inspection {
    pub id: Value,
    pub subject: String,
    pub status: Value,
    #[serde(default)]
    pub outcome: Value,
    pub items: Vec<Item>,
}

/// What the last action said.
#[derive(Clone, Debug, PartialEq)]
pub enum RunPost {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum RunnerMsg {
    /// Load the inspection with this id.
    Load(String),
    /// Mark a pass-fail item as passed (`true`) or failed (`false`).
    Mark { item: u32, pass: bool },
    /// The answer box for a number or text item changed.
    Typed { item: u32, text: String },
    /// Record the answers on the screen (`PUT`).
    Save { id: String },
    /// Complete the inspection (`POST .../complete`).
    Complete { id: String },
}

/// The per-app state of the runner.
pub struct RunnerState {
    pub asked: Signal<String>,
    pub report: Rc<Report<Inspection>>,
    /// The answers typed or marked on the screen, by item index: `pass`, `fail`, or the typed text.
    pub answers: Signal<BTreeMap<u32, String>>,
    pub post: Signal<RunPost>,
}

impl Default for RunnerState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            report: Rc::new(Report::default()),
            answers: Signal::new(BTreeMap::new()),
            post: Signal::new(RunPost::Idle),
        }
    }
}

/// The inspection runner module at `/qms/inspections/:id/run`.
pub struct RunnerModule;

impl Module for RunnerModule {
    fn id(&self) -> &'static str {
        "qms-runner"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/qms/inspections/:id/run",
            Access::Roles(RUNNER_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                screen(&runner_of(&screen_state), &id)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<RunnerMsg>() else {
            return Update::Ignored;
        };
        let st = runner_of(state);
        match message {
            RunnerMsg::Load(id) => {
                st.asked.set(id.clone());
                st.answers.set(BTreeMap::new());
                load(state, id);
            }
            RunnerMsg::Mark { item, pass } => {
                let mut answers = st.answers.get();
                answers.insert(*item, if *pass { "pass" } else { "fail" }.to_string());
                st.answers.set(answers);
            }
            RunnerMsg::Typed { item, text } => {
                let mut answers = st.answers.get();
                answers.insert(*item, text.clone());
                st.answers.set(answers);
            }
            RunnerMsg::Save { id } => {
                let items = match st.report.slot.get() {
                    Slot::Ready(inspection) => inspection.items,
                    _ => Vec::new(),
                };
                match results_body(&items, &st.answers.get()) {
                    Ok(body) => save(state, id, body),
                    Err(message) => st.post.set(RunPost::Failed(message)),
                }
            }
            RunnerMsg::Complete { id } => complete(state, id),
        }
        Update::Stay
    }
}

/// The runner state of this app.
pub fn runner_of(state: &AppState) -> Rc<RunnerState> {
    state.module_state::<RunnerState>()
}

fn path_of(id: &str, tail: &str) -> String {
    format!("/qms/inspections/{}{tail}", percent_encode(id))
}

fn load(state: &AppState, id: &str) {
    Report::load(&runner_of(state).report, state, &path_of(id, ""), decode);
}

/// Record the answers, then read the inspection again so the screen shows what the server kept.
fn save(state: &AppState, id: &str, body: String) {
    let st = runner_of(state);
    st.post.set(RunPost::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let id = id.to_string();
    call_server(
        state,
        Method::Put,
        path_of(&id, ""),
        Some(body),
        move |result| match result {
            Ok(_) => {
                post.set(RunPost::Done("Recorded the answers.".into()));
                load(&reload_state, &id);
            }
            Err(error) => post.set(RunPost::Failed(error.user_message())),
        },
    );
}

fn complete(state: &AppState, id: &str) {
    let st = runner_of(state);
    st.post.set(RunPost::InFlight);
    let post = st.post.clone();
    let reload_state = state.clone();
    let id = id.to_string();
    call_server(
        state,
        Method::Post,
        path_of(&id, "/complete"),
        None,
        move |result| match result {
            Ok(_) => {
                post.set(RunPost::Done("Completed the inspection.".into()));
                load(&reload_state, &id);
            }
            Err(error) => post.set(RunPost::Failed(error.user_message())),
        },
    );
}

/// Build the `PUT` body from the screen's answers. Each answer is checked for its item's kind first: a pass-fail item
/// takes `pass` or `fail`, a number item a finite number, and a text item a non-blank answer. An item with no answer on
/// the screen is left out, so the server keeps what it has.
pub fn results_body(items: &[Item], answers: &BTreeMap<u32, String>) -> Result<String, String> {
    let mut results = Vec::new();
    for item in items {
        let Some(answer) = answers.get(&item.index) else {
            continue;
        };
        let entry = match item.kind.as_str() {
            "pass_fail" => match answer.as_str() {
                "pass" => json!({ "item": item.index, "pass": true }),
                "fail" => json!({ "item": item.index, "pass": false }),
                _ => return Err(format!("Mark item {} as a pass or a fail.", item.index)),
            },
            "number" => match answer.trim().parse::<f64>() {
                Ok(value) if value.is_finite() => {
                    json!({ "item": item.index, "value": answer.trim() })
                }
                _ => return Err(format!("Enter item {} as a number.", item.index)),
            },
            "text" => {
                if answer.trim().is_empty() {
                    return Err(format!("Item {} needs a text answer.", item.index));
                }
                json!({ "item": item.index, "text": answer })
            }
            other => {
                return Err(format!(
                    "Item {} has a kind this screen does not know: {other}.",
                    item.index
                ))
            }
        };
        results.push(entry);
    }
    if results.is_empty() {
        return Err("Answer at least one item before recording.".into());
    }
    Ok(json!({ "results": results }).to_string())
}

/// What an item's answer shows on the screen: the mark for a pass-fail item, or the typed value.
fn answer_text(answer: Option<&String>) -> String {
    match answer.map(String::as_str) {
        Some("pass") => "passed".into(),
        Some("fail") => "failed".into(),
        Some(text) => text.to_string(),
        None => "not answered".into(),
    }
}

/// The runner screen: the inspection's header, one block per item with its answer control, and the save and complete
/// actions while the inspection is open.
pub fn screen(st: &RunnerState, id: &str) -> UITree<Msg> {
    let asked = st.asked.get();
    let report = st.report.slot.get();
    let answers = st.answers.get();
    let post = st.post.get();
    let in_flight = matches!(post, RunPost::InFlight);
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, format!("Inspection {id}"));
        c.button("Load inspection")
            .on_click(msg(RunnerMsg::Load(id.clone())));
        match &report {
            Slot::Ready(inspection) if asked == id && plain(&inspection.id) == id => {
                c.text(format!(
                    "Subject: {}. Status: {}.",
                    inspection.subject,
                    plain(&inspection.status)
                ));
                let open = plain(&inspection.status) == "Open";
                for item in &inspection.items {
                    c.heading(3, format!("{}. {}", item.index + 1, item.text));
                    let answer = answers.get(&item.index);
                    c.text(format!("Answer: {}.", answer_text(answer)));
                    if !open {
                        continue;
                    }
                    match item.kind.as_str() {
                        "pass_fail" => {
                            let pass =
                                c.button(format!("Pass item {}", item.index + 1))
                                    .on_click(msg(RunnerMsg::Mark {
                                        item: item.index,
                                        pass: true,
                                    }));
                            if in_flight {
                                pass.attr("disabled", "disabled");
                            }
                            let fail =
                                c.button(format!("Fail item {}", item.index + 1))
                                    .on_click(msg(RunnerMsg::Mark {
                                        item: item.index,
                                        pass: false,
                                    }));
                            if in_flight {
                                fail.attr("disabled", "disabled");
                            }
                        }
                        _ => {
                            let index = item.index;
                            c.input(answer.cloned().unwrap_or_default())
                                .aria("label", format!("Answer for item {}", item.index + 1))
                                .on_input(move |text| msg(RunnerMsg::Typed { item: index, text }));
                        }
                    }
                }
                if open {
                    let save = c
                        .button("Record answers")
                        .on_click(msg(RunnerMsg::Save { id: id.clone() }));
                    if in_flight {
                        save.attr("disabled", "disabled");
                    }
                    let complete = c
                        .button("Complete inspection")
                        .on_click(msg(RunnerMsg::Complete { id: id.clone() }));
                    if in_flight {
                        complete.attr("disabled", "disabled");
                    }
                }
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

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: RunnerMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Inspection, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Item> {
        serde_json::from_str(
            r#"[
              {"index":0,"text":"Seal intact","kind":"pass_fail","result":null},
              {"index":1,"text":"Torque","kind":"number","min":"10","max":"12","result":null},
              {"index":2,"text":"Notes","kind":"text","result":null}]"#,
        )
        .unwrap()
    }

    fn answers(pairs: &[(u32, &str)]) -> BTreeMap<u32, String> {
        pairs.iter().map(|(i, a)| (*i, a.to_string())).collect()
    }

    #[test]
    fn each_answer_is_sent_in_the_shape_its_item_kind_takes() {
        let body =
            results_body(&items(), &answers(&[(0, "pass"), (1, "11.5"), (2, "ok")])).unwrap();
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["results"][0], json!({"item": 0, "pass": true}));
        assert_eq!(body["results"][1], json!({"item": 1, "value": "11.5"}));
        assert_eq!(body["results"][2], json!({"item": 2, "text": "ok"}));
    }

    #[test]
    fn a_bad_answer_is_refused_before_anything_is_sent() {
        assert!(results_body(&items(), &answers(&[(0, "maybe")]))
            .unwrap_err()
            .contains("pass or a fail"));
        assert!(results_body(&items(), &answers(&[(1, "eleven")]))
            .unwrap_err()
            .contains("number"));
        assert!(results_body(&items(), &answers(&[(2, "   ")]))
            .unwrap_err()
            .contains("text"));
        assert!(results_body(&items(), &answers(&[]))
            .unwrap_err()
            .contains("at least one"));
    }

    #[test]
    fn an_answer_for_an_item_not_on_the_inspection_is_not_sent() {
        let body = results_body(&items(), &answers(&[(0, "fail"), (9, "pass")])).unwrap();
        assert!(!body.contains("\"item\":9"), "{body}");
    }

    #[test]
    fn the_inspection_decodes_and_a_malformed_one_is_a_decode_error() {
        let text = r#"{"id":"i1","subject":"Hull 7","status":"Open","outcome":null,"items":[{"index":0,"text":"Seal intact","kind":"pass_fail","result":null}]}"#;
        let inspection = decode(text).expect("the server shape decodes");
        assert_eq!(inspection.items[0].kind, "pass_fail");
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
