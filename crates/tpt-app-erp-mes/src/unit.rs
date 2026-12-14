//! The unit detail (`/mes/wip/:id`): one work-in-process unit's state, its rework count, its recorded defects, and
//! whether it has reached a terminal state. The server reads `GET /mes/wip/{id}` and answers 404 for an unknown unit.
//!
//! The actions post to the unit's own routes and show the refusal as the server sends it: advance (`/advance`, body
//! `{"to": state}`), record a defect (`/defects`, body `{"code", "severity", "note"}`), enter or complete rework
//! (`/rework`, body `{"action": "enter" | "complete"}`), and finish, scrap or quarantine (no body). Each answer is the
//! unit's own record, so the screen shows it straight away. Operators advance and record defects; inspectors do the
//! rework and the dispositions. The buttons appear only for those roles, and the server checks again.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::kit::status::StateMachine;
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read a unit. Mirrors the server's `VIEW_ROLES` for `mes`.
pub const UNIT_ROLES: &[&str] = &["viewer", "planner", "operator", "inspector", "admin"];
/// Who advances units and records defects. Mirrors the server's `OPERATOR` roles for `mes`.
pub const OPERATOR_ROLES: &[&str] = &["operator", "admin"];
/// Who does rework and dispositions. Mirrors the server's `INSPECTOR` roles for `mes`.
pub const INSPECTOR_ROLES: &[&str] = &["inspector", "admin"];

/// The WIP transitions the engine allows (mes.md section 4, `wip.rs`). The server still decides.
pub const WIP_TRANSITIONS: &[(&str, &str)] = &[
    ("Raw", "Machined"),
    ("Raw", "Welded"),
    ("Machined", "Assembled"),
    ("Welded", "Assembled"),
    ("Assembled", "Inspected"),
    ("Inspected", "Finished"),
    ("Inspected", "Scrapped"),
    ("Inspected", "Quarantined"),
    ("Inspected", "Reworking"),
    ("Reworking", "Assembled"),
    ("Reworking", "Quarantined"),
];

/// The states with their own route. The advance list leaves them out so each has one button.
pub const OWN_ROUTE_STATES: &[&str] = &["Finished", "Scrapped", "Quarantined", "Reworking"];

/// The defect severities the server accepts.
pub const SEVERITIES: &[&str] = &["Minor", "Major", "Critical"];

/// One unit's detail. The record the server returns for every read and every action.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Unit {
    pub id: Value,
    pub state: Value,
    pub rework_count: u64,
    pub terminal: bool,
    #[serde(default)]
    pub defects: Vec<Value>,
}

/// What the last action said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// What the defect form holds as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DefectDraft {
    pub code: String,
    pub severity: String,
    pub note: String,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum UnitMsg {
    /// Load the unit with this id (`GET /mes/wip/{id}`).
    Load(String),
    /// Advance the unit to this state (`POST /mes/wip/{id}/advance`).
    Advance { id: String, to: String },
    /// Record the defect typed in the form (`POST /mes/wip/{id}/defects`).
    Defect { id: String },
    /// A defect form box changed. `field` is `code`, `severity` or `note`.
    Typed { field: &'static str, text: String },
    /// Enter (`true`) or complete (`false`) rework (`POST /mes/wip/{id}/rework`).
    Rework { id: String, enter: bool },
    /// Finish, scrap or quarantine the unit (`POST /mes/wip/{id}/{verb}`).
    Disposition { id: String, verb: &'static str },
}

/// The per-app state of the unit detail screen.
pub struct UnitState {
    pub report: Rc<Report<Unit>>,
    pub post: Signal<Post>,
    pub defect: Signal<DefectDraft>,
}

impl Default for UnitState {
    fn default() -> Self {
        Self {
            report: Rc::new(Report::default()),
            post: Signal::new(Post::Idle),
            defect: Signal::new(DefectDraft::default()),
        }
    }
}

/// Which actions the signed-in user may see on a unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    pub operate: bool,
    pub inspect: bool,
}

/// The unit detail module at `/mes/wip/:id`. Reached from the WIP board, so it has no nav link of its own.
pub struct UnitModule;

impl Module for UnitModule {
    fn id(&self) -> &'static str {
        "mes-unit"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/mes/wip/:id",
            Access::Roles(UNIT_ROLES),
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                let roles = roles_of(&screen_state);
                screen(&unit_of(&screen_state), &id, roles)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<UnitMsg>() else {
            return Update::Ignored;
        };
        match message {
            UnitMsg::Load(id) => {
                let st = unit_of(state);
                Report::load(&st.report, state, &unit_path(id, ""), decode);
            }
            UnitMsg::Advance { id, to } => {
                let body = json!({ "to": to }).to_string();
                act(
                    state,
                    id,
                    "advance",
                    Some(body),
                    format!("Advanced the unit to {to}."),
                );
            }
            UnitMsg::Defect { id } => {
                let st = unit_of(state);
                let draft = st.defect.get();
                if draft.code.trim().is_empty() {
                    st.post.set(Post::Failed("Enter a defect code.".into()));
                    return Update::Stay;
                }
                let mut body = json!({ "code": draft.code.trim() });
                if !draft.severity.is_empty() {
                    body["severity"] = json!(draft.severity);
                }
                if !draft.note.trim().is_empty() {
                    body["note"] = json!(draft.note.trim());
                }
                act(
                    state,
                    id,
                    "defects",
                    Some(body.to_string()),
                    "Recorded the defect.".into(),
                );
                st.defect.set(DefectDraft::default());
            }
            UnitMsg::Typed { field, text } => {
                let st = unit_of(state);
                let mut draft = st.defect.get();
                match *field {
                    "code" => draft.code = text.clone(),
                    "severity" => draft.severity = text.clone(),
                    _ => draft.note = text.clone(),
                }
                st.defect.set(draft);
            }
            UnitMsg::Rework { id, enter } => {
                let action = if *enter { "enter" } else { "complete" };
                let body = json!({ "action": action }).to_string();
                let done = if *enter {
                    "Entered rework."
                } else {
                    "Completed rework."
                };
                act(state, id, "rework", Some(body), done.into());
            }
            UnitMsg::Disposition { id, verb } => {
                let done = match *verb {
                    "finish" => "Finished the unit.",
                    "scrap" => "Scrapped the unit.",
                    _ => "Quarantined the unit.",
                };
                act(state, id, verb, None, done.into());
            }
        }
        Update::Stay
    }
}

