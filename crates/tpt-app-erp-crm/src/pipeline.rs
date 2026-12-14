//! The sales pipeline and forecast (crm, docs/domains/crm.md section 5): the deal count and amount by
//! stage, and the weighted forecast with the open amount beside it. Read only; the server computes every
//! figure. Managers only, as the server's `MANAGER_ROLES`.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{
    now_unix, Access, AppState, Module, Msg, NavLink, Params, Screen, Update,
};
use tpt_app_erp_core::config;
use tpt_app_erp_core::kit::money_wire::{format_wire, parse_wire_money};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may read the pipeline and the forecast. Mirrors the server's `MANAGER_ROLES` for `crm`.
pub const MANAGER_ROLES: &[&str] = &["sales_manager", "admin"];

/// One stage of the pipeline (`stages[]` on the wire): the stage name, its deal count, and its amount.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stage {
    pub name: String,
    pub count: u64,
    pub amount: Value,
}

#[derive(Deserialize)]
struct PipelineBody {
    stages: Vec<Stage>,
}

/// The forecast (`GET /crm/forecast`): the weighted value of open deals, the open amount, and the
/// number of open deals.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Forecast {
    pub forecast: Value,
    pub open_amount: Value,
    pub open_deals: u64,
}

/// The state of one loaded report.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(ApiError),
}

/// One report on screen. A late answer to an older load never overwrites a newer one.
pub struct Loaded<T> {
    pub slot: Signal<Slot<T>>,
    generation: Cell<u64>,
}

impl<T: Clone + 'static> Default for Loaded<T> {
    fn default() -> Self {
        Self {
            slot: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

impl<T: Clone + 'static> Loaded<T> {
    /// Mark a load as started and return its generation.
    fn start(&self) -> u64 {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.slot.set(Slot::Loading);
        generation
    }

    /// Store the answer if no newer load has started since `generation`.
    fn settle(&self, generation: u64, result: Result<T, ApiError>) {
        if self.generation.get() != generation {
            return;
        }
        self.slot.set(match result {
            Ok(value) => Slot::Ready(value),
            Err(error) => Slot::Failed(error),
        });
    }
}

/// The per-app state of the pipeline and forecast screens.
#[derive(Default)]
pub struct PipelineState {
    pub stages: Loaded<Vec<Stage>>,
    pub forecast: Loaded<Forecast>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum PipelineMsg {
    /// Load the pipeline by stage (`GET /crm/pipeline`).
    LoadStages,
    /// Load the forecast (`GET /crm/forecast`).
    LoadForecast,
}

/// The pipeline module: read-only screens at `/crm/pipeline` and `/crm/forecast`.
pub struct PipelineModule;

impl Module for PipelineModule {
    fn id(&self) -> &'static str {
        "crm-pipeline"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![
            NavLink::new("Pipeline", "/crm/pipeline", Access::Roles(MANAGER_ROLES)),
            NavLink::new("Forecast", "/crm/forecast", Access::Roles(MANAGER_ROLES)),
        ]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let pipeline_state = state.clone();
        let forecast_state = state.clone();
        vec![
            Screen::new(
                "/crm/pipeline",
                Access::Roles(MANAGER_ROLES),
                move |_: &Params| pipeline_screen(&pipeline_of(&pipeline_state)),
            ),
            Screen::new(
                "/crm/forecast",
                Access::Roles(MANAGER_ROLES),
                move |_: &Params| forecast_screen(&pipeline_of(&forecast_state)),
            ),
        ]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<PipelineMsg>() else {
            return Update::Ignored;
        };
        match message {
            PipelineMsg::LoadStages => load_stages(state, &pipeline_of(state)),
            PipelineMsg::LoadForecast => load_forecast(state, &pipeline_of(state)),
        }
        Update::Stay
    }
}

/// The pipeline state of this app.
pub fn pipeline_of(state: &AppState) -> Rc<PipelineState> {
    state.module_state::<PipelineState>()
}

/// Load the pipeline by stage.
pub fn load_stages(state: &AppState, pipeline: &Rc<PipelineState>) {
    let generation = pipeline.stages.start();
    let held = Rc::clone(pipeline);
    request(state, "/crm/pipeline".into(), move |result| {
        held.stages
            .settle(generation, result.and_then(|text| decode_stages(&text)));
    });
}

/// Load the forecast.
pub fn load_forecast(state: &AppState, pipeline: &Rc<PipelineState>) {
    let generation = pipeline.forecast.start();
    let held = Rc::clone(pipeline);
    request(state, "/crm/forecast".into(), move |result| {
        held.forecast
            .settle(generation, result.and_then(|text| decode_forecast(&text)));
    });
}

/// The pipeline screen: one row per stage, in pipeline order, with its deal count and amount.
pub fn pipeline_screen(pipeline: &PipelineState) -> UITree<Msg> {
    let slot = pipeline.stages.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Pipeline".to_string());
        c.text("Deals by stage. The server computes every figure.".to_string());
        c.button("Load pipeline")
            .on_click(msg(PipelineMsg::LoadStages));
        match &slot {
            Slot::Ready(stages) if stages.iter().all(|s| s.count == 0) => {
                c.text("No deals in the pipeline.".to_string());
            }
            Slot::Ready(stages) => {
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Stage", "Deals", "Amount"],
                        stages
                            .iter()
                            .map(|s| [s.name.clone(), s.count.to_string(), money_text(&s.amount)]),
                    );
                }))
                .class("table-scroll");
            }
            Slot::Loading => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
    })
}

