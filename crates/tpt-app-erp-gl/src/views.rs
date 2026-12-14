//! The three GL screens: chart of accounts, account balance, and the journal entry form (spec 8.1).
//! Each view reads the loaded state, starts a load the first time it is shown, and builds the
//! body. Loading, empty, error and ready states are each written out, so no screen is blank.

use std::rc::Rc;

use tpt_app_erp_core::api::gl::{next_period_statuses, Account, Balance, BalanceRow, Side};
use tpt_app_erp_core::app::{AppState, Msg};
use tpt_app_erp_core::auth::POSTING_ROLES;
use tpt_app_erp_core::lines::SubmitBlock;
use tpt_app_erp_core::money::{format_amount, format_server_amount};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, UITree};

use crate::state::{
    accounts_slot, balance_sheet_slot, balance_slot_loaded, blocking_reason, income_slot, is_debit,
    periods_slot, trial_slot, Draft, GlState, PostState, Slot, SortKey,
};
use crate::{msg, GlMsg};

/// The trial balance (`GET /gl/trial-balance`): every account's totals. The server says whether
/// debits equal credits; the screen shows that answer and the server's totals, and sums nothing.
pub fn trial_balance(state: &AppState, gl: &Rc<GlState>) -> UITree<Msg> {
    let slot = trial_slot(state, gl);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Trial balance".to_string());
        c.button("Refresh").on_click(msg(GlMsg::LoadTrialBalance));
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading trial balance…");
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(tb) => {
                if tb.balanced {
                    c.text("The books balance: total debits equal total credits.");
                } else {
                    c.with(ui::alert(
                        "The books do not balance: total debits differ from total credits.",
                    ));
                }
                c.text(format!(
                    "Total debits {}, total credits {}.",
                    format_server_amount(&tb.total_debits),
                    format_server_amount(&tb.total_credits)
                ));
                if tb.rows.is_empty() {
                    c.text("No accounts for this tenant.");
                } else {
                    // A wrapper scrolls sideways on a narrow screen; the table keeps its columns.
                    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                        t.data_grid(
                            ["Code", "Name", "Type", "Debits", "Credits", "Balance"],
                            tb.rows.iter().map(|r| {
                                [
                                    r.code.clone(),
                                    r.name.clone(),
                                    r.kind.clone(),
                                    format_server_amount(&r.debits),
                                    format_server_amount(&r.credits),
                                    format_server_amount(&r.balance),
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

/// The income statement (`GET /gl/reports/income-statement`): revenue and expense from the posted
/// legs, with the server's totals. The screen shows the figures and sums nothing.
pub fn income_statement(state: &AppState, gl: &Rc<GlState>) -> UITree<Msg> {
    let slot = income_slot(state, gl);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Income statement".to_string());
        c.button("Refresh")
            .on_click(msg(GlMsg::LoadIncomeStatement));
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading income statement…");
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(statement) => {
                c.text(format!(
                    "Total revenue {}, total expense {}, net income {}.",
                    format_server_amount(&statement.total_revenue),
                    format_server_amount(&statement.total_expense),
                    format_server_amount(&statement.net_income)
                ));
                if statement.rows.is_empty() {
                    c.text("No revenue or expense postings.");
                } else {
                    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                        t.data_grid(
                            ["Account", "Type", "Amount"],
                            statement.rows.iter().map(|r| {
                                [
                                    r.name.clone(),
                                    r.kind.clone(),
                                    format_server_amount(&r.amount),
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

/// The balance sheet (`GET /gl/reports/balance-sheet`): assets, liabilities and equity, with the
/// server's totals and its answer on whether assets equal liabilities plus equity.
pub fn balance_sheet(state: &AppState, gl: &Rc<GlState>) -> UITree<Msg> {
    let slot = balance_sheet_slot(state, gl);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Balance sheet".to_string());
        c.button("Refresh").on_click(msg(GlMsg::LoadBalanceSheet));
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading balance sheet…");
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(sheet) => {
                if sheet.balanced {
                    c.text("The balance sheet balances: assets equal liabilities plus equity.");
                } else {
                    c.with(ui::alert(
                        "The balance sheet does not balance: assets differ from liabilities plus equity.",
                    ));
                }
                c.text(format!(
                    "Total assets {}, total liabilities {}, total equity {}, net income {}.",
                    format_server_amount(&sheet.total_assets),
                    format_server_amount(&sheet.total_liabilities),
                    format_server_amount(&sheet.total_equity),
                    format_server_amount(&sheet.net_income)
                ));
                balance_section(c, "Assets", &sheet.assets);
                balance_section(c, "Liabilities", &sheet.liabilities);
                balance_section(c, "Equity", &sheet.equity);
            }
        }
    })
}

/// One section of the balance sheet: a heading, then its accounts or a line saying there are none.
fn balance_section(c: &mut ContainerBuilder<Msg>, title: &str, rows: &[BalanceRow]) {
    c.heading(3, title.to_string());
    if rows.is_empty() {
        c.text(format!("No {} accounts.", title.to_lowercase()));
        return;
    }
    c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
        t.data_grid(
            ["Code", "Name", "Type", "Balance"],
            rows.iter().map(|r| {
                [
                    r.code.clone(),
                    r.name.clone(),
                    r.kind.clone(),
                    format_server_amount(&r.balance),
                ]
            }),
        );
    }))
    .class("table-scroll");
}

/// The periods and their close status (`GET /gl/periods`). A period's move buttons show only for the
/// posting roles, and only the steps the close allows from its status. The server checks each move;
/// a refused one is shown beside the list.
pub fn periods(state: &AppState, gl: &Rc<GlState>) -> UITree<Msg> {
    let slot = periods_slot(state, gl);
    let refused = gl.period_error.get();
    let can_move = state
        .session
        .current()
        .is_some_and(|session| session.has_any_role(POSTING_ROLES));
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Periods".to_string());
        c.button("Refresh").on_click(msg(GlMsg::LoadPeriods));
        if let Some(error) = &refused {
            c.with(ui::alert(&error.user_message()));
        }
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading periods…");
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(periods) if periods.is_empty() => {
                c.text("No periods for this tenant.");
            }
            Slot::Ready(periods) => {
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Period", "Status"],
                        periods.iter().map(|p| [p.name.clone(), p.status.clone()]),
                    );
                }))
                .class("table-scroll");
                if can_move {
                    for period in &periods {
                        for to in next_period_statuses(&period.status) {
                            c.button(format!("Move {} to {}", period.name, to))
                                .on_click(msg(GlMsg::MovePeriod {
                                    name: period.name.clone(),
                                    to: (*to).to_string(),
                                }));
                        }
                    }
                }
            }
        }
    })
}

/// Chart of accounts (spec UC2): a sortable table, with a link from each row to its balance.
pub fn accounts(state: &AppState, gl: &Rc<GlState>) -> UITree<Msg> {
    let slot = accounts_slot(state, gl);
    let sort = gl.sort.get();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Chart of accounts".to_string());
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading accounts…");
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(accounts) if accounts.is_empty() => {
                c.text("No accounts for this tenant.");
            }
            Slot::Ready(accounts) => {
                let sorted = sorted(&accounts, sort);
                c.text("Sort by");
                for (key, label) in [
                    (SortKey::Code, "Code"),
                    (SortKey::Name, "Name"),
                    (SortKey::Kind, "Type"),
                ] {
                    c.button(label)
                        .aria("pressed", if key == sort { "true" } else { "false" })
                        .on_click(msg(GlMsg::Sort(key)));
                }
                // A wrapper scrolls sideways on a narrow screen; the table keeps its columns.
                c.with(UITree::container(|t: &mut ContainerBuilder<Msg>| {
                    t.data_grid(
                        ["Code", "Name", "Type"],
                        sorted
                            .iter()
                            .map(|a| [a.code.clone(), a.name.clone(), a.kind.clone()]),
                    );
                }))
                .class("table-scroll");
                c.list(|list| {
                    for account in &sorted {
                        list.button(format!("Balance for {} {}", account.code, account.name))
                            .on_click(Msg::Navigate(format!("/gl/accounts/{}", account.id)));
                    }
                });
            }
        }
    })
}

