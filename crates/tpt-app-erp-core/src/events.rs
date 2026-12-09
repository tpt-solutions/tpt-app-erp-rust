//! The admin event view (spec M5): a live feed of the server's event bus.
//!
//! The server serves `GET /admin/events/stream` as server-sent events, to `admin` tokens only. A
//! browser `EventSource` cannot send the bearer token, so the app reads the stream with `fetch`.
//! The bus is not tenant-isolated, so the view says so on the screen and every event carries its
//! subject, which names the tenant where the server uses one.
//!
//! The parsing and the log are plain Rust and are tested on the host.

use std::collections::VecDeque;

use serde_json::Value;

/// The route of the view in the app.
pub const VIEW_PATH: &str = "/admin/events";
/// The server's stream, relative to the API base (the proxy strips `/api`).
pub const STREAM_PATH: &str = "/admin/events/stream";
/// The SSE event name the server uses for each bus message.
pub const EVENT_NAME: &str = "bus-event";
/// The most events the view keeps. Older ones are dropped.
pub const KEEP: usize = 200;
/// Shown on the view. The stream is not tenant-isolated (spec M5).
pub const CROSS_TENANT_NOTICE: &str =
    "Cross-tenant: this stream shows events from every tenant, not only your own.";

/// One event from the bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusEvent {
    pub subject: String,
    /// When the server sent it, as the server formats it (RFC 3339).
    pub at: String,
    /// The payload, pretty-printed by the server when it is JSON.
    pub payload: String,
}

/// The most recent events, oldest first in storage. Shown newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventLog {
    events: VecDeque<BusEvent>,
}

impl EventLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, event: BusEvent) {
        self.events.push_back(event);
        while self.events.len() > KEEP {
            self.events.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// The events, newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &BusEvent> {
        self.events.iter().rev()
    }
}

/// Take the complete server-sent messages out of `buffer` and return the bus events among them.
/// A partial message at the end stays in `buffer` until the rest arrives. Comment lines (the
/// server's keep-alives) and other event names are skipped.
pub fn drain_events(buffer: &mut String) -> Vec<BusEvent> {
    let mut events = Vec::new();
    while let Some(end) = buffer.find("\n\n") {
        let block: String = buffer.drain(..end + 2).collect();
        let mut name = None;
        let mut data = String::new();
        for line in block.lines() {
            if let Some(value) = line.strip_prefix("event:") {
                name = Some(value.trim().to_string());
            } else if let Some(value) = line.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(value.strip_prefix(' ').unwrap_or(value));
            }
        }
        if name.as_deref() == Some(EVENT_NAME) {
            if let Some(event) = parse_event(&data) {
                events.push(event);
            }
        }
    }
    events
}

fn parse_event(data: &str) -> Option<BusEvent> {
    let value: Value = serde_json::from_str(data).ok()?;
    Some(BusEvent {
        subject: value.get("subject")?.as_str()?.to_string(),
        at: value
            .get("ts")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        payload: value
            .get("payload")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    })
}

