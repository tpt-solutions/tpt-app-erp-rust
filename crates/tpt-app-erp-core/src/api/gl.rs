//! The general-ledger calls the app makes (spec section 3.3, and the trial balance report). Field
//! names and shapes come from `examples/gl/src/http.rs` in tpt-erp-rust. Change them only together
//! with that file.

use serde::{Deserialize, Serialize};

use super::{ApiClient, ApiError, Method, Transport};
use crate::money::{self, BalanceCheck, MoneyError};

/// One account in the chart of accounts.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Account {
    pub id: String,
    pub code: String,
    pub name: String,
    /// The server's account kind, such as `asset` or `expense`. Shown as received.
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Deserialize)]
struct AccountsEnvelope {
    accounts: Vec<Account>,
}

/// One account's totals. Amounts are decimal strings in the reporting currency.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Balance {
    pub id: String,
    pub code: String,
    pub debits: String,
    pub credits: String,
    /// Signed on the account's normal side. Shown as received.
    pub balance: String,
    /// The server's per-account counter. Opaque to the app.
    pub version: serde_json::Value,
}

/// Which side of the ledger a leg sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Side {
    Debit,
    Credit,
}

/// One leg of a journal entry, as sent to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Leg {
    pub account: String,
    pub side: Side,
    /// A positive decimal string at minor-unit scale, for example `"100.00"`.
    pub amount: String,
}

/// A journal entry to post. Serialises to the body `POST /gl/journal` expects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct PostRequest {
    pub period: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub memo: String,
    pub entries: Vec<Leg>,
}

impl Leg {
    pub fn new(account: impl Into<String>, side: Side, amount: impl Into<String>) -> Self {
        Self {
            account: account.into(),
            side,
            amount: amount.into(),
        }
    }
}

impl PostRequest {
    pub fn new(period: impl Into<String>, memo: impl Into<String>, entries: Vec<Leg>) -> Self {
        Self {
            period: period.into(),
            memo: memo.into(),
            entries,
        }
    }
}

/// The server's answer to a successful post.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Posted {
    pub transaction_id: String,
}

/// A problem found before sending. These mirror the server's rules so the form can explain them
/// first. The server still decides.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DraftError {
    /// The period is blank.
    NoPeriod,
    /// Fewer than two legs.
    TooFewLegs,
    /// A leg has no account chosen.
    MissingAccount { leg: usize },
    /// A leg amount does not parse, or breaks the minor-unit rule.
    BadAmount { leg: usize, reason: MoneyError },
    /// Debits and credits differ.
    Unbalanced { difference: String },
}

/// Check a draft entry against the rules the server applies. Returns the first problem found.
pub fn check_draft(request: &PostRequest) -> Result<BalanceCheck, DraftError> {
    if request.period.trim().is_empty() {
        return Err(DraftError::NoPeriod);
    }
    if request.entries.len() < 2 {
        return Err(DraftError::TooFewLegs);
    }
    let mut debits = Vec::new();
    let mut credits = Vec::new();
    for (leg_index, leg) in request.entries.iter().enumerate() {
        if leg.account.trim().is_empty() {
            return Err(DraftError::MissingAccount { leg: leg_index });
        }
        let amount = money::parse_amount(&leg.amount).map_err(|reason| DraftError::BadAmount {
            leg: leg_index,
            reason,
        })?;
        match leg.side {
            Side::Debit => debits.push(amount),
            Side::Credit => credits.push(amount),
        }
    }
    let check = BalanceCheck::of(&debits, &credits);
    if check.is_balanced() {
        Ok(check)
    } else {
        Err(DraftError::Unbalanced {
            difference: money::format_amount(check.difference()),
        })
    }
}