/// The accounts in the order the user chose. Ties keep the server's order.
fn sorted(accounts: &[Account], key: SortKey) -> Vec<Account> {
    // One sort call for every key: each `sort_by` call is a separate copy of the sort code in the
    // wasm bundle, so the key is chosen inside the comparison instead.
    let mut out = accounts.to_vec();
    out.sort_by(|a, b| match key {
        SortKey::Code => a.code.cmp(&b.code),
        SortKey::Name => a.name.cmp(&b.name),
        SortKey::Kind => a.kind.cmp(&b.kind),
    });
    out
}

/// One account's balance (spec UC3). The figures are the server's, shown with two decimals.
pub fn balance(state: &AppState, gl: &Rc<GlState>, account_id: &str) -> UITree<Msg> {
    let slot = balance_slot_loaded(state, gl, account_id);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Account balance".to_string());
        match slot {
            Slot::Idle | Slot::Loading(_) => {
                c.text("Loading balance…");
            }
            Slot::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Slot::Ready(figures) => balance_figures(c, &figures),
        }
        c.button("Refresh balance")
            .on_click(msg(GlMsg::RefreshBalance(account_id.to_string())));
        c.button("Back to the chart of accounts")
            .on_click(Msg::Navigate("/gl".to_string()));
    })
}

