//! The receiving screen (`/proc/receive`): the open purchase orders, and for each one a line number, a quantity and an
//! optional lot. The server reads `GET /proc/orders` and posts a receipt with `POST /proc/orders/{id}/receipts` and body
//! `{"lines": [{"line", "qty", "lot"?}]}`; the server checks the over-receipt and posts the stock. A receiver or admin
//! only. The screen shows approved and partly received orders, checks that the line and quantity are numbers before it
//! sends, and reloads the orders after a receipt is accepted. A scan box per order takes a scanned item code (a
//! keyboard-wedge scanner types it): an exact match with one of the order's items fills the line number. Camera or
//! device scanning is not built.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use serde_json::{json, Value};
use tpt_app_erp_core::api::{ApiError, Method};
use tpt_app_erp_core::app::now_unix;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// Who may receive goods. Mirrors the server's `RECEIVER_ROLES` for `proc`.
pub const RECEIVER_ROLES: &[&str] = &["receiver", "admin"];

/// One order line, as the receiving screen reads it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Line {
    pub line: u64,
    pub item: String,
    pub qty: Value,
    pub received: Value,
}

/// One order on the receiving list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Order {
    pub id: Value,
    pub status: Value,
    pub supplier: Value,
    pub expected: Value,
    pub lines: Vec<Line>,
}

/// The order list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Orders {
    pub orders: Vec<Order>,
}

/// What a receiver has typed for one order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    pub line: String,
    pub qty: String,
    pub lot: String,
    /// The item code in the scan box, as typed or scanned. It only fills `line`; it is not sent.
    pub scan: String,
}

/// What the last receipt said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum ReceiveMsg {
    /// Load the orders (`GET /proc/orders`).
    Load,
    /// A box changed for one order: `field` is `"line"`, `"qty"` or `"lot"`.
    Typed {
        order: String,
        field: String,
        text: String,
    },
    /// Receive the typed line into this order.
    Receive(String),
    /// The scan box of one order changed to `code`. An exact item match fills the line number.
    Scan { order: String, code: String },
}

/// The per-app state of the receiving screen.
pub struct ReceiveState {
    pub orders: Rc<Report<Orders>>,
    pub typed: Signal<HashMap<String, Typed>>,
    pub post: Signal<Post>,
    /// The client reference of each order with a receipt in progress. Kept until the receipt is accepted, so a retry
    /// after a lost reply replays the first receipt instead of receiving the goods twice.
    pub refs: Signal<HashMap<String, String>>,
}

impl Default for ReceiveState {
    fn default() -> Self {
        Self {
            orders: Rc::new(Report::default()),
            typed: Signal::new(HashMap::new()),
            post: Signal::new(Post::Idle),
            refs: Signal::new(HashMap::new()),
        }
    }
}

/// The receiving module at `/proc/receive`.
pub struct ReceiveModule;

