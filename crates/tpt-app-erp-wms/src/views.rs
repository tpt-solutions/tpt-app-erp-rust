//! The warehouse screens: stock at a bin, and receiving a lot. Each is a function of the state.

use tpt_app_erp_core::app::Msg;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::state::{
    check_count, check_pick, check_receipt, check_wave, Adjustment, CountPost, CountReason,
    CountStart, MoveState, Pallet, Pick, PickField, PickListState, PickState, PostState, Receipt,
    ReceiptField, Slot, WaveState, WmsState,
};
use crate::{msg, LookupField, WmsMsg};
use tpt_app_erp_core::api::ApiError;

/// The stock lookup and its result.
pub fn stock(wms: &WmsState) -> UITree<Msg> {
    let lookup = wms.lookup.get();
    let slot = wms.stock.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Stock at a bin".to_string());
        c.text("Shows the on-hand quantity and the lots for one item at one bin.".to_string());
        c.input(lookup.bin.clone())
            .aria("label", "Bin")
            .on_input(|v| msg(WmsMsg::Lookup(LookupField::Bin, v)));
        c.input(lookup.item.clone())
            .aria("label", "Item")
            .on_input(|v| msg(WmsMsg::Lookup(LookupField::Item, v)));
        c.button("Show stock").on_click(msg(WmsMsg::ShowStock));
        match slot {
            Slot::Idle => {}
            Slot::Loading(_) => {
                c.text("Loading stock…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(stock) => {
                c.text(format!("On hand: {}", stock.on_hand));
                c.text(format!("Version: {}", stock.version));
                if stock.lots.is_empty() {
                    c.text("No lots at this bin.".to_string());
                } else {
                    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                        t.data_grid(
                            ["Lot", "Expiry", "On hand", "Serials"],
                            stock.lots.iter().map(|lot| {
                                [
                                    lot.lot.clone(),
                                    lot.expiry.clone().unwrap_or_else(|| "none".into()),
                                    lot.on_hand.to_string(),
                                    lot.serials.len().to_string(),
                                ]
                            }),
                        );
                    }))
                    .class("table-scroll");
                }
            }
        }
    })
}