fn parse<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, ApiError> {
    serde_json::from_str(body).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Read the body of `GET /gl/accounts`.
pub fn decode_accounts(body: &str) -> Result<Vec<Account>, ApiError> {
    parse::<AccountsEnvelope>(body).map(|e| e.accounts)
}

/// Read the body of `GET /gl/accounts/{id}/balance`.
pub fn decode_balance(body: &str) -> Result<Balance, ApiError> {
    parse(body)
}

/// One account's line on the trial balance. Amounts are decimal strings, as the server sends them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct TrialRow {
    pub id: String,
    pub code: String,
    pub name: String,
    /// The server's account kind, shown as received.
    #[serde(rename = "type")]
    pub kind: String,
    pub debits: String,
    pub credits: String,
    /// Signed on the account's normal side. Shown as received.
    pub balance: String,
}

/// The trial balance (`GET /gl/trial-balance`): every account's totals, and whether debits equal
/// credits. The app shows `balanced` as the server computed it and never sums the rows itself.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct TrialBalance {
    pub balanced: bool,
    pub total_debits: String,
    pub total_credits: String,
    pub rows: Vec<TrialRow>,
}

/// Read the body of `GET /gl/trial-balance`.
pub fn decode_trial_balance(body: &str) -> Result<TrialBalance, ApiError> {
    parse(body)
}

/// One revenue or expense line on the income statement.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct IncomeRow {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub amount: String,
}

/// The income statement (`GET /gl/reports/income-statement`): revenue, expense and net income from the
/// posted legs. Amounts are decimal strings, shown as received.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct IncomeStatement {
    pub rows: Vec<IncomeRow>,
    pub total_revenue: String,
    pub total_expense: String,
    pub net_income: String,
}

/// One account on the balance sheet.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct BalanceRow {
    pub code: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub balance: String,
}

/// The balance sheet (`GET /gl/reports/balance-sheet`). `balanced` is the server's answer: assets equal
/// liabilities plus equity.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct BalanceSheet {
    pub balanced: bool,
    pub assets: Vec<BalanceRow>,
    pub liabilities: Vec<BalanceRow>,
    pub equity: Vec<BalanceRow>,
    pub total_assets: String,
    pub total_liabilities: String,
    pub total_equity: String,
    pub net_income: String,
}

/// Read the body of `GET /gl/reports/income-statement`.
pub fn decode_income_statement(body: &str) -> Result<IncomeStatement, ApiError> {
    parse(body)
}

/// Read the body of `GET /gl/reports/balance-sheet`.
pub fn decode_balance_sheet(body: &str) -> Result<BalanceSheet, ApiError> {
    parse(body)
}

/// One accounting period and its close status, as the server names them (`name` is also the period's
/// route id). `status` is the server's status name: `open`, `soft_close`, `reconciling`, `closed` or
/// `locked`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct Period {
    pub name: String,
    pub status: String,
}

#[derive(Deserialize)]
struct PeriodsEnvelope {
    periods: Vec<Period>,
}

#[derive(Serialize)]
struct PeriodMove<'a> {
    to: &'a str,
}

/// Read the body of `GET /gl/periods`.
pub fn decode_periods(body: &str) -> Result<Vec<Period>, ApiError> {
    parse::<PeriodsEnvelope>(body).map(|e| e.periods)
}

/// Read the body of a successful `POST /gl/periods/{name}/transition`.
pub fn decode_period(body: &str) -> Result<Period, ApiError> {
    parse(body)
}

/// The body of `POST /gl/periods/{name}/transition`: the status to move to, by its name.
pub fn period_move_body(to: &str) -> String {
    serde_json::to_string(&PeriodMove { to }).unwrap_or_default()
}

/// The steps the close allows from `status`, as the advisory copy the screen offers. The server
/// checks every move again and answers 409 for one it does not allow; this table only decides which
/// buttons to show. It follows the close graph in `examples/gl/src/close.rs` in tpt-erp-rust.
pub fn next_period_statuses(status: &str) -> &'static [&'static str] {
    match status {
        "open" => &["soft_close"],
        "soft_close" => &["reconciling", "open"],
        "reconciling" => &["closed", "soft_close"],
        "closed" => &["locked", "reconciling"],
        "locked" => &["closed"],
        _ => &[],
    }
}