/// Add bytes from the network to `pending` and return the text that is complete UTF-8. A
/// multi-byte character split across two chunks waits in `pending` for its rest.
pub fn take_text(pending: &mut Vec<u8>, chunk: &[u8]) -> String {
    pending.extend_from_slice(chunk);
    match std::str::from_utf8(pending) {
        Ok(text) => {
            let owned = text.to_string();
            pending.clear();
            owned
        }
        Err(error) => {
            let valid = error.valid_up_to();
            let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
            pending.drain(..valid);
            // A byte sequence that can never be valid is dropped, so one bad byte cannot stall
            // the stream. A sequence that is merely incomplete stays for the next chunk.
            if let Some(bad) = error.error_len() {
                pending.drain(..bad);
            }
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(name: &str, data: &str) -> String {
        format!("event: {name}\ndata: {data}\n\n")
    }

    #[test]
    fn bus_messages_become_events() {
        let mut buffer = frame(
            EVENT_NAME,
            r#"{"subject":"gl.journal.posted","ts":"2026-12-09T10:00:00Z","payload":"{\n  \"id\": 1\n}"}"#,
        );
        let events = drain_events(&mut buffer);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].subject, "gl.journal.posted");
        assert_eq!(events[0].at, "2026-12-09T10:00:00Z");
        assert!(events[0].payload.contains("\"id\": 1"));
        assert!(buffer.is_empty());
    }

    #[test]
    fn a_partial_message_waits_for_the_rest() {
        let whole = frame(EVENT_NAME, r#"{"subject":"a.b","ts":"t","payload":"p"}"#);
        let (first, second) = whole.split_at(whole.len() / 2);
        let mut buffer = first.to_string();
        assert!(drain_events(&mut buffer).is_empty());
        buffer.push_str(second);
        assert_eq!(drain_events(&mut buffer).len(), 1);
    }

    #[test]
    fn keep_alives_and_other_events_are_skipped() {
        let mut buffer = format!(": keep-alive\n\n{}", frame("other", r#"{"subject":"x"}"#));
        assert!(drain_events(&mut buffer).is_empty());
    }

    #[test]
    fn a_malformed_bus_message_is_skipped_not_fatal() {
        let mut buffer = format!(
            "{}{}",
            frame(EVENT_NAME, "not json"),
            frame(EVENT_NAME, r#"{"subject":"ok"}"#)
        );
        let events = drain_events(&mut buffer);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].subject, "ok");
    }

    #[test]
    fn the_log_keeps_the_newest_and_shows_them_first() {
        let mut log = EventLog::new();
        for i in 0..(KEEP + 5) {
            log.push(BusEvent {
                subject: format!("s{i}"),
                at: String::new(),
                payload: String::new(),
            });
        }
        assert_eq!(log.len(), KEEP);
        assert_eq!(
            log.newest_first().next().unwrap().subject,
            format!("s{}", KEEP + 4)
        );
    }

    #[test]
    fn a_split_multibyte_character_is_kept_for_the_next_chunk() {
        let bytes = "é".as_bytes(); // two bytes
        let mut pending = Vec::new();
        assert_eq!(take_text(&mut pending, &bytes[..1]), "");
        assert_eq!(take_text(&mut pending, &bytes[1..]), "é");
        assert!(pending.is_empty());
    }

    #[test]
    fn an_invalid_byte_is_dropped_so_the_stream_continues() {
        let mut pending = Vec::new();
        let text = take_text(&mut pending, &[b'a', 0xFF, b'b']);
        assert_eq!(text, "a");
        assert_eq!(take_text(&mut pending, b"c"), "bc");
    }
}

/// The browser reader: `fetch` with the bearer token, then the body read chunk by chunk. Wasm only.
#[cfg(target_arch = "wasm32")]
pub mod browser {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Headers, Request, RequestInit, Response};

    use super::*;

    /// Read the stream until `keep_going` returns false, or the stream ends. `on_events` gets the
    /// events from each chunk. An HTTP error is returned as its status, so the caller can react
    /// to 401 and 403.
    pub async fn watch(
        api_base: &str,
        token: &str,
        mut keep_going: impl FnMut() -> bool,
        mut on_events: impl FnMut(Vec<BusEvent>),
    ) -> Result<(), u16> {
        let window = web_sys::window().ok_or(0u16)?;
        let headers = Headers::new().map_err(|_| 0u16)?;
        headers
            .set("Accept", "text/event-stream")
            .map_err(|_| 0u16)?;
        headers
            .set("Authorization", &format!("Bearer {token}"))
            .map_err(|_| 0u16)?;
        let init = RequestInit::new();
        init.set_method("GET");
        init.set_headers(headers.as_ref());
        let url = format!("{api_base}{STREAM_PATH}");
        let request = Request::new_with_str_and_init(&url, &init).map_err(|_| 0u16)?;
        let value = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|_| 0u16)?;
        let response: Response = value.dyn_into().map_err(|_| 0u16)?;
        if !response.ok() {
            return Err(response.status());
        }
        let body = response.body().ok_or(0u16)?;
        let reader: web_sys::ReadableStreamDefaultReader = body.get_reader().unchecked_into();

        let mut pending_bytes = Vec::new();
        let mut buffer = String::new();
        while keep_going() {
            let result = JsFuture::from(reader.read()).await.map_err(|_| 0u16)?;
            let done = js_sys::Reflect::get(&result, &JsValue::from_str("done"))
                .map(|v| v.as_bool().unwrap_or(true))
                .unwrap_or(true);
            if done {
                break;
            }
            let chunk =
                js_sys::Reflect::get(&result, &JsValue::from_str("value")).map_err(|_| 0u16)?;
            let bytes = js_sys::Uint8Array::new(&chunk).to_vec();
            buffer.push_str(&take_text(&mut pending_bytes, &bytes));
            let events = drain_events(&mut buffer);
            if !events.is_empty() {
                on_events(events);
            }
        }
        Ok(())
    }
}
