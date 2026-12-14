//! The trip detail (`/tms/trips/:id`): the trip's stops in the order it has them, and the optimise action for a dispatcher.
//! The server reads `GET /tms/trips/{id}` and `GET /tms/stops` (for each stop's code), and `POST /tms/trips/{id}/optimise`
//! answers with the stops in their best order and the route length. The app never computes the route. The order the
//! optimiser returns is shown as the server sent it, and it is not saved, so the screen says so. A trip with fewer than
//! two stops is refused by the server, and that text is shown as sent. The trip's edit form is at `/tms/trips/:id/edit`.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may optimise a trip. Mirrors the server's dispatch roles for `tms`.
pub const DISPATCH_ROLES: &[&str] = &["dispatcher", "admin"];

/// One trip, as the server returns it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Trip {
    pub id: Value,
    pub name: String,
    #[serde(default)]
    pub vehicle: Value,
    pub stop_ids: Vec<Value>,
}

/// One stop, for its code.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stop {
    pub id: Value,
    pub code: String,
}

/// The stop list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stops {
    pub items: Vec<Stop>,
}

/// The optimiser's answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Optimised {
    pub stops: Vec<Value>,
    pub distance_km: Value,
}

/// What the last optimise said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum TripMsg {
    /// Load the trip and the stop codes.
    Load(String),
    /// Ask the server for the best order of the stops of the trip with this id.
    Optimise(String),
}

/// The per-app state: the trip last asked for, its record, the stops, and the last optimised order.
pub struct TripState {
    pub asked: Signal<String>,
    pub trip: Rc<Report<Trip>>,
    pub stops: Rc<Report<Stops>>,
    pub optimised: Signal<Option<Optimised>>,
    pub post: Signal<Post>,
}

impl Default for TripState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            trip: Rc::new(Report::default()),
            stops: Rc::new(Report::default()),
            optimised: Signal::new(None),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The trip detail module at `/tms/trips/:id`.
pub struct TripModule;

impl Module for TripModule {
    fn id(&self) -> &'static str {
        "tms-trip"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/tms/trips/:id",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                let can_optimise = screen_state
                    .session
                    .current()
                    .is_some_and(|s| s.has_any_role(DISPATCH_ROLES));
                screen(&trip_of(&screen_state), &id, can_optimise)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<TripMsg>() else {
            return Update::Ignored;
        };
        let st = trip_of(state);
        match message {
            TripMsg::Load(id) => {
                st.asked.set(id.clone());
                st.optimised.set(None);
                let path = format!("/tms/trips/{}", percent_encode(id));
                Report::load(&st.trip, state, &path, decode_trip);
                Report::load(&st.stops, state, "/tms/stops", decode_stops);
            }
            TripMsg::Optimise(id) => optimise(state, id),
        }
        Update::Stay
    }
}

/// The trip detail state of this app.
pub fn trip_of(state: &AppState) -> Rc<TripState> {
    state.module_state::<TripState>()
}

fn optimise(state: &AppState, id: &str) {
    let st = trip_of(state);
    st.post.set(Post::InFlight);
    let post = st.post.clone();
    let optimised = st.optimised.clone();
    let path = format!("/tms/trips/{}/optimise", percent_encode(id));
    call_server(state, Method::Post, path, None, move |result| match result
        .and_then(|text| decode_optimised(&text))
    {
        Ok(answer) => {
            optimised.set(Some(answer));
            post.set(Post::Idle);
        }
        Err(error) => post.set(Post::Failed(error.user_message())),
    });
}

/// The stop codes of a trip's stops, in the order given. A stop the list does not name is shown by its id.
pub fn codes_in_order(order: &[Value], stops: Option<&Stops>) -> Vec<String> {
    order
        .iter()
        .map(|id| {
            let key = plain(id);
            stops
                .and_then(|list| list.items.iter().find(|s| plain(&s.id) == key))
                .map(|s| s.code.clone())
                .unwrap_or(key)
        })
        .collect()
}