/// Read the body of a successful `POST /gl/journal`.
pub fn decode_posted(body: &str) -> Result<Posted, ApiError> {
    parse(body)
}

/// Serialise a journal entry for `POST /gl/journal`.
pub fn encode_post(request: &PostRequest) -> Result<String, ApiError> {
    serde_json::to_string(request).map_err(|e| ApiError::Decode(e.to_string()))
}

/// `GET /gl/accounts`: the chart of accounts for the token's tenant.
pub async fn list_accounts<T: Transport>(
    client: &ApiClient<T>,
    token: &str,
) -> Result<Vec<Account>, ApiError> {
    let body = client
        .call(Method::Get, "/gl/accounts", Some(token), None)
        .await?;
    parse::<AccountsEnvelope>(&body).map(|e| e.accounts)
}

/// `GET /gl/accounts/{id}/balance`.
pub async fn account_balance<T: Transport>(
    client: &ApiClient<T>,
    token: &str,
    account_id: &str,
) -> Result<Balance, ApiError> {
    let path = format!("/gl/accounts/{account_id}/balance");
    let body = client.call(Method::Get, &path, Some(token), None).await?;
    parse(&body)
}

/// `POST /gl/journal`. Runs [`check_draft`] first, so an unbalanced entry is never sent.
pub async fn post_journal<T: Transport>(
    client: &ApiClient<T>,
    token: &str,
    request: &PostRequest,
) -> Result<Posted, ApiError> {
    if let Err(problem) = check_draft(request) {
        return Err(ApiError::Invalid(describe(&problem)));
    }
    let payload = serde_json::to_string(request).map_err(|e| ApiError::Decode(e.to_string()))?;
    let body = client
        .call(Method::Post, "/gl/journal", Some(token), Some(payload))
        .await?;
    parse(&body)
}