/// The receipt form, its field errors, and the result of the last post.
pub fn receive(wms: &WmsState) -> UITree<Msg> {
    let receipt: Receipt = wms.receipt.get();
    let problems = check_receipt(&receipt);
    let in_flight = matches!(wms.post.get(), PostState::InFlight);
    let post = wms.post.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Receive a lot".to_string());
        c.text(
            "Enter the whole quantity received. Quantities are whole numbers; weighed goods are not received here yet."
                .to_string(),
        );
        field(
            c,
            "Bin",
            "wms-bin",
            &receipt.bin,
            ReceiptField::Bin,
            &problems,
            WmsMsg::Receipt,
        );
        field(
            c,
            "Item",
            "wms-item",
            &receipt.item,
            ReceiptField::Item,
            &problems,
            WmsMsg::Receipt,
        );
        field(
            c,
            "Lot number",
            "wms-lot",
            &receipt.lot,
            ReceiptField::Lot,
            &problems,
            WmsMsg::Receipt,
        );
        field(
            c,
            "Quantity",
            "wms-qty",
            &receipt.qty,
            ReceiptField::Qty,
            &problems,
            WmsMsg::Receipt,
        );
        field(
            c,
            "Expiry (optional, YYYY-MM-DD)",
            "wms-expiry",
            &receipt.expiry,
            ReceiptField::Expiry,
            &problems,
            WmsMsg::Receipt,
        );
        field(
            c,
            "Stock version (optional, from Stock at a bin)",
            "wms-version",
            &receipt.version,
            ReceiptField::Version,
            &problems,
            WmsMsg::Receipt,
        );
        let disabled = !problems.is_empty() || in_flight;
        let submit = c.button("Post receipt").on_click(msg(WmsMsg::PostReceipt));
        if disabled {
            submit.attr("disabled", "disabled");
        }
        match post {
            PostState::Idle => {}
            PostState::InFlight => {
                c.text("Posting the receipt…".to_string());
            }
            PostState::Received(done) => {
                c.with(ui::live_text(&format!(
                    "Received {} unit(s) of lot {}. On hand is now {}, version {}.",
                    done.qty, done.lot, done.on_hand, done.version
                )));
            }
            PostState::VersionChanged => {
                c.with(ui::alert(
                    "The stock changed since you read it. Show the stock again, then post the receipt with its new version.",
                ));
            }
            PostState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

/// One labelled text input. A problem with the field is shown beside it and linked to it.
fn field<F>(
    c: &mut ContainerBuilder<Msg>,
    label: &str,
    id: &str,
    value: &str,
    which: F,
    problems: &[(F, String)],
    to_msg: fn(F, String) -> WmsMsg,
) where
    F: Copy + PartialEq + Send + Sync + 'static,
{
    let input = c
        .input(value.to_string())
        .aria("label", label)
        .on_input(move |v| msg(to_msg(which, v)));
    if let Some((_, message)) = problems.iter().find(|(f, _)| *f == which) {
        input.aria("describedby", id);
        c.with(ui::field_error(id, message));
    }
}

/// The pick form and the result of the last pick.
pub fn pick(wms: &WmsState) -> UITree<Msg> {
    let form: Pick = wms.pick.get();
    let problems = check_pick(&form);
    let state = wms.pick_post.get();
    let in_flight = matches!(state, PickState::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Pick from a bin".to_string());
        c.text(
            "Take a whole quantity of an item from one bin. Leave the lot blank to take the earliest-expiring lots first."
                .to_string(),
        );
        field(
            c,
            "Item",
            "wms-pick-item",
            &form.item,
            PickField::Item,
            &problems,
            WmsMsg::Pick,
        );
        field(
            c,
            "Bin",
            "wms-pick-bin",
            &form.bin,
            PickField::Bin,
            &problems,
            WmsMsg::Pick,
        );
        field(
            c,
            "Quantity",
            "wms-pick-qty",
            &form.qty,
            PickField::Qty,
            &problems,
            WmsMsg::Pick,
        );
        field(
            c,
            "Lot (optional)",
            "wms-pick-lot",
            &form.lot,
            PickField::Lot,
            &problems,
            WmsMsg::Pick,
        );
        field(
            c,
            "Stock version (optional, from Stock at a bin)",
            "wms-pick-version",
            &form.version,
            PickField::Version,
            &problems,
            WmsMsg::Pick,
        );
        let disabled = !problems.is_empty() || in_flight;
        let submit = c.button("Pick stock").on_click(msg(WmsMsg::PickStock));
        if disabled {
            submit.attr("disabled", "disabled");
        }
        match state {
            PickState::Idle => {}
            PickState::InFlight => {
                c.text("Picking…".to_string());
            }
            PickState::Picked(done) => {
                let taken: Vec<String> = done
                    .consumed
                    .iter()
                    .map(|taken_from| format!("{} from lot {}", taken_from.qty, taken_from.lot))
                    .collect();
                c.with(ui::live_text(&format!("Picked: {}.", taken.join(", "))));
            }
            PickState::VersionChanged => {
                c.with(ui::alert(
                    "The stock changed since you read it. Show the stock again, then pick with its new version.",
                ));
            }
            PickState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

/// One pallet: where it is, what it holds, and (for a receiving role) a move to another bin.
pub fn pallet(wms: &WmsState, lpn: &str, slot: Slot<Pallet>, can_move: bool) -> UITree<Msg> {
    let move_state = wms.move_post.get();
    let bin = wms.move_bin.get();
    let in_flight = matches!(move_state, MoveState::InFlight);
    let lpn_owned = lpn.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, format!("Pallet {lpn}"));
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading pallet…".to_string());
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(pallet) => {
                c.text(format!("At bin: {}", pallet.location));
                if pallet.lines.is_empty() {
                    c.text("This pallet holds no stock.".to_string());
                } else {
                    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                        t.data_grid(
                            ["Item", "Lot", "Qty"],
                            pallet.lines.iter().map(|line| {
                                [line.sku.clone(), line.lot.clone(), line.qty.to_string()]
                            }),
                        );
                    }))
                    .class("table-scroll");
                }
            }
        }
        if can_move {
            c.input(bin.clone())
                .aria("label", "Move to bin")
                .on_input(|v| msg(WmsMsg::MoveBin(v)));
            let submit = c
                .button("Move pallet")
                .on_click(msg(WmsMsg::MovePallet(lpn_owned.clone())));
            if bin.trim().is_empty() || in_flight {
                submit.attr("disabled", "disabled");
            }
        }
        match move_state {
            MoveState::Idle => {}
            MoveState::InFlight => {
                c.text("Moving the pallet…".to_string());
            }
            MoveState::Moved { lpn: moved, bin } if moved == lpn_owned => {
                c.with(ui::live_text(&format!(
                    "Moved pallet {moved} to bin {bin}."
                )));
            }
            MoveState::Moved { .. } => {}
            MoveState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

/// The cycle count screen: start a count for a bin, enter the counted quantities, reconcile.
pub fn counts(wms: &WmsState) -> UITree<Msg> {
    let start = wms.count_start.get();
    let start_busy = matches!(start, CountStart::InFlight);
    let bin = wms.count_bin.get();
    let task = wms.count.get();
    let entries = wms.count_entries.get();
    let reason = wms.count_reason.get();
    let post = wms.count_post.get();
    let post_busy = matches!(post, CountPost::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Cycle counts".to_string());
        c.text("Start a count for one bin, then enter what was counted for each item.".to_string());
        c.input(bin.clone())
            .aria("label", "Bin to count")
            .on_input(|v| msg(WmsMsg::CountBin(v)));
        let start_button = c.button("Start count").on_click(msg(WmsMsg::StartCount));
        if bin.trim().is_empty() || start_busy {
            start_button.attr("disabled", "disabled");
        }
        match start {
            CountStart::Idle | CountStart::InFlight => {}
            CountStart::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
        let Some(task) = task else {
            if start_busy {
                c.text("Starting the count…".to_string());
            }
            return;
        };
        c.heading(3, format!("Count of bin {}", task.bin));
        if task.lines.is_empty() {
            c.text("This bin has no items to count.".to_string());
        }
        let problems = check_count(&task, &entries, reason);
        for line in &task.lines {
            let value = entries.get(line).cloned().unwrap_or_default();
            let id = format!("wms-count-{line}");
            let line_problem = problems.iter().find(|p| p.contains(line.as_str()));
            let input = c
                .input(value)
                .aria("label", format!("Counted quantity for {line}"))
                .on_input({
                    let line = line.clone();
                    move |v| msg(WmsMsg::CountEntry(line.clone(), v))
                });
            if let Some(message) = line_problem {
                input.aria("describedby", &id);
                c.with(ui::field_error(&id, message));
            }
        }
        c.text("Reason for the adjustment:".to_string());
        for choice in CountReason::ALL {
            let label = choice.code();
            let pressed = reason == Some(choice);
            let button = c.button(label).on_click(msg(WmsMsg::CountReason(choice)));
            button.attr("aria-pressed", if pressed { "true" } else { "false" });
        }
        let post_button = c.button("Reconcile count").on_click(msg(WmsMsg::PostCount));
        if !problems.is_empty() || post_busy {
            post_button.attr("disabled", "disabled");
        }
        match post {
            CountPost::Idle => {}
            CountPost::InFlight => {
                c.text("Reconciling the count…".to_string());
            }
            CountPost::Done(results) => {
                c.with(ui::live_text("The count is reconciled."));
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        [
                            "Item",
                            "Expected",
                            "Counted",
                            "Change",
                            "Reason",
                            "New on hand",
                        ],
                        results.iter().map(|r: &Adjustment| {
                            [
                                r.item.clone(),
                                r.expected.to_string(),
                                r.counted.to_string(),
                                r.delta.to_string(),
                                r.reason.clone(),
                                r.new_on_hand.to_string(),
                            ]
                        }),
                    );
                }))
                .class("table-scroll");
            }
            CountPost::Failed(ApiError::NotFound) => {
                c.with(ui::alert(
                    "This count was already reconciled or no longer exists. Start a new count for the bin.",
                ));
            }
            CountPost::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

/// The wave planner: the bins to order, the strategy the server picked, and the route it gives.
pub fn wave(wms: &WmsState) -> UITree<Msg> {
    let bins = wms.wave_bins.get();
    let state = wms.wave.get();
    let checked = check_wave(&bins);
    let problem = checked.as_ref().err().map(|p| p.join(" "));
    let in_flight = matches!(state, WaveState::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Plan a wave".to_string());
        c.text(
            "Order the bins of one pick list by walking distance. Enter each bin as its id, then x and y, and separate bins with semicolons."
                .to_string(),
        );
        let input = c
            .input(bins.clone())
            .aria("label", "Bins in the wave")
            .on_input(|v| msg(WmsMsg::WaveBins(v)));
        if let Some(message) = &problem {
            input.aria("describedby", "wms-wave-bins");
            c.with(ui::field_error("wms-wave-bins", message));
        }
        let submit = c.button("Plan wave").on_click(msg(WmsMsg::PlanWave));
        if checked.is_err() || in_flight {
            submit.attr("disabled", "disabled");
        }
        match state {
            WaveState::Idle => {}
            WaveState::InFlight => {
                c.text("Planning the wave…".to_string());
            }
            WaveState::Planned(plan) => {
                c.with(ui::live_text(&format!(
                    "Wave {} is planned. Give the pickers this wave id: {}.",
                    plan.id, plan.id
                )));
                let name = match plan.best.as_str() {
                    "naive" => "naive order",
                    "nearest_neighbor" => "nearest neighbour",
                    "batch" => "batch",
                    _ => "S-shape",
                };
                let d = &plan.distances;
                let best = match plan.best.as_str() {
                    "naive" => d.naive,
                    "nearest_neighbor" => d.nearest_neighbor,
                    "batch" => d.batch,
                    _ => d.s_shape,
                };
                c.with(ui::live_text(&format!(
                    "Best route: {name}, {best:.1} units of travel for {} bins.",
                    plan.route.len()
                )));
                let rows = [
                    ["Naive order".to_string(), format!("{:.1}", d.naive)],
                    [
                        "Nearest neighbour".to_string(),
                        format!("{:.1}", d.nearest_neighbor),
                    ],
                    ["Batch".to_string(), format!("{:.1}", d.batch)],
                    ["S-shape".to_string(), format!("{:.1}", d.s_shape)],
                ];
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(["Strategy", "Travel"], rows);
                }))
                .class("table-scroll");
                c.text("Walk the bins in this order:".to_string());
                for (index, bin) in plan.route.iter().enumerate() {
                    c.text(format!("{}. {}", index + 1, bin));
                }
            }
            WaveState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

/// The pick list in route order: one bin per line, for a handheld. A picker enters the wave id
/// (typed or scanned), and the list shows the bins in the order to walk them.
pub fn pick_list(wms: &WmsState) -> UITree<Msg> {
    let wave = wms.pick_list_wave.get();
    let state = wms.pick_list.get();
    let loading = matches!(state, PickListState::Loading);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Pick list".to_string());
        c.input(wave.clone())
            .aria("label", "Wave id")
            .on_input(|v| msg(WmsMsg::PickListWave(v)));
        let submit = c
            .button("Load pick list")
            .on_click(msg(WmsMsg::LoadPickList));
        if wave.trim().is_empty() || loading {
            submit.attr("disabled", "disabled");
        }
        match state {
            PickListState::Idle => {}
            PickListState::Loading => {
                c.text("Loading the pick list…".to_string());
            }
            PickListState::Loaded(pick) => {
                c.heading(3, format!("Wave {}: walk the bins in this order", pick.id));
                if pick.route.is_empty() {
                    c.text("This wave has no bins.".to_string());
                }
                for (index, bin) in pick.route.iter().enumerate() {
                    c.text(format!("{}. Bin {}", index + 1, bin));
                }
            }
            PickListState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}