fn balance_figures(c: &mut ContainerBuilder<Msg>, figures: &Balance) {
    c.text(format!("Account code {}", figures.code));
    c.text(format!("Debits {}", format_server_amount(&figures.debits)));
    c.text(format!(
        "Credits {}",
        format_server_amount(&figures.credits)
    ));
    // Signed on the account's normal side, as the server sends it.
    c.text(format!(
        "Balance {}",
        format_server_amount(&figures.balance)
    ));
}

/// Journal entry form (spec UC4). Only shown to roles that may post; the route guard decides that.
pub fn journal(state: &AppState, gl: &Rc<GlState>) -> UITree<Msg> {
    let accounts = accounts_slot(state, gl);
    let draft = gl.draft.get();
    let post = gl.post.get();
    let reason = blocking_reason(&draft);
    let in_flight = matches!(post, PostState::InFlight);
    let options = account_options(&accounts);

    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Post journal entry".to_string());
        c.text("Period");
        c.input(draft.period.clone())
            .aria("label", "Period")
            .on_input(|v| msg(GlMsg::Period(v)));
        c.text("Memo");
        c.input(draft.memo.clone())
            .aria("label", "Memo")
            .on_input(|v| msg(GlMsg::Memo(v)));

        if !matches!(accounts, Slot::Ready(_)) {
            c.text(match accounts {
                Slot::Failed(ref error) => error.user_message(),
                _ => "Loading accounts for the account picker…".to_string(),
            });
        }

        let parsed = draft.legs.parsed();
        for (index, row) in draft.legs.rows().iter().enumerate() {
            let number = index + 1;
            // An amount that was typed but does not parse is named next to its field. An empty
            // amount is not an error yet, because a new leg starts empty.
            let amount_error = match &parsed[index] {
                Err(e) if !row.amount_text.trim().is_empty() => Some(format!("{e}.")),
                _ => None,
            };
            let amount_error_id = format!("amount-error-leg-{number}");
            c.with(UITree::container(|leg: &mut ContainerBuilder<Msg>| {
                leg.text(format!("Leg {number}"));
                leg.select(options.clone(), row.kind.account.clone())
                    .aria("label", format!("Account for leg {number}"))
                    .on_input(move |v| msg(GlMsg::LegAccount(index, v)));
                let side = match row.kind.side {
                    Side::Debit => "debit",
                    _ => "credit",
                };
                leg.select([("debit", "Debit"), ("credit", "Credit")], side)
                    .aria("label", format!("Side for leg {number}"))
                    .on_input(move |v| {
                        let side = if v == "credit" {
                            Side::Credit
                        } else {
                            Side::Debit
                        };
                        msg(GlMsg::LegSide(index, side))
                    });
                leg.text("Amount");
                let amount = leg
                    .input(row.amount_text.clone())
                    .aria("label", format!("Amount for leg {number}"))
                    .on_input(move |v| msg(GlMsg::LegAmount(index, v)));
                if amount_error.is_some() {
                    amount.aria("describedby", amount_error_id.clone());
                }
                if let Some(message) = &amount_error {
                    leg.with(ui::field_error(&amount_error_id, message));
                }
                leg.button(format!("Remove leg {number}"))
                    .on_click(msg(GlMsg::RemoveLeg(index)));
            }))
            .class("leg-row");
        }
        c.button("Add leg").on_click(msg(GlMsg::AddLeg));

        c.with(ui::live_text(&balance_line(&draft)));

        let disabled = reason.is_some() || in_flight;
        let submit = c.button("Post entry").on_click(msg(GlMsg::Submit));
        if disabled {
            submit.attr("disabled", "disabled");
        }

        match post {
            PostState::Idle => {}
            PostState::InFlight => {
                c.text("Posting…");
            }
            PostState::Posted(id) => {
                c.text(format!("Posted transaction {id}."));
            }
            PostState::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
        }
    })
}

/// The `<option>` list for the account picker: a blank choice first, then each account.
fn account_options(accounts: &Slot<Vec<Account>>) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), "Choose an account".to_string())];
    if let Slot::Ready(list) = accounts {
        for account in list {
            options.push((
                account.id.clone(),
                format!("{} {}", account.code, account.name),
            ));
        }
    }
    options
}

/// The live line under the legs: "balanced", "out by X", or the first thing still missing.
/// Text only, so it does not rely on colour (spec 8.3).
fn balance_line(draft: &Draft) -> String {
    let totals = draft.legs.totals(is_debit);
    let figures = format!(
        "debits {}, credits {}",
        format_amount(totals.debits),
        format_amount(totals.credits)
    );
    match draft.legs.check(is_debit) {
        None => format!("Balanced: {figures}."),
        Some(SubmitBlock::Unbalanced { difference }) => {
            format!("Out by {}: {figures}.", format_amount(difference))
        }
        Some(_) => blocking_reason(draft).unwrap_or_else(|| format!("Not balanced: {figures}.")),
    }
}