/// The sentence shown for a draft problem. The same wording the server-free checks use.
pub fn describe(problem: &DraftError) -> String {
    match problem {
        DraftError::NoPeriod => "Enter a period.".into(),
        DraftError::TooFewLegs => "An entry needs at least two legs.".into(),
        DraftError::MissingAccount { leg } => format!("Choose an account for leg {}.", leg + 1),
        DraftError::BadAmount { leg, reason } => format!("Leg {}: {reason}.", leg + 1),
        DraftError::Unbalanced { difference } => {
            format!("Debits and credits differ by {difference}.")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::api::{block_on, Request, Response};

    /// A transport that returns a canned response and records what it was asked to send.
    struct Canned {
        status: u16,
        body: String,
        seen: RefCell<Vec<Request>>,
    }

    impl Canned {
        fn new(status: u16, body: &str) -> Self {
            Self {
                status,
                body: body.to_string(),
                seen: RefCell::new(Vec::new()),
            }
        }
    }

    impl Transport for Canned {
        async fn send(&self, request: Request) -> Result<Response, ApiError> {
            self.seen.borrow_mut().push(request);
            Ok(Response::new(self.status, self.body.clone()))
        }
    }

    fn client(transport: Canned) -> ApiClient<Canned> {
        ApiClient::new("/api", transport)
    }

    fn leg(account: &str, side: Side, amount: &str) -> Leg {
        Leg {
            account: account.into(),
            side,
            amount: amount.into(),
        }
    }

    fn balanced_entry() -> PostRequest {
        PostRequest {
            period: "2026-12".into(),
            memo: String::new(),
            entries: vec![
                leg("1111", Side::Debit, "100.00"),
                leg("2222", Side::Credit, "100.00"),
            ],
        }
    }

    #[test]
    fn list_accounts_sends_bearer_and_parses_the_envelope() {
        let transport = Canned::new(
            200,
            r#"{"accounts":[{"id":"a1","code":"1000","name":"Cash","type":"asset"}]}"#,
        );
        let api = client(transport);
        let accounts = block_on(list_accounts(&api, "tok")).unwrap();
        assert_eq!(accounts[0].code, "1000");
        assert_eq!(accounts[0].kind, "asset");
        let sent = api.transport.seen.borrow();
        assert_eq!(sent[0].path, "/api/gl/accounts");
        assert_eq!(sent[0].bearer.as_deref(), Some("tok"));
        assert_eq!(sent[0].method, Method::Get);
    }

    #[test]
    fn balance_path_includes_the_account_id() {
        let transport = Canned::new(
            200,
            r#"{"id":"a1","code":"1000","debits":"5.00","credits":"0","balance":"5.00","version":3}"#,
        );
        let api = client(transport);
        let balance = block_on(account_balance(&api, "tok", "a1")).unwrap();
        assert_eq!(balance.balance, "5.00");
        assert_eq!(
            api.transport.seen.borrow()[0].path,
            "/api/gl/accounts/a1/balance"
        );
    }

    #[test]
    fn post_serialises_the_exact_wire_shape() {
        let transport = Canned::new(201, r#"{"transaction_id":"t-9"}"#);
        let api = client(transport);
        let posted = block_on(post_journal(&api, "tok", &balanced_entry())).unwrap();
        assert_eq!(posted.transaction_id, "t-9");
        let sent = api.transport.seen.borrow();
        let body: serde_json::Value =
            serde_json::from_str(sent[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "period": "2026-12",
                "entries": [
                    {"account": "1111", "side": "debit", "amount": "100.00"},
                    {"account": "2222", "side": "credit", "amount": "100.00"}
                ]
            }),
            "empty memo is omitted; amounts stay strings"
        );
    }

    #[test]
    fn unbalanced_entry_is_never_sent() {
        let transport = Canned::new(201, "{}");
        let api = client(transport);
        let mut entry = balanced_entry();
        entry.entries[1].amount = "99.99".into();
        let err = block_on(post_journal(&api, "tok", &entry)).unwrap_err();
        assert!(matches!(err, ApiError::Invalid(ref m) if m.contains("0.01")));
        assert!(api.transport.seen.borrow().is_empty());
    }

    #[test]
    fn server_rejection_maps_through_the_error_model() {
        let transport = Canned::new(409, r#"{"error":"period 2026-12 is closed or locked"}"#);
        let api = client(transport);
        let err = block_on(post_journal(&api, "tok", &balanced_entry())).unwrap_err();
        assert_eq!(
            err,
            ApiError::PeriodClosed("period 2026-12 is closed or locked".into())
        );
    }

    #[test]
    fn forbidden_viewer_gets_forbidden_not_a_fake_success() {
        let transport = Canned::new(403, r#"{"error":"forbidden"}"#);
        let api = client(transport);
        assert_eq!(
            block_on(post_journal(&api, "tok", &balanced_entry())),
            Err(ApiError::Forbidden)
        );
    }

    #[test]
    fn check_draft_names_the_first_problem() {
        let mut blank = balanced_entry();
        blank.period = "  ".into();
        assert_eq!(check_draft(&blank), Err(DraftError::NoPeriod));

        let mut one_leg = balanced_entry();
        one_leg.entries.truncate(1);
        assert_eq!(check_draft(&one_leg), Err(DraftError::TooFewLegs));

        let mut no_account = balanced_entry();
        no_account.entries[0].account = String::new();
        assert_eq!(
            check_draft(&no_account),
            Err(DraftError::MissingAccount { leg: 0 })
        );

        let mut bad = balanced_entry();
        bad.entries[1].amount = "abc".into();
        assert_eq!(
            check_draft(&bad),
            Err(DraftError::BadAmount {
                leg: 1,
                reason: MoneyError::NotDecimal
            })
        );
    }

    #[test]
    fn undecodable_success_body_is_a_decode_error() {
        let transport = Canned::new(200, "<html>proxy error</html>");
        let api = client(transport);
        assert!(matches!(
            block_on(list_accounts(&api, "tok")),
            Err(ApiError::Decode(_))
        ));
    }
}

#[cfg(test)]
mod trial_balance_tests {
    use super::*;

    #[test]
    fn a_trial_balance_decodes_the_server_shape() {
        let body = r#"{"balanced":true,"total_debits":"100","total_credits":"100","rows":[
            {"id":"a1","code":"1000","name":"Cash","type":"asset","debits":"100","credits":"0","balance":"100"}]}"#;
        let tb = decode_trial_balance(body).expect("the server shape decodes");
        assert!(tb.balanced);
        assert_eq!(tb.total_debits, "100");
        assert_eq!(tb.rows[0].kind, "asset");
        assert_eq!(tb.rows[0].balance, "100");
    }

    #[test]
    fn a_malformed_trial_balance_is_an_error_not_a_panic() {
        assert!(decode_trial_balance("not json").is_err());
    }
}

#[cfg(test)]
mod report_tests {
    use super::*;

    #[test]
    fn an_income_statement_decodes_the_server_shape() {
        let body = r#"{"rows":[{"id":"r1","name":"Sales","type":"revenue","amount":"120"}],
            "total_revenue":"120","total_expense":"20","net_income":"100"}"#;
        let statement = decode_income_statement(body).expect("the server shape decodes");
        assert_eq!(statement.rows[0].kind, "revenue");
        assert_eq!(statement.net_income, "100");
    }

    #[test]
    fn a_balance_sheet_decodes_the_server_shape() {
        let body = r#"{"balanced":true,"assets":[{"code":"1000","name":"Cash","type":"asset","balance":"100"}],
            "liabilities":[],"equity":[],"total_assets":"100","total_liabilities":"0",
            "total_equity":"0","net_income":"100"}"#;
        let sheet = decode_balance_sheet(body).expect("the server shape decodes");
        assert!(sheet.balanced);
        assert_eq!(sheet.assets[0].balance, "100");
        assert!(sheet.liabilities.is_empty());
    }

    #[test]
    fn malformed_reports_are_errors_not_panics() {
        assert!(decode_income_statement("not json").is_err());
        assert!(decode_balance_sheet("not json").is_err());
    }
}

