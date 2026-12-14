//! The handheld round (`/aqua/round`): the daily round one batch at a time, with large entry boxes and buttons for a phone
//! or tablet on the farm. It records through the same messages as the daily round (see [`daily`]), so the typed boxes
//! are shared with it: a number typed here is still there on the daily screen, and the same checks apply.
//!
//! The round reads `GET /aqua/batches` through the daily round's load. Moving to the next or previous batch changes only
//! which batch is on screen; nothing is sent until a record button is pressed.

use std::any::Any;
use std::rc::Rc;

use tpt_app_erp_core::app::{Access, AppState, Module, Msg, NavLink, Params, Screen, Update};
use tpt_app_erp_core::kit::report::Slot;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::daily::{self, daily_of, DailyMsg, DailyState, Entry, Post, Record, DAILY_ROLES};

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum RoundMsg {
    /// Load the batches for the round.
    Load,
    /// Show the next batch on the round.
    Next,
    /// Show the previous batch on the round.
    Previous,
}

/// The per-app state of the handheld round: the position in the batch list.
pub struct RoundState {
    pub index: Signal<usize>,
}

impl Default for RoundState {
    fn default() -> Self {
        Self {
            index: Signal::new(0),
        }
    }
}

/// The handheld round module at `/aqua/round`.
pub struct RoundModule;

impl Module for RoundModule {
    fn id(&self) -> &'static str {
        "aqua-round"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Round (handheld)",
            "/aqua/round",
            Access::Roles(DAILY_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/aqua/round",
            Access::Roles(DAILY_ROLES),
            move |_: &Params| {
                let round = round_of(&screen_state);
                screen(&round, &daily_of(&screen_state))
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<RoundMsg>() else {
            return Update::Ignored;
        };
        let round = round_of(state);
        match message {
            RoundMsg::Load => daily::load(state),
            RoundMsg::Next => {
                let count = batch_count(&daily_of(state));
                let next = round.index.get() + 1;
                if next < count {
                    round.index.set(next);
                }
            }
            RoundMsg::Previous => {
                round.index.set(round.index.get().saturating_sub(1));
            }
        }
        Update::Stay
    }
}

/// The handheld round state of this app.
pub fn round_of(state: &AppState) -> Rc<RoundState> {
    state.module_state::<RoundState>()
}

/// How many batches the round has, or zero before they are loaded.
fn batch_count(daily: &DailyState) -> usize {
    match daily.batches.slot.get() {
        Slot::Ready(list) => list.batches.len(),
        _ => 0,
    }
}

/// The position to show: the stored index, kept inside the list when the list is shorter than it was.
pub fn position(index: usize, count: usize) -> usize {
    if count == 0 {
        0
    } else {
        index.min(count - 1)
    }
}

/// The handheld round body: one batch, its figures, and its entry boxes and record buttons.
pub fn screen(round: &RoundState, daily: &DailyState) -> UITree<Msg> {
    let slot = daily.batches.slot.get();
    let typed = daily.typed.get();
    let post = daily.post.get();
    let in_flight = matches!(post, Post::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Daily round, handheld".to_string());
        c.button("Load batches").on_click(msg_round(RoundMsg::Load));
        match &slot {
            Slot::Ready(list) if list.batches.is_empty() => {
                c.text("No batches yet.".to_string());
            }
            Slot::Ready(list) => {
                let count = list.batches.len();
                let at = position(round.index.get(), count);
                let batch = &list.batches[at];
                let id = daily::plain(&batch.id);
                let mine = typed.get(&id).cloned().unwrap_or_default();
                c.text(format!(
                    "Batch {} of {count}: {id}, {}.",
                    at + 1,
                    batch.species
                ));
                c.text(format!(
                    "{} fish alive, mean {} g, {}.",
                    batch.count,
                    daily::plain(&batch.mean_weight_g),
                    daily::plain(&batch.status)
                ));
                let previous = c
                    .button("Previous batch")
                    .on_click(msg_round(RoundMsg::Previous));
                if at == 0 {
                    previous.attr("disabled", "disabled");
                }
                let next = c.button("Next batch").on_click(msg_round(RoundMsg::Next));
                if at + 1 >= count {
                    next.attr("disabled", "disabled");
                }
                entry(c, &id, Entry::Feed, "Feed (kg)", &mine.feed);
                record_button(c, &id, Record::Feed, "Record feed", in_flight);
                entry(c, &id, Entry::Mortality, "Deaths", &mine.mortality);
                record_button(c, &id, Record::Mortality, "Record deaths", in_flight);
                entry(
                    c,
                    &id,
                    Entry::SampleCount,
                    "Sample count",
                    &mine.sample_count,
                );
                entry(
                    c,
                    &id,
                    Entry::SampleMean,
                    "Sample mean weight (g)",
                    &mine.sample_mean,
                );
                record_button(c, &id, Record::Sample, "Record sample", in_flight);
            }
            Slot::Loading(_) => {
                c.text("Loading…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Idle => {}
        }
        match &post {
            Post::Done(text) => {
                c.with(ui::live_text(text));
            }
            Post::Failed(text) => {
                c.with(ui::alert(text));
            }
            Post::Idle | Post::InFlight => {}
        }
    })
}

fn entry(c: &mut ContainerBuilder<Msg>, batch: &str, which: Entry, label: &str, value: &str) {
    let batch = batch.to_string();
    c.input(value.to_string())
        .aria("label", format!("{label} for batch {batch}"))
        .on_input(move |text| {
            Msg::Module(Rc::new(DailyMsg::Typed {
                batch: batch.clone(),
                entry: which,
                text,
            }))
        });
}

fn record_button(
    c: &mut ContainerBuilder<Msg>,
    batch: &str,
    record: Record,
    label: &str,
    in_flight: bool,
) {
    let button = c
        .button(format!("{label} for batch {batch}"))
        .on_click(Msg::Module(Rc::new(DailyMsg::Record {
            batch: batch.to_string(),
            record,
        })));
    if in_flight {
        button.attr("disabled", "disabled");
    }
}

fn msg_round(message: RoundMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_stays_inside_the_list() {
        assert_eq!(position(0, 0), 0);
        assert_eq!(position(5, 2), 1);
        assert_eq!(position(1, 3), 1);
    }
}