impl Module for ReceiveModule {
    fn id(&self) -> &'static str {
        "proc-receive"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Receive",
            "/proc/receive",
            Access::Roles(RECEIVER_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/proc/receive",
            Access::Roles(RECEIVER_ROLES),
            move |_: &Params| screen(&receive_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<ReceiveMsg>() else {
            return Update::Ignored;
        };
        match message {
            ReceiveMsg::Load => load(state),
            ReceiveMsg::Typed { order, field, text } => {
                let st = receive_of(state);
                let mut typed = st.typed.get();
                let entry = typed.entry(order.clone()).or_default();
                match field.as_str() {
                    "line" => entry.line = text.clone(),
                    "qty" => entry.qty = text.clone(),
                    _ => entry.lot = text.clone(),
                }
                st.typed.set(typed);
            }
            ReceiveMsg::Receive(order) => receive(state, order),
            ReceiveMsg::Scan { order, code } => scan(state, order, code),
        }
        Update::Stay
    }
}

/// The receiving state of this app.
pub fn receive_of(state: &AppState) -> Rc<ReceiveState> {
    state.module_state::<ReceiveState>()
}

fn load(state: &AppState) {
    Report::load(&receive_of(state).orders, state, "/proc/orders", decode);
}

/// Whether an order is still open for receipt. The server's status is the variant name, so the comparison ignores case
/// and underscores.
pub fn open_for_receipt(status: &Value) -> bool {
    let text = plain(status).to_lowercase().replace('_', "");
    text == "approved" || text == "partiallyreceived"
}

/// The line number of the order line whose item is exactly this code (ignoring spaces at the ends). A code that matches
/// no line, or more than one, gives none: a partly typed code never fills a line.
pub fn line_for_code(lines: &[Line], code: &str) -> Option<u64> {
    let code = code.trim();
    if code.is_empty() {
        return None;
    }
    let mut matches = lines.iter().filter(|line| line.item == code);
    let first = matches.next()?;
    matches.next().is_none().then_some(first.line)
}

/// Fill the line number of one order from its scan box. An unmatched code leaves the line number as it is.
fn scan(state: &AppState, order: &str, code: &str) {
    let st = receive_of(state);
    let line = match st.orders.slot.get() {
        Slot::Ready(list) => list
            .orders
            .iter()
            .find(|o| plain(&o.id) == order)
            .and_then(|o| line_for_code(&o.lines, code)),
        _ => None,
    };
    let mut typed = st.typed.get();
    let entry = typed.entry(order.to_string()).or_default();
    entry.scan = code.to_string();
    if let Some(line) = line {
        entry.line = line.to_string();
    }
    st.typed.set(typed);
}

/// Check the typed boxes and build the receipt body. A line that is not a whole number, or a quantity that is not a
/// number, is refused here and nothing is sent.
pub fn receipt_for(typed: &Typed, client_ref: &str) -> Result<Value, String> {
    let line: u32 = typed
        .line
        .trim()
        .parse()
        .map_err(|_| "Enter the order line number as a whole number.".to_string())?;
    let qty = typed.qty.trim();
    if qty.is_empty() || qty.parse::<f64>().is_err() {
        return Err("Enter the quantity received as a number.".into());
    }
    let mut item = json!({ "line": line, "qty": qty });
    let lot = typed.lot.trim();
    if !lot.is_empty() {
        item["lot"] = json!(lot);
    }
    Ok(json!({ "lines": [item], "client_ref": client_ref }))
}

/// A reference no other receipt of this session has: the order, the time and a counter.
static REFERENCE_SEQ: AtomicU64 = AtomicU64::new(1);

fn new_reference(order: &str) -> String {
    let seq = REFERENCE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("recv-{order}-{}-{seq}", now_unix())
}

/// Receive the typed line into one order, then reload the orders. The order keeps one client reference until its receipt
/// is accepted, so a retry sends the same reference. The reload happens only when the server accepts it.
fn receive(state: &AppState, order: &str) {
    let st = receive_of(state);
    let typed = st.typed.get().get(order).cloned().unwrap_or_default();
    let mut refs = st.refs.get();
    let reference = refs
        .entry(order.to_string())
        .or_insert_with(|| new_reference(order))
        .clone();
    st.refs.set(refs);
    let body = match receipt_for(&typed, &reference) {
        Ok(body) => body,
        Err(message) => {
            st.post.set(Post::Failed(message));
            return;
        }
    };
    st.post.set(Post::InFlight);
    let path = format!("/proc/orders/{}/receipts", percent_encode(order));
    let post = st.post.clone();
    let refs_signal = st.refs.clone();
    let order_done = order.to_string();
    let reload_state = state.clone();
    call_server(
        state,
        Method::Post,
        path,
        Some(body.to_string()),
        move |result| match result {
            Ok(_) => {
                let mut refs = refs_signal.get();
                refs.remove(&order_done);
                refs_signal.set(refs);
                post.set(Post::Done("Received the goods.".into()));
                load(&reload_state);
            }
            Err(error) => post.set(Post::Failed(error.user_message())),
        },
    );
}

/// The receiving screen body: the open orders, each with its line, quantity and lot boxes.
pub fn screen(st: &ReceiveState) -> UITree<Msg> {
    let slot = st.orders.slot.get();
    let typed = st.typed.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Receive goods".to_string());
        c.text("Open purchase orders. Enter the line, the quantity received and the lot, then receive.".to_string());
        c.button("Load orders").on_click(msg(ReceiveMsg::Load));
        match &slot {
            Slot::Ready(list) => {
                let open: Vec<&Order> = list
                    .orders
                    .iter()
                    .filter(|o| open_for_receipt(&o.status))
                    .collect();
                if open.is_empty() {
                    c.text("No orders are open for receipt.".to_string());
                }
                for order in open {
                    let id = plain(&order.id);
                    let mine = typed.get(&id).cloned().unwrap_or_default();
                    c.heading(
                        3,
                        format!(
                            "Order {id} from {}, expected {}",
                            plain(&order.supplier),
                            plain(&order.expected)
                        ),
                    );
                    for line in &order.lines {
                        c.text(format!(
                            "Line {}: {} ordered {}, received {}.",
                            line.line,
                            line.item,
                            plain(&line.qty),
                            plain(&line.received)
                        ));
                    }
                    scan_field(c, &id, &mine.scan);
                    if let Some(line) = line_for_code(&order.lines, &mine.scan) {
                        c.text(format!("Item {} is line {line}.", mine.scan.trim()));
                    }
                    field(c, &id, "line", "Line number", &mine.line);
                    field(c, &id, "qty", "Quantity received", &mine.qty);
                    field(c, &id, "lot", "Lot (optional)", &mine.lot);
                    let receive = c
                        .button(format!("Receive into order {id}"))
                        .on_click(msg(ReceiveMsg::Receive(id.clone())));
                    if in_flight {
                        receive.attr("disabled", "disabled");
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

fn scan_field(c: &mut ContainerBuilder<Msg>, order: &str, value: &str) {
    let order = order.to_string();
    c.input(value.to_string())
        .aria(
            "label",
            format!("Scan or type the item code for order {order}"),
        )
        .on_input(move |code| {
            msg(ReceiveMsg::Scan {
                order: order.clone(),
                code,
            })
        });
}

fn field(c: &mut ContainerBuilder<Msg>, order: &str, field: &str, label: &str, value: &str) {
    let order = order.to_string();
    let name = field.to_string();
    c.input(value.to_string())
        .aria("label", format!("{label} for order {order}"))
        .on_input(move |text| {
            msg(ReceiveMsg::Typed {
                order: order.clone(),
                field: name.clone(),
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

fn msg(message: ReceiveMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode(text: &str) -> Result<Orders, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scanned_code_fills_a_line_only_when_it_matches_one_item_exactly() {
        let line = |line: u64, item: &str| Line {
            line,
            item: item.into(),
            qty: Value::from("1"),
            received: Value::from("0"),
        };
        let lines = vec![line(1, "Bolt M8"), line(2, "Washer"), line(3, "Washer")];
        assert_eq!(line_for_code(&lines, "Bolt M8"), Some(1));
        assert_eq!(line_for_code(&lines, "  Bolt M8 "), Some(1));
        assert_eq!(
            line_for_code(&lines, "Bolt"),
            None,
            "a partial code matches nothing"
        );
        assert_eq!(line_for_code(&lines, "washer"), None, "the match is exact");
        assert_eq!(
            line_for_code(&lines, "Washer"),
            None,
            "two lines with one item are ambiguous"
        );
        assert_eq!(line_for_code(&lines, ""), None);
    }

    #[test]
    fn an_approved_or_part_received_order_is_open_for_receipt() {
        assert!(open_for_receipt(&Value::from("Approved")));
        assert!(open_for_receipt(&Value::from("PartiallyReceived")));
        assert!(open_for_receipt(&Value::from("partially_received")));
        assert!(!open_for_receipt(&Value::from("Closed")));
        assert!(!open_for_receipt(&Value::from("Draft")));
    }

    #[test]
    fn a_receipt_names_its_line_and_quantity_and_carries_a_lot_when_given() {
        let typed = Typed {
            line: "2".into(),
            qty: "5".into(),
            lot: "L-9".into(),
            ..Default::default()
        };
        assert_eq!(
            receipt_for(&typed, "r-1").expect("sent"),
            json!({ "lines": [{ "line": 2, "qty": "5", "lot": "L-9" }], "client_ref": "r-1" })
        );
        let typed = Typed {
            line: "2".into(),
            qty: "5".into(),
            lot: "".into(),
            ..Default::default()
        };
        assert_eq!(
            receipt_for(&typed, "r-1").expect("sent"),
            json!({ "lines": [{ "line": 2, "qty": "5" }], "client_ref": "r-1" })
        );
    }

    #[test]
    fn a_line_or_quantity_that_is_not_a_number_is_refused_before_sending() {
        assert!(receipt_for(
            &Typed {
                line: "two".into(),
                qty: "5".into(),
                lot: "".into(),
                ..Default::default()
            },
            "r-1"
        )
        .is_err());
        assert!(receipt_for(
            &Typed {
                line: "2".into(),
                qty: "".into(),
                lot: "".into(),
                ..Default::default()
            },
            "r-1"
        )
        .is_err());
    }

    #[test]
    fn a_malformed_list_is_a_decode_error_not_a_panic() {
        assert!(matches!(decode("not json"), Err(ApiError::Decode(_))));
    }
}