#[cfg(test)]
mod period_tests {
    use super::*;

    #[test]
    fn the_period_list_decodes_the_server_envelope() {
        let body = r#"{"periods":[{"name":"2026-12","status":"open"},{"name":"2026-11","status":"closed"}]}"#;
        let periods = decode_periods(body).expect("the server shape decodes");
        assert_eq!(periods[0].name, "2026-12");
        assert_eq!(periods[1].status, "closed");
    }

    #[test]
    fn a_move_is_sent_as_the_to_body_and_its_reply_decodes() {
        assert_eq!(period_move_body("soft_close"), r#"{"to":"soft_close"}"#);
        let period = decode_period(r#"{"name":"2026-12","status":"soft_close"}"#).expect("decodes");
        assert_eq!(period.status, "soft_close");
    }

    #[test]
    fn the_advisory_steps_match_the_server_close_graph() {
        // The eight edges of `examples/gl/src/close.rs`, by status name.
        let edges = [
            ("open", "soft_close"),
            ("soft_close", "reconciling"),
            ("reconciling", "closed"),
            ("closed", "locked"),
            ("closed", "reconciling"),
            ("reconciling", "soft_close"),
            ("soft_close", "open"),
            ("locked", "closed"),
        ];
        let offered: usize = ["open", "soft_close", "reconciling", "closed", "locked"]
            .iter()
            .map(|s| next_period_statuses(s).len())
            .sum();
        assert_eq!(offered, edges.len());
        for (from, to) in edges {
            assert!(next_period_statuses(from).contains(&to), "{from} -> {to}");
        }
        assert!(next_period_statuses("unknown").is_empty());
    }
}
