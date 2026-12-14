//! The packaging screen (`/brew/packaging`): package a conditioning batch's litres from a vessel into a lot of units.
//! The form posts `POST /brew/packaging-runs` with `{batch, vessel, format, count, litres}`. The server checks that the
//! vessel holds the batch and the litres, and gives the lot its code from the batch. A refusal is shown as the server
//! sends it. The screen checks that the count is a whole number above zero and the litres a positive number before
//! anything is sent.

use std::any::Any;
use std::rc::Rc;

use serde_json::json;
use tpt_app_erp_core::api::Method;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::ui;
use tpt_app_erp_resource::call_server;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::CELLAR;

/// The packaging form as typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackagingDraft {
    pub batch: String,
    pub vessel: String,
    pub format: String,
    pub count: String,
    pub litres: String,
}

/// What the last run said.
#[derive(Clone, Debug, PartialEq)]
pub enum Post {
    Idle,
    InFlight,
    Done(String),
    Failed(String),
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum PackagingMsg {
    /// A form box changed. `field` is `batch`, `vessel`, `format`, `count` or `litres`.
    Typed { field: &'static str, text: String },
    /// Send the packaging run on the form.
    Send,
}

/// The per-app state of the packaging screen.
pub struct PackagingState {
    pub draft: Signal<PackagingDraft>,
    pub post: Signal<Post>,
}

impl Default for PackagingState {
    fn default() -> Self {
        Self {
            draft: Signal::new(PackagingDraft::default()),
            post: Signal::new(Post::Idle),
        }
    }
}

/// The packaging module at `/brew/packaging`.
pub struct PackagingModule;

impl Module for PackagingModule {
    fn id(&self) -> &'static str {
        "brew-packaging"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/brew/packaging",
            Access::Roles(CELLAR),
            move |_: &Params| screen(&packaging_of(&screen_state)),
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<PackagingMsg>() else {
            return Update::Ignored;
        };
        let st = packaging_of(state);
        match message {
            PackagingMsg::Typed { field, text } => {
                let mut draft = st.draft.get();
                match *field {
                    "batch" => draft.batch = text.clone(),
                    "vessel" => draft.vessel = text.clone(),
                    "format" => draft.format = text.clone(),
                    "count" => draft.count = text.clone(),
                    _ => draft.litres = text.clone(),
                }
                st.draft.set(draft);
            }
            PackagingMsg::Send => match packaging_request(&st.draft.get()) {
                Ok(body) => {
                    st.post.set(Post::InFlight);
                    let post = st.post.clone();
                    let done = format!(
                        "Packaged {} units from batch {}.",
                        st.draft.get().count.trim(),
                        st.draft.get().batch.trim()
                    );
                    call_server(
                        state,
                        Method::Post,
                        "/brew/packaging-runs".to_string(),
                        Some(body),
                        move |result| match result {
                            Ok(_) => post.set(Post::Done(done)),
                            Err(error) => post.set(Post::Failed(error.user_message())),
                        },
                    );
                }
                Err(message) => st.post.set(Post::Failed(message)),
            },
        }
        Update::Stay
    }
}

/// The packaging state of this app.
pub fn packaging_of(state: &AppState) -> Rc<PackagingState> {
    state.module_state::<PackagingState>()
}

/// Check the packaging form and build the body. The batch and vessel ids must be filled in, the count a whole number
/// above zero, and the litres a positive number. The format may be blank; the server reads it as typed.
pub fn packaging_request(draft: &PackagingDraft) -> Result<String, String> {
    let batch = draft.batch.trim();
    let vessel = draft.vessel.trim();
    if batch.is_empty() || vessel.is_empty() {
        return Err("Enter the batch and the vessel it is packaged from.".into());
    }
    let count: u32 = draft
        .count
        .trim()
        .parse()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| "Enter the number of units as a whole number above zero.".to_string())?;
    let litres = draft.litres.trim();
    match litres.parse::<f64>() {
        Ok(value) if value.is_finite() && value > 0.0 => {}
        _ => return Err("Enter the litres packaged as a positive number.".into()),
    }
    let mut body = json!({
        "batch": batch,
        "vessel": vessel,
        "count": count,
        "litres": litres,
    });
    let format = draft.format.trim();
    if !format.is_empty() {
        body["format"] = json!(format);
    }
    Ok(body.to_string())
}

/// The packaging screen body: the form and what the last run said.
pub fn screen(st: &PackagingState) -> UITree<Msg> {
    let draft = st.draft.get();
    let post = st.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Packaging run".to_string());
        c.text("Package a conditioning batch's litres from its vessel into a lot of units. The lot takes its code from the batch.".to_string());
        let fields: [(&'static str, &str, &str); 5] = [
            ("batch", "Batch id", draft.batch.as_str()),
            ("vessel", "Vessel id", draft.vessel.as_str()),
            (
                "format",
                "Format (for example 330 ml bottle)",
                draft.format.as_str(),
            ),
            ("count", "Units", draft.count.as_str()),
            ("litres", "Litres packaged", draft.litres.as_str()),
        ];
        for (field, label, value) in fields {
            c.input(value.to_string())
                .aria("label", label)
                .on_input(move |text| msg(PackagingMsg::Typed { field, text }));
        }
        let send = c
            .button("Record packaging run")
            .on_click(msg(PackagingMsg::Send));
        if in_flight {
            send.attr("disabled", "disabled");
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

fn msg(message: PackagingMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn draft(count: &str, litres: &str) -> PackagingDraft {
        PackagingDraft {
            batch: "b1".into(),
            vessel: "v1".into(),
            format: "330 ml bottle".into(),
            count: count.into(),
            litres: litres.into(),
        }
    }

    #[test]
    fn a_run_sends_the_batch_vessel_count_and_litres() {
        let body: Value =
            serde_json::from_str(&packaging_request(&draft("240", "79.2")).expect("sent")).unwrap();
        assert_eq!(body["batch"], json!("b1"));
        assert_eq!(body["vessel"], json!("v1"));
        assert_eq!(body["count"], json!(240));
        assert_eq!(body["litres"], json!("79.2"));
        assert_eq!(body["format"], json!("330 ml bottle"));
    }

    #[test]
    fn the_count_must_be_a_whole_number_above_zero() {
        assert!(packaging_request(&draft("2.5", "10")).is_err());
        assert!(packaging_request(&draft("0", "10")).is_err());
        assert!(packaging_request(&draft("many", "10")).is_err());
    }

    #[test]
    fn the_litres_must_be_a_positive_number() {
        assert!(packaging_request(&draft("10", "0")).is_err());
        assert!(packaging_request(&draft("10", "")).is_err());
    }

    #[test]
    fn a_blank_format_is_left_out() {
        let mut no_format = draft("10", "5");
        no_format.format = " ".into();
        let body: Value =
            serde_json::from_str(&packaging_request(&no_format).expect("sent")).unwrap();
        assert!(body.get("format").is_none());
    }
}
