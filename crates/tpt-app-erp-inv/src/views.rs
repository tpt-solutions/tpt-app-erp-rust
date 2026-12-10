//! The inventory screens. Each is a function of the state, and each covers the empty, loading,
//! error and ready states (docs/domains/inv.md section 10).

use std::collections::HashMap;

use tpt_app_erp_core::app::Msg;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::state::{
    check_move, filter_stock, money_text, CountSheet, CountStatus, Filter, InvState, Item,
    MoveField, MoveForm, MoveRow, PostState, Slot, StockLevel, Valuation,
};
use crate::{msg, FilterField, InvMsg, MoveFormField};

/// Loading and failure states for a slot. A ready slot draws nothing here; the caller draws it.
fn status<T>(c: &mut ContainerBuilder<Msg>, slot: &Slot<T>) {
    match slot {
        Slot::Idle | Slot::Ready(_) => {}
        Slot::Loading(_) => {
            c.text("Loading…".to_string());
        }
        Slot::Failed(error) => {
            c.with(ui::alert(&error.user_message()));
        }
    }
}

/// The item list, one page at a time.
pub fn items(inv: &InvState) -> UITree<Msg> {
    let slot = inv.items.get();
    let page = inv.item_page.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Items".to_string());
        c.text("Items you stock. Select an item to see its levels and moves.".to_string());
        c.button("Load items").on_click(msg(InvMsg::LoadItems));
        match &slot {
            Slot::Ready(data) if data.items.is_empty() => {
                c.text("No items yet.".to_string());
            }
            Slot::Ready(data) => {
                item_table(c, &data.items);
                c.text(format!(
                    "Page {} of {} ({} items)",
                    data.page,
                    total_pages(data.total, data.per_page),
                    data.total
                ));
                if page > 1 {
                    c.button("Previous page")
                        .on_click(msg(InvMsg::ItemPage(page - 1)));
                }
                if u64::from(page) * u64::from(data.per_page) < data.total {
                    c.button("Next page")
                        .on_click(msg(InvMsg::ItemPage(page + 1)));
                }
            }
            other => status(c, other),
        }
    })
}

fn total_pages(total: u64, per_page: u32) -> u64 {
    if per_page == 0 {
        return 1;
    }
    total.div_ceil(u64::from(per_page)).max(1)
}

fn item_table(c: &mut ContainerBuilder<Msg>, items: &[Item]) {
    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
        t.data_grid(
            [
                "SKU",
                "Name",
                "Unit",
                "Tracking",
                "Reorder point",
                "Standard cost",
                "Active",
            ],
            items.iter().map(|item| {
                [
                    item.sku.clone(),
                    item.name.clone(),
                    item.unit.clone(),
                    item.tracking.label().to_string(),
                    item.reorder_point.to_string(),
                    item.cost_text(),
                    if item.active { "yes" } else { "no" }.to_string(),
                ]
            }),
        );
    }))
    .class("table-scroll");
    for item in items {
        c.button(format!("Show {}", item.sku))
            .on_click(Msg::Navigate(format!("/inv/items/{}", item.id)));
    }
}

/// The stock levels, narrowed by the item and location filters.
pub fn stock(inv: &InvState) -> UITree<Msg> {
    let filter = inv.stock_filter.get();
    let slot = inv.stock.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Stock by location".to_string());
        c.text(
            "On hand, reserved and available quantity for each item at each location.".to_string(),
        );
        filter_inputs(c, &filter);
        c.button("Load stock").on_click(msg(InvMsg::LoadStock));
        match &slot {
            Slot::Ready(levels) => {
                let shown = filter_stock(levels, &filter);
                if shown.is_empty() {
                    c.text("No stock matches.".to_string());
                } else {
                    stock_table(c, &shown);
                }
            }
            other => status(c, other),
        }
    })
}

fn filter_inputs(c: &mut ContainerBuilder<Msg>, filter: &Filter) {
    c.input(filter.item.clone())
        .aria("label", "Item id")
        .on_input(|v| msg(InvMsg::StockFilter(FilterField::Item, v)));
    c.input(filter.location.clone())
        .aria("label", "Location id")
        .on_input(|v| msg(InvMsg::StockFilter(FilterField::Location, v)));
}

fn stock_table(c: &mut ContainerBuilder<Msg>, levels: &[StockLevel]) {
    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
        t.data_grid(
            ["Item", "Location", "On hand", "Reserved", "Available"],
            levels.iter().map(|level| {
                [
                    level.item.clone(),
                    level.location.clone(),
                    level.on_hand.to_string(),
                    level.reserved.to_string(),
                    level.available.to_string(),
                ]
            }),
        );
    }))
    .class("table-scroll");
}