/// The forecast screen: the weighted value of the open deals, with the open amount and count beside it.
pub fn forecast_screen(pipeline: &PipelineState) -> UITree<Msg> {
    let slot = pipeline.forecast.slot.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Forecast".to_string());
        c.text(
            "Open deals weighted by their probability. The server computes every figure."
                .to_string(),
        );
        c.button("Load forecast")
            .on_click(msg(PipelineMsg::LoadForecast));
        match &slot {
            Slot::Ready(forecast) => {
                c.text(format!(
                    "Weighted forecast: {}",
                    money_text(&forecast.forecast)
                ));
                c.text(format!(
                    "Open amount: {}",
                    money_text(&forecast.open_amount)
                ));
                c.text(format!("Open deals: {}", forecast.open_deals));
            }
            Slot::Loading => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
    })
}

/// A money value from the server as display text, or its raw text if it is not money.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => value.to_string(),
    }
}

fn msg(message: PipelineMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_stages(text: &str) -> Result<Vec<Stage>, ApiError> {
    serde_json::from_str::<PipelineBody>(text)
        .map(|body| body.stages)
        .map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_forecast(text: &str) -> Result<Forecast, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn request(state: &AppState, path: String, done: impl FnOnce(Result<String, ApiError>) + 'static) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api
            .call_session(&session, now, Method::Get, &path, None)
            .await;
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_pipeline_decodes_its_stages_in_order() {
        let text = r#"{"stages":[{"name":"Prospecting","count":2,"amount":{"amount":"300","currency":"USD"}},
            {"name":"Won","count":1,"amount":{"amount":"50","currency":"USD"}}]}"#;
        let stages = decode_stages(text).expect("the server shape decodes");
        assert_eq!(stages[0].name, "Prospecting");
        assert_eq!(stages[1].count, 1);
        assert_eq!(money_text(&stages[0].amount), "300.00 USD");
    }

    #[test]
    fn the_forecast_decodes_and_money_that_is_not_money_is_shown_as_sent() {
        let text = r#"{"forecast":{"amount":"120","currency":"USD"},
            "open_amount":{"amount":"400","currency":"USD"},"open_deals":3}"#;
        let forecast = decode_forecast(text).expect("the server shape decodes");
        assert_eq!(forecast.open_deals, 3);
        assert_eq!(money_text(&forecast.forecast), "120.00 USD");
        assert_eq!(money_text(&json!("n/a")), "\"n/a\"");
    }

    #[test]
    fn malformed_reports_are_decode_errors_not_panics() {
        assert!(matches!(
            decode_stages("not json"),
            Err(ApiError::Decode(_))
        ));
        assert!(matches!(
            decode_forecast("not json"),
            Err(ApiError::Decode(_))
        ));
    }
}
