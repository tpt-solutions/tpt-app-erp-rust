//! The account detail (`/crm/accounts/:id`): the account, its contacts, and links to its customer record and its orders.
//! The server reads `GET /crm/accounts/{id}` and `GET /crm/contacts`; the contacts are kept only where they name this
//! account. The links are offered only when the module that serves the target is mounted (K10), so a link never leads
//! to "Page not found". The account's own edit form is at `/crm/accounts/:id/edit`.

use std::any::Any;
use std::rc::Rc;

use serde::Deserialize;
use serde_json::Value;
use tpt_app_erp_core::api::ApiError;
use tpt_app_erp_core::app::{Access, AppState, Module, Msg, Params, Screen, Update};
use tpt_app_erp_core::auth::pkce::percent_encode;
use tpt_app_erp_core::kit::links::{link_to, mounted_routes};
use tpt_app_erp_core::kit::report::{Report, Slot};
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

/// One account, as the server returns it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Account {
    pub id: Value,
    pub name: String,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default)]
    pub owner: String,
}

/// One contact. Only the fields the account page shows.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Contact {
    pub id: Value,
    pub account: Value,
    pub name: String,
    #[serde(default)]
    pub email: Option<String>,
}

/// The contact list answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Contacts {
    pub contacts: Vec<Contact>,
}

/// Messages this module handles.
#[derive(Clone, Debug, PartialEq)]
pub enum AccountMsg {
    /// Load the account and its contacts.
    Load(String),
}

/// The per-app state: the account last asked for, its record, and the contacts.
pub struct AccountState {
    pub asked: Signal<String>,
    pub account: Rc<Report<Account>>,
    pub contacts: Rc<Report<Contacts>>,
}

impl Default for AccountState {
    fn default() -> Self {
        Self {
            asked: Signal::new(String::new()),
            account: Rc::new(Report::default()),
            contacts: Rc::new(Report::default()),
        }
    }
}

/// The account detail module at `/crm/accounts/:id`. Reached from the account list, so it has no nav link of its own.
pub struct AccountModule;

impl Module for AccountModule {
    fn id(&self) -> &'static str {
        "crm-account"
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let screen_state = state.clone();
        vec![Screen::new(
            "/crm/accounts/:id",
            Access::SignedIn,
            move |params: &Params| {
                let id = params.get("id").cloned().unwrap_or_default();
                let mounted = mounted_routes(&screen_state);
                screen(&account_of(&screen_state), &id, &mounted)
            },
        )]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<AccountMsg>() else {
            return Update::Ignored;
        };
        match message {
            AccountMsg::Load(id) => {
                let st = account_of(state);
                st.asked.set(id.clone());
                let path = format!("/crm/accounts/{}", percent_encode(id));
                Report::load(&st.account, state, &path, decode_account);
                Report::load(&st.contacts, state, "/crm/contacts", decode_contacts);
            }
        }
        Update::Stay
    }
}

/// The account detail state of this app.
pub fn account_of(state: &AppState) -> Rc<AccountState> {
    state.module_state::<AccountState>()
}

/// The contacts that belong to one account, in the order the server sent them.
pub fn contacts_of<'a>(contacts: &'a Contacts, account: &str) -> Vec<&'a Contact> {
    contacts
        .contacts
        .iter()
        .filter(|contact| plain(&contact.account) == account)
        .collect()
}

/// The account detail screen for the account in the route. Nothing is shown under a route for a different account.
pub fn screen(st: &AccountState, id: &str, mounted: &[&str]) -> UITree<Msg> {
    let account = st.account.slot.get();
    let contacts = st.contacts.slot.get();
    let asked = st.asked.get();
    let id = id.to_string();
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Account".to_string());
        c.button("Load account")
            .on_click(msg(AccountMsg::Load(id.clone())));
        match &account {
            Slot::Ready(record) if asked == id && plain(&record.id) == id => {
                c.heading(3, record.name.clone());
                if !record.owner.is_empty() {
                    c.text(format!("Owner {}.", record.owner));
                }
                if let Some(site) = record.website.as_deref().filter(|s| !s.is_empty()) {
                    c.text(format!("Website {site}."));
                }
                c.heading(3, "Contacts".to_string());
                match &contacts {
                    Slot::Ready(list) => {
                        let mine = contacts_of(list, &id);
                        if mine.is_empty() {
                            c.text("No contacts at this account.".to_string());
                        }
                        for contact in mine {
                            c.text(match &contact.email {
                                Some(email) if !email.is_empty() => {
                                    format!("{}, {email}.", contact.name)
                                }
                                _ => format!("{}.", contact.name),
                            });
                        }
                    }
                    Slot::Loading(_) => {
                        c.text("Loading contacts…".to_string());
                    }
                    Slot::Failed(error) => {
                        c.with(ui::alert(&error.user_message()));
                    }
                    Slot::Idle => {}
                }
                c.heading(3, "Related records".to_string());
                let mut any = false;
                for (route, label) in [
                    ("/ar/customers/:id", "Customer record"),
                    ("/oms/orders", "Orders"),
                ] {
                    let target = if route.contains(":id") {
                        link_to(mounted, route, &[("id", id.as_str())])
                    } else {
                        mounted.contains(&route).then(|| route.to_string())
                    };
                    if let Some(href) = target {
                        any = true;
                        c.button(label.to_string()).on_click(Msg::Navigate(href));
                    }
                }
                if !any {
                    c.text("No linked records are mounted in this build.".to_string());
                }
            }
            Slot::Ready(_) => {}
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

/// A server value as display text: a string as it is, anything else as its JSON text.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn msg(message: AccountMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

fn decode_account(text: &str) -> Result<Account, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

fn decode_contacts(text: &str) -> Result<Contacts, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_decodes_its_name_owner_and_website() {
        let text =
            r#"{"id":"a1","name":"Acme Pumps","website":"https://acme.example","owner":"ana"}"#;
        let account = decode_account(text).expect("the server shape decodes");
        assert_eq!(account.name, "Acme Pumps");
        assert_eq!(account.owner, "ana");
        assert_eq!(account.website.as_deref(), Some("https://acme.example"));
    }

    #[test]
    fn only_the_contacts_of_this_account_are_kept() {
        let text = r#"{"contacts":[
            {"id":"c1","account":"a1","name":"Ben","email":"ben@example.test"},
            {"id":"c2","account":"a2","name":"Cy"},
            {"id":"c3","account":"a1","name":"Dee","email":null}
        ]}"#;
        let list: Contacts = decode_contacts(text).expect("the server shape decodes");
        let mine: Vec<&str> = contacts_of(&list, "a1")
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(mine, vec!["Ben", "Dee"]);
        assert!(contacts_of(&list, "a9").is_empty());
    }

    #[test]
    fn a_malformed_account_is_a_decode_error_not_a_panic() {
        assert!(matches!(
            decode_account("not json"),
            Err(ApiError::Decode(_))
        ));
    }
}