/// The trip detail screen for the trip in the route. Nothing is shown under a route for a different trip.
pub fn screen(st: &TripState, id: &str, can_optimise: bool) -> UITree<Msg> {
    let trip = st.trip.slot.get();
    let stops = st.stops.slot.get();
    let optimised = st.optimised.get();
    let post = st.post.get();
    let asked = st.asked.get();
    let in_flight = matches!(post, Post::InFlight);
    let id = id.to_string();
    let stop_list = match &stops {
        Slot::Ready(list) => Some(list.clone()),
        _ => None,
    };
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Trip".to_string());
        c.button("Load trip")
            .on_click(msg(TripMsg::Load(id.clone())));
        match &trip {
            Slot::Ready(record) if asked == id && plain(&record.id) == id => {
                c.heading(3, record.name.clone());
                c.text(format!(
                    "Vehicle {}. {} stops.",
                    plain(&record.vehicle),
                    record.stop_ids.len()
                ));
                c.heading(3, "Stops, in the trip's order".to_string());
                let current = codes_in_order(&record.stop_ids, stop_list.as_ref());
                if current.is_empty() {
                    c.text("No stops on this trip.".to_string());
                }
                for (n, code) in current.iter().enumerate() {
                    c.text(format!("{}. {code}", n + 1));
                }
                if can_optimise {
                    let optimise = c
                        .button("Optimise route")
                        .on_click(msg(TripMsg::Optimise(id.clone())));
                    if in_flight {
                        optimise.attr("disabled", "disabled");
                    }
                }
                if let Some(answer) = &optimised {
                    c.heading(3, "Best order found".to_string());
                    for (n, code) in codes_in_order(&answer.stops, stop_list.as_ref())
                        .iter()
                        .enumerate()
                    {
                        c.text(format!("{}. {code}", n + 1));
                    }
                    c.text(format!(
                        "Route length {} km. The server has not saved this order; the trip keeps its own.",
                        plain(&answer.distance_km)
                    ));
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
        if let Slot::Failed(error) = &stops {
            c.with(ui::alert(&error.user_message()));
        }
        if let Post::Failed(text) = post {
            c.with(ui::alert(&text));
        }
    })
}

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: TripMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_trip(text: &str) -> Result<Trip, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_stops(text: &str) -> Result<Stops, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_optimised(text: &str) -> Result<Optimised, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_optimised_order_is_read_as_the_server_sent_it() {
        let text = r#"{"trip":"t1","stops":["s2","s1","s3"],"distance_km":12.5}"#;
        let answer = decode_optimised(text).expect("the server shape decodes");
        assert_eq!(answer.stops.len(), 3);
        assert_eq!(plain(&answer.distance_km), "12.5");
    }

    #[test]
    fn stops_show_their_codes_in_the_given_order_and_an_unknown_one_by_its_id() {
        let stops = Stops {
            items: vec![
                Stop {
                    id: Value::String("s1".into()),
                    code: "DEPOT".into(),
                },
                Stop {
                    id: Value::String("s2".into()),
                    code: "NORTH".into(),
                },
            ],
        };
        let order = vec![
            Value::String("s2".into()),
            Value::String("s1".into()),
            Value::String("s9".into()),
        ];
        assert_eq!(
            codes_in_order(&order, Some(&stops)),
            vec!["NORTH".to_string(), "DEPOT".to_string(), "s9".to_string()]
        );
    }

    #[test]
    fn a_trip_decodes_its_stop_ids() {
        let text = r#"{"id":"t1","name":"Morning run","vehicle":"v1","stop_ids":["s1","s2"],"created_at":"2026-12-15T00:00:00Z","updated_at":"2026-12-15T00:00:00Z"}"#;
        let trip = decode_trip(text).expect("the server shape decodes");
        assert_eq!(trip.stop_ids.len(), 2);
        assert_eq!(trip.name, "Morning run");
    }

    #[test]
    fn only_dispatchers_and_admins_may_optimise() {
        assert!(DISPATCH_ROLES.contains(&"dispatcher"));
        assert!(!DISPATCH_ROLES.contains(&"driver"));
    }

    #[test]
    fn a_malformed_trip_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode_trip("not json"), Err(ApiError::Decode(_))));
    }
}