/// The unit detail state of this app.
pub fn unit_of(state: &AppState) -> Rc<UnitState> {
    state.module_state::<UnitState>()
}

/// The action roles of the signed-in user. Nobody signed in gets no actions.
pub fn roles_of(state: &AppState) -> Roles {
    state
        .session
        .current()
        .map(|s| Roles {
            operate: s.has_any_role(OPERATOR_ROLES),
            inspect: s.has_any_role(INSPECTOR_ROLES),
        })
        .unwrap_or_default()
}

/// The path of a unit's route, with its id percent-encoded and an optional suffix such as `/advance`.
pub fn unit_path(id: &str, suffix: &str) -> String {
    format!("/mes/wip/{}{suffix}", percent_encode(id))
}

/// Post one unit action. The answer is the unit's record, which replaces the screen's copy. A refusal is shown as
/// the server sends it, and the unit on screen keeps its last state.
fn act(state: &AppState, id: &str, verb: &str, body: Option<String>, done: String) {
    let st = unit_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let report = st.report.clone();
    call_server(
        state,
        Method::Post,
        unit_path(id, &format!("/{verb}")),
        body,
        move |result| match result.and_then(|text| decode(&text)) {
            Ok(unit) => {
                report.slot.set(Slot::Ready(unit));
                post.set(Post::Done(done));
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The allowed next states of a unit for the advance control: the transitions from its state, minus the states that
/// have their own route. A terminal unit has none.
pub fn advance_options(unit: &Unit) -> Vec<String> {
    if unit.terminal {
        return Vec::new();
    }
    let machine = StateMachine::new(WIP_TRANSITIONS);
    machine
        .allowed_from(&plain(&unit.state))
        .into_iter()
        .filter(|to| !OWN_ROUTE_STATES.contains(to))
        .map(str::to_string)
        .collect()
}

/// The unit detail screen for the unit in the route.
pub fn screen(state: &UnitState, id: &str, roles: Roles) -> UITree<Msg> {
    let slot = state.report.slot.get();
    let post = state.post.get();
    let draft = state.defect.get();
    let in_flight = matches!(post, Post::InFlight);
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Unit detail".to_string());
        c.button("Load unit")
            .on_click(msg(UnitMsg::Load(id.clone())));
        match &slot {
            // A unit other than the one in the route is not shown here.
            Slot::Ready(unit) if plain(&unit.id) == id => {
                c.text(format!("Unit {id}: {}.", plain(&unit.state)));
                c.text(format!("Rework cycles: {}.", unit.rework_count));
                c.text(if unit.terminal {
                    "The unit has reached a terminal state.".to_string()
                } else {
                    "The unit is still in production.".to_string()
                });
                if unit.defects.is_empty() {
                    c.text("No defects recorded.".to_string());
                } else {
                    c.heading(3, "Defects".to_string());
                    for defect in &unit.defects {
                        c.text(plain(defect));
                    }
                }
                if !unit.terminal {
                    actions(c, unit, &id, roles, &draft, in_flight);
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

/// The action controls for a unit that is still in production, shown only to the roles that may use them.
fn actions(
    c: &mut ContainerBuilder<Msg>,
    unit: &Unit,
    id: &str,
    roles: Roles,
    draft: &DefectDraft,
    in_flight: bool,
) {
    let disable = |node: tpt_appfront::core::NodeRef<'_, Msg>| {
        if in_flight {
            node.attr("disabled", "disabled");
        }
    };
    if roles.operate {
        for to in advance_options(unit) {
            let button = c
                .button(format!("Advance to {to}"))
                .on_click(msg(UnitMsg::Advance {
                    id: id.to_string(),
                    to,
                }));
            disable(button);
        }
        c.heading(3, "Record a defect".to_string());
        let code = c
            .input(draft.code.clone())
            .aria("label", "Defect code")
            .on_input(|text| {
                msg(UnitMsg::Typed {
                    field: "code",
                    text,
                })
            });
        disable(code);
        let severity = c
            .select(
                std::iter::once(("".to_string(), "No severity".to_string()))
                    .chain(SEVERITIES.iter().map(|s| (s.to_string(), s.to_string()))),
                draft.severity.clone(),
            )
            .aria("label", "Severity")
            .on_input(|text| {
                msg(UnitMsg::Typed {
                    field: "severity",
                    text,
                })
            });
        disable(severity);
        let note = c
            .input(draft.note.clone())
            .aria("label", "Note")
            .on_input(|text| {
                msg(UnitMsg::Typed {
                    field: "note",
                    text,
                })
            });
        disable(note);
        let record = c
            .button("Record defect")
            .on_click(msg(UnitMsg::Defect { id: id.to_string() }));
        disable(record);
    }
    if roles.inspect {
        c.heading(3, "Inspection".to_string());
        let enter = c.button("Enter rework").on_click(msg(UnitMsg::Rework {
            id: id.to_string(),
            enter: true,
        }));
        disable(enter);
        let complete = c.button("Complete rework").on_click(msg(UnitMsg::Rework {
            id: id.to_string(),
            enter: false,
        }));
        disable(complete);
        for (verb, label) in [
            ("finish", "Finish"),
            ("scrap", "Scrap"),
            ("quarantine", "Quarantine"),
        ] {
            let button = c
                .button(format!("{label} unit"))
                .on_click(msg(UnitMsg::Disposition {
                    id: id.to_string(),
                    verb,
                }));
            disable(button);
        }
    }
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: UnitMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// Read one unit record.
pub fn decode(text: &str) -> Result<Unit, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_decodes_its_state_rework_and_defects() {
        let text = r#"{"id":"u1","state":"Reworking","rework_count":2,"defects":["scratch"],"terminal":false}"#;
        let unit = decode(text).expect("the server shape decodes");
        assert_eq!(plain(&unit.state), "Reworking");
        assert_eq!(unit.rework_count, 2);
        assert_eq!(unit.defects.len(), 1);
    }

    #[test]
    fn a_unit_with_no_defects_field_still_decodes() {
        let text = r#"{"id":"u2","state":"Finished","rework_count":0,"terminal":true}"#;
        let unit = decode(text).expect("defects may be absent");
        assert!(unit.defects.is_empty());
        assert!(unit.terminal);
    }

    #[test]
    fn a_malformed_unit_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }

    #[test]
    fn advance_offers_only_the_states_without_their_own_route() {
        let inspected: Unit =
            decode(r#"{"id":"u","state":"Inspected","rework_count":0,"terminal":false}"#).unwrap();
        // Inspected can go to Finished, Scrapped, Quarantined or Reworking, and each of those has its own route.
        assert!(advance_options(&inspected).is_empty());

        let assembled: Unit =
            decode(r#"{"id":"u","state":"Assembled","rework_count":0,"terminal":false}"#).unwrap();
        assert_eq!(advance_options(&assembled), vec!["Inspected".to_string()]);

        let raw: Unit =
            decode(r#"{"id":"u","state":"Raw","rework_count":0,"terminal":false}"#).unwrap();
        assert_eq!(
            advance_options(&raw),
            vec!["Machined".to_string(), "Welded".to_string()]
        );
    }

    #[test]
    fn a_terminal_unit_offers_no_advance() {
        let done: Unit =
            decode(r#"{"id":"u","state":"Scrapped","rework_count":0,"terminal":true}"#).unwrap();
        assert!(advance_options(&done).is_empty());
    }

    #[test]
    fn a_unit_path_encodes_its_id() {
        assert_eq!(unit_path("u 1", "/advance"), "/mes/wip/u%201/advance");
    }
}
