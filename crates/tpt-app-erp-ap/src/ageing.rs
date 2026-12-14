//! The payables ageing report (ap, docs/domains/ap.md section 5): what is owed to each vendor and how
//! long it is past due, read from `GET /ap/ageing`. Read only. The server computes every
//! figure; this module shows them.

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

/// Who may read the ageing report. Mirrors the server's `READ_ROLES` for `ap`.
pub const AGEING_ROLES: &[&str] = &["viewer", "ap_clerk", "approver", "treasurer", "admin"];

/// The bucket labels, in order. The server answers them in the same order.
const BUCKET_COUNT: usize = 5;

/// One age bucket and the amount in it (`{label, amount}` on the wire).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Bucket {
    pub label: String,
    pub amount: Value,
}

/// One vendor's open balance, by bucket (`vendors[]` on the wire).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VendorAgeing {
    pub vendor: String,
    pub name: String,
    pub buckets: Vec<Bucket>,
    pub total: Value,
}

/// The whole report (`GET /ap/ageing`): the date it is as of, the overall buckets, and each
/// vendor with something open.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Ageing {
    pub as_of: String,
    pub buckets: Vec<Bucket>,
    pub total: Value,
    pub vendors: Vec<VendorAgeing>,
}

/// The state of the report on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Idle,
    Loading(u64),
    Ready(Ageing),
    Failed(ApiError),
}

/// The per-app state of the ageing screen.
pub struct AgeingState {
    pub report: Signal<Slot>,
    generation: Cell<u64>,
}

impl Default for AgeingState {
    fn default() -> Self {
        Self {
            report: Signal::new(Slot::Idle),
            generation: Cell::new(0),
        }
    }
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum AgeingMsg {
    /// Load the report (`GET /ap/ageing`).
    Load,
}

/// The ageing module: a read-only report at `/ap/ageing`.
pub struct AgeingModule;

impl Module for AgeingModule {
    fn id(&self) -> &'static str {
        "ap-ageing"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Ageing",
            "/ap/ageing",
            Access::Roles(AGEING_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/ap/ageing",
            Access::Roles(AGEING_ROLES),
            move |_: &Params| screen(&ageing_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<AgeingMsg>() else {
            return Update::Ignored;
        };
        match message {
            AgeingMsg::Load => load(state, &ageing_of(state)),
        }
        Update::Stay
    }
}

/// The ageing state of this app.
pub fn ageing_of(state: &AppState) -> Rc<AgeingState> {
    state.module_state::<AgeingState>()
}

/// Load the report (`GET /ap/ageing`). A response that arrives after a newer load started is
/// ignored, so the screen shows the latest request.
pub fn load(state: &AppState, ageing: &Rc<AgeingState>) {
    let generation = ageing.generation.get() + 1;
    ageing.generation.set(generation);
    ageing.report.set(Slot::Loading(generation));
    let report = ageing.report.clone();
    let latest = Rc::clone(ageing);
    request(
        state,
        Method::Get,
        "/ap/ageing".into(),
        None,
        move |result| {
            let outcome = result.and_then(|text| decode(&text));
            if latest.generation.get() != generation {
                return;
            }
            report.set(match outcome {
                Ok(ageing) => Slot::Ready(ageing),
                Err(error) => Slot::Failed(error),
            });
        },
    );
}

/// The ageing screen body.
pub fn screen(ageing: &AgeingState) -> UITree<Msg> {
    let slot = ageing.report.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Ageing".to_string());
        c.text(
            "Open payables by vendor and how long they are past due. The server computes every figure."
                .to_string(),
        );
        c.button("Load ageing").on_click(msg(AgeingMsg::Load));
        match &slot {
            Slot::Ready(report) => report_table(c, report),
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
    })
}

fn report_table(c: &mut ContainerBuilder<Msg>, report: &Ageing) {
    c.text(format!("As of {}.", report.as_of));
    if report.vendors.is_empty() {
        c.text("Nothing is open.".to_string());
    } else {
        let headers = [
            "Vendor", "Current", "1-30", "31-60", "61-90", "90+", "Total",
        ];
        c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
            t.data_grid(
                headers,
                report
                    .vendors
                    .iter()
                    .map(|vendor| row(&vendor.name, &vendor.buckets, &vendor.total)),
            );
        }))
        .class("table-scroll");
    }
    c.text(format!(
        "Total open: {} ({})",
        money_text(&report.total),
        report
            .buckets
            .iter()
            .map(|bucket| format!("{} {}", bucket.label, money_text(&bucket.amount)))
            .collect::<Vec<_>>()
            .join(", ")
    ));
}

/// One table row: the vendor, its five buckets, and its total.
fn row(name: &str, buckets: &[Bucket], total: &Value) -> [String; BUCKET_COUNT + 2] {
    let mut cells = [const { String::new() }; BUCKET_COUNT + 2];
    cells[0] = name.to_string();
    for (cell, bucket) in cells[1..=BUCKET_COUNT].iter_mut().zip(buckets) {
        *cell = money_text(&bucket.amount);
    }
    cells[BUCKET_COUNT + 1] = money_text(total);
    cells
}

/// Display text for a money value from the server.
pub fn money_text(value: &Value) -> String {
    match parse_wire_money(value) {
        Ok(money) => format_wire(&money),
        Err(_) => value.to_string(),
    }
}

fn msg(message: AgeingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Ageing, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

pub(crate) fn request(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    done: impl FnOnce(Result<String, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api.call_session(&session, now, method, &path, body).await;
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

    fn bucket(label: &str, amount: &str) -> Bucket {
        Bucket {
            label: label.into(),
            amount: json!({ "amount": amount, "currency": "USD" }),
        }
    }

    #[test]
    fn a_vendors_row_has_its_name_its_five_buckets_and_its_total() {
        let buckets = [
            bucket("current", "50"),
            bucket("1-30", "25"),
            bucket("31-60", "0"),
            bucket("61-90", "0"),
            bucket("90+", "5.5"),
        ];
        let cells = row(
            "Acme Supply",
            &buckets,
            &json!({ "amount": "80.5", "currency": "USD" }),
        );
        assert_eq!(
            cells,
            [
                "Acme Supply".to_string(),
                "50.00 USD".to_string(),
                "25.00 USD".to_string(),
                "0.00 USD".to_string(),
                "0.00 USD".to_string(),
                "5.50 USD".to_string(),
                "80.50 USD".to_string(),
            ]
        );
    }

    #[test]
    fn a_report_decodes_from_the_server_shape() {
        let text = r#"{"as_of":"2026-12-14","buckets":[{"label":"current","amount":"0"}],"total":"0","vendors":[]}"#;
        let report = decode(text).expect("the server shape decodes");
        assert_eq!(report.as_of, "2026-12-14");
        assert!(report.vendors.is_empty());
    }

    #[test]
    fn a_malformed_report_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
