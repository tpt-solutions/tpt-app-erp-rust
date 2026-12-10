//! The warehouse screens: stock at a bin, and receiving a lot. Each is a function of the state.

use tpt_app_erp_core::app::Msg;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::state::{check_receipt, PostState, Receipt, ReceiptField, Slot, WmsState};
use crate::{msg, LookupField, WmsMsg};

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
        );
        field(
            c,
            "Item",
            "wms-item",
            &receipt.item,
            ReceiptField::Item,
            &problems,
        );
        field(
            c,
            "Lot number",
            "wms-lot",
            &receipt.lot,
            ReceiptField::Lot,
            &problems,
        );
        field(
            c,
            "Quantity",
            "wms-qty",
            &receipt.qty,
            ReceiptField::Qty,
            &problems,
        );
        field(
            c,
            "Expiry (optional, YYYY-MM-DD)",
            "wms-expiry",
            &receipt.expiry,
            ReceiptField::Expiry,
            &problems,
        );
        field(
            c,
            "Stock version (optional, from Stock at a bin)",
            "wms-version",
            &receipt.version,
            ReceiptField::Version,
            &problems,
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
fn field(
    c: &mut ContainerBuilder<Msg>,
    label: &str,
    id: &str,
    value: &str,
    which: ReceiptField,
    problems: &[(ReceiptField, String)],
) {
    let input = c
        .input(value.to_string())
        .aria("label", label)
        .on_input(move |v| msg(WmsMsg::Receipt(which, v)));
    if let Some((_, message)) = problems.iter().find(|(f, _)| *f == which) {
        input.aria("describedby", id);
        c.with(ui::field_error(id, message));
    }
}