/// The record-move form and the result of the last post.
pub fn record_move(inv: &InvState) -> UITree<Msg> {
    let form: MoveForm = inv.move_form.get();
    let problems = check_move(&form);
    let post = inv.move_post.get();
    let in_flight = matches!(post, PostState::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Record a stock move".to_string());
        c.text(
            "Receipts go into a location, issues come out of one, and transfers move between two."
                .to_string(),
        );
        let fields: [(&str, &str, &str, MoveField, MoveFormField); 6] = [
            (
                "Item id",
                "inv-item",
                &form.item,
                MoveField::Item,
                MoveFormField::Item,
            ),
            (
                "From location id (blank for a receipt)",
                "inv-from",
                &form.from,
                MoveField::From,
                MoveFormField::From,
            ),
            (
                "To location id (blank for an issue)",
                "inv-to",
                &form.to,
                MoveField::To,
                MoveFormField::To,
            ),
            (
                "Quantity",
                "inv-qty",
                &form.qty,
                MoveField::Qty,
                MoveFormField::Qty,
            ),
            (
                "Reason (receipt, issue, transfer, adjustment, damage, found, count)",
                "inv-reason",
                &form.reason,
                MoveField::Reason,
                MoveFormField::Reason,
            ),
            (
                "Lot (required for lot-tracked items)",
                "inv-lot",
                &form.lot,
                MoveField::Lot,
                MoveFormField::Lot,
            ),
        ];
        for (label, id, value, which, field) in fields {
            move_field(c, label, id, value, which, &problems, field);
        }
        let disabled = !problems.is_empty() || in_flight;
        let submit = c.button("Record move").on_click(msg(InvMsg::PostMove));
        if disabled {
            submit.attr("disabled", "disabled");
        }
        match post {
            PostState::Idle | PostState::InFlight => {}
            PostState::Done(row) => {
                c.with(ui::live_text(&format!(
                    "Recorded move {} for {} at {}.",
                    row.id, row.qty, row.at
                )));
            }
            PostState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn move_field(
    c: &mut ContainerBuilder<Msg>,
    label: &str,
    id: &str,
    value: &str,
    which: MoveField,
    problems: &[(MoveField, String)],
    field: MoveFormField,
) {
    let input = c
        .input(value.to_string())
        .aria("label", label)
        .on_input(move |v| msg(InvMsg::MoveField(field, v)));
    if let Some((_, message)) = problems.iter().find(|(f, _)| *f == which) {
        input.aria("describedby", id);
        c.with(ui::field_error(id, message));
    }
}

/// The move history, newest first, optionally for one item.
pub fn moves(inv: &InvState) -> UITree<Msg> {
    let slot = inv.moves.get();
    let filter = inv.move_filter.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Stock moves".to_string());
        c.text("Every move, newest first. Moves are never edited; a mistake is fixed by a reversing move.".to_string());
        c.input(filter)
            .aria("label", "Item id (blank for every item)")
            .on_input(|v| msg(InvMsg::MoveFilter(v)));
        c.button("Load moves").on_click(msg(InvMsg::LoadMoves));
        match &slot {
            Slot::Ready(rows) if rows.is_empty() => {
                c.text("No moves yet.".to_string());
            }
            Slot::Ready(rows) => move_table(c, rows),
            other => status(c, other),
        }
    })
}

fn move_table(c: &mut ContainerBuilder<Msg>, rows: &[MoveRow]) {
    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
        t.data_grid(
            [
                "When", "Item", "Reason", "From", "To", "Qty", "Lot", "Actor",
            ],
            rows.iter().map(|row| {
                [
                    row.at.clone(),
                    row.item.clone(),
                    row.reason.wire().to_string(),
                    row.from.clone().unwrap_or_else(|| "none".into()),
                    row.to.clone().unwrap_or_else(|| "none".into()),
                    row.qty.to_string(),
                    row.lot.clone().unwrap_or_else(|| "none".into()),
                    row.actor.clone().unwrap_or_else(|| "unknown".into()),
                ]
            }),
        );
    }))
    .class("table-scroll");
}

/// One item: its levels and recent moves. Reached from the item list.
pub fn item_detail(inv: &InvState, item_id: &str) -> UITree<Msg> {
    let stock_slot = inv.stock.get();
    let moves_slot = inv.moves.get();
    let id = item_id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Item".to_string());
        c.button("Load levels and moves")
            .on_click(msg(InvMsg::ShowItem(id.clone())));
        c.heading(3, "Levels".to_string());
        match &stock_slot {
            Slot::Ready(levels) => {
                let mine: Vec<StockLevel> =
                    levels.iter().filter(|l| l.item == id).cloned().collect();
                if mine.is_empty() {
                    c.text("No stock of this item.".to_string());
                } else {
                    stock_table(c, &mine);
                }
            }
            other => status(c, other),
        }
        c.heading(3, "Recent moves".to_string());
        match &moves_slot {
            Slot::Ready(rows) if rows.is_empty() => {
                c.text("No moves for this item.".to_string());
            }
            Slot::Ready(rows) => move_table(c, rows),
            other => status(c, other),
        }
        c.button("Record a move")
            .on_click(Msg::Navigate("/inv/moves/new".to_string()));
    })
}

/// The valuation: each item's quantity, unit cost and value, with the total.
pub fn valuation(inv: &InvState) -> UITree<Msg> {
    let slot = inv.valuation.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Valuation".to_string());
        c.text("The server's valuation of stock on hand. The app shows its numbers and computes none of them.".to_string());
        c.button("Load valuation")
            .on_click(msg(InvMsg::LoadValuation));
        match &slot {
            Slot::Ready(valuation) => valuation_table(c, valuation),
            other => status(c, other),
        }
    })
}

fn valuation_table(c: &mut ContainerBuilder<Msg>, valuation: &Valuation) {
    if valuation.items.is_empty() {
        c.text("No stock is valued yet.".to_string());
    } else {
        c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
            t.data_grid(
                ["Item", "Quantity", "Unit cost", "Value"],
                valuation.items.iter().map(|line| {
                    [
                        line.item.clone(),
                        line.qty.to_string(),
                        money_text(&line.unit_cost),
                        money_text(&line.value),
                    ]
                }),
            );
        }))
        .class("table-scroll");
    }
    c.text(format!("Total: {}", money_text(&valuation.total)));
}

/// Open a count sheet for a location.
pub fn counts(inv: &InvState) -> UITree<Msg> {
    let location = inv.count_location.get();
    let post = inv.count_post.get();
    let in_flight = matches!(post, PostState::InFlight);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Count sheets".to_string());
        c.text("Open a sheet for a location, count it, then submit it. An approver posts the adjustments.".to_string());
        c.input(location)
            .aria("label", "Location id")
            .on_input(|v| msg(InvMsg::CountLocation(v)));
        let open = c
            .button("Open count sheet")
            .on_click(msg(InvMsg::OpenCount));
        if in_flight {
            open.attr("disabled", "disabled");
        }
        match post {
            PostState::Done(sheet) => {
                c.with(ui::live_text(&format!("Opened sheet {}.", sheet.id)));
                c.button("Open this sheet")
                    .on_click(Msg::Navigate(format!("/inv/counts/{}", sheet.id)));
            }
            PostState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            PostState::Idle | PostState::InFlight => {}
        }
    })
}

/// One count sheet: its lines, the counted quantities, and the transitions its status allows.
pub fn sheet(inv: &InvState, id: &str) -> UITree<Msg> {
    let slot = inv.count.get();
    let post = inv.count_post.get();
    let in_flight = matches!(post, PostState::InFlight);
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Count sheet".to_string());
        c.button("Load sheet").on_click(msg(InvMsg::LoadCount(id)));
        match &slot {
            Slot::Ready(sheet) => sheet_body(c, sheet, &inv.count_entries.get(), in_flight),
            other => status(c, other),
        }
        match post {
            PostState::Done(sheet) => {
                c.with(ui::live_text(&format!(
                    "Sheet {} is now {}.",
                    sheet.id,
                    sheet.status.label()
                )));
            }
            PostState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            PostState::Idle | PostState::InFlight => {}
        }
    })
}

fn sheet_body(
    c: &mut ContainerBuilder<Msg>,
    sheet: &CountSheet,
    entries: &HashMap<String, String>,
    in_flight: bool,
) {
    c.text(format!("Status: {}", sheet.status.label()));
    c.text(format!("Location: {}", sheet.location));
    let editable = matches!(sheet.status, CountStatus::Draft | CountStatus::Counting);
    for line in &sheet.lines {
        let value = entries
            .get(&line.item)
            .cloned()
            .unwrap_or_else(|| line.counted.map(|q| q.to_string()).unwrap_or_default());
        let item = line.item.clone();
        let input = c
            .input(value)
            .aria("label", format!("Counted quantity for {}", line.item));
        if editable {
            input.on_input(move |v| msg(InvMsg::CountEntry(item.clone(), v)));
        } else {
            input.attr("disabled", "disabled");
        }
        c.text(format!("Expected {}", line.expected));
    }
    if editable {
        let save = c.button("Save counts").on_click(msg(InvMsg::EnterCounts));
        if in_flight {
            save.attr("disabled", "disabled");
        }
    }
    // (button label, action, whether the status allows it). The server repeats the check.
    let actions = [
        (
            "Submit for approval",
            "submit",
            matches!(sheet.status, CountStatus::Counting),
        ),
        (
            "Approve and post adjustments",
            "approve",
            matches!(sheet.status, CountStatus::Submitted),
        ),
        (
            "Cancel sheet",
            "cancel",
            matches!(
                sheet.status,
                CountStatus::Draft | CountStatus::Counting | CountStatus::Submitted
            ),
        ),
    ];
    for (label, action, allowed) in actions {
        if allowed {
            let button = c
                .button(label)
                .on_click(msg(InvMsg::CountAction(action.to_string())));
            if in_flight {
                button.attr("disabled", "disabled");
            }
        }
    }
}
