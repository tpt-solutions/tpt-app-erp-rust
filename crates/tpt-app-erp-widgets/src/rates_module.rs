//! The rate card screens (K15): the card list and the draft editor, as a domain module.
//!
//! The module is shipped by a build that lists `"rates"` in `enabled_modules`. It calls the
//! server's rate-card routes (ask A34) and shows what they return. Its own checks only save the
//! user a round trip: the server repeats every one of them, and it decides who may publish.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use tpt_app_erp_core::api::diagnostics::record_failure;
use tpt_app_erp_core::api::{spawn, ApiClient, ApiError, Method};
use tpt_app_erp_core::app::{
    now_unix, Access, AppState, Module, Msg, NavLink, Params, Screen, Update,
};
use tpt_app_erp_core::config;
use tpt_app_erp_core::ui;
use tpt_appfront::prelude::{ContainerBuilder, Signal, UITree};

use crate::rate_card::{
    bands_text, breakdown_view, evaluate_body, evaluate_path, field_label, field_text, impact_path,
    publish_path, read_breakdown, rules_view, versions_path, Breakdown, Editor, Kind, RateCard,
    Rule, RuleKind, SampleFacts, Version, VersionState,
};

/// Who may open the rate card screens at all. The server decides what each role may change.
pub const VIEW_ROLES: &[&str] = &["viewer", "rate_admin", "tax_admin"];
/// Who may draft and save a version. A second rate admin publishes (rates.md 3.4).
pub const EDIT_ROLES: &[&str] = &["rate_admin"];

/// What a screen's data is.
#[derive(Clone, Debug, PartialEq)]
pub enum Loaded<T> {
    Idle,
    Loading(u64),
    Ready(T),
    Failed(ApiError),
}

/// Where the last preview stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    Idle,
    Loading,
    Ready(Breakdown),
    Failed(ApiError),
}

/// Shown when the server refuses a publish with 403. The usual cause is that the same person drafted
/// the version, and a second rate admin must publish it.
const PUBLISH_REFUSED: &str =
    "The server did not publish this version. A different rate admin must publish a version you drafted.";

/// Where the last save or publish stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Save {
    Idle,
    InFlight,
    Saved(u32),
    Published(u32),
    /// The server refused a publish with 403. Shown as the rule, not as a role error: the same
    /// author cannot publish their own version (rates.md 3.4).
    Refused(&'static str),
    Failed(ApiError),
}

/// Every change the rate card screens ask for.
#[derive(Debug, Clone)]
pub enum RatesMsg {
    AddRule(Kind),
    RemoveRule(usize),
    MoveRule(usize, bool),
    /// The kind's value as the picker offers it (see [`kind_value`]).
    SetKind(usize, String),
    SetLabel(usize, String),
    SetField(usize, String, String),
    SetDiscountPercent(usize, bool),
    SetBands(usize, String),
    SetEffectiveFrom(String),
    /// A preview fact: `date`, `qty`, `base`, or an attribute name from the card's schema.
    SetFact(String, String),
    Preview,
    Save,
    CheckImpact(u32),
    Publish(u32),
}

/// The rate card module's state. Shared through `AppState::module_state`.
pub struct RatesState {
    scope: RefCell<Option<String>>,
    generation: Cell<u64>,
    pub cards: Signal<Loaded<Vec<RateCard>>>,
    pub card: Signal<Loaded<RateCard>>,
    pub card_id: Signal<Option<String>>,
    pub editor: Signal<Option<Editor>>,
    pub facts: Signal<SampleFacts>,
    pub preview: Signal<Preview>,
    pub save: Signal<Save>,
    pub impact: Signal<Option<u64>>,
}

impl Default for RatesState {
    fn default() -> Self {
        Self {
            scope: RefCell::new(None),
            generation: Cell::new(0),
            cards: Signal::new(Loaded::Idle),
            card: Signal::new(Loaded::Idle),
            card_id: Signal::new(None),
            editor: Signal::new(None),
            facts: Signal::new(SampleFacts {
                date: String::new(),
                qty: "1".into(),
                base: "0".into(),
                attrs: BTreeMap::new(),
            }),
            preview: Signal::new(Preview::Idle),
            save: Signal::new(Save::Idle),
            impact: Signal::new(None),
        }
    }
}

impl RatesState {
    /// Drop everything loaded for another tenant, so one tenant never sees another's cards.
    pub fn scope_to(&self, tenant: &str) {
        let mut scope = self.scope.borrow_mut();
        if scope.as_deref() != Some(tenant) {
            *scope = Some(tenant.to_string());
            self.cards.set(Loaded::Idle);
            self.card.set(Loaded::Idle);
            self.card_id.set(None);
            self.editor.set(None);
            self.preview.set(Preview::Idle);
            self.save.set(Save::Idle);
            self.impact.set(None);
        }
    }

    fn next_generation(&self) -> u64 {
        let next = self.generation.get() + 1;
        self.generation.set(next);
        next
    }
}

/// The rate cards module. Its id is `rates`.
pub struct RatesModule;

impl Module for RatesModule {
    fn id(&self) -> &'static str {
        "rates"
    }

    fn nav(&self) -> Vec<NavLink> {
        vec![NavLink::new(
            "Rate cards",
            "/rates/cards",
            Access::Roles(VIEW_ROLES),
        )]
    }

    fn screens(&self, state: &AppState) -> Vec<Screen> {
        let list_state = state.clone();
        let card_state = state.clone();
        vec![
            Screen::new(
                "/rates/cards",
                Access::Roles(VIEW_ROLES),
                move |_: &Params| cards_screen(&list_state, &rates_state(&list_state)),
            ),
            Screen::new(
                "/rates/cards/:id",
                Access::Roles(VIEW_ROLES),
                move |params: &Params| {
                    let id = params.get("id").map(String::as_str).unwrap_or("");
                    card_screen(&card_state, &rates_state(&card_state), id)
                },
            ),
        ]
    }

    fn update(&self, state: &AppState, payload: &dyn Any) -> Update {
        let Some(message) = payload.downcast_ref::<RatesMsg>() else {
            return Update::Ignored;
        };
        apply_message(state, &rates_state(state), message.clone());
        Update::Stay
    }
}

/// Wrap a rate card message for the shell.
fn msg(message: RatesMsg) -> Msg {
    Msg::Module(Rc::new(message))
}

/// The module state for this session. Drops old tenant data first if the tenant changed.
fn rates_state(state: &AppState) -> Rc<RatesState> {
    let rates = state.module_state::<RatesState>();
    if let Some(session) = state.session.current() {
        rates.scope_to(session.tenant());
    }
    rates
}

/// The value the kind picker uses for a kind.
pub fn kind_value(kind: Kind) -> &'static str {
    match kind {
        Kind::Flat => "flat",
        Kind::Percent => "percent",
        Kind::PerUnit => "per_unit",
        Kind::Tiered => "tiered",
        Kind::Banded => "banded",
        Kind::Step => "step",
        Kind::Cap => "cap",
        Kind::Discount => "discount",
    }
}

/// The kind a picker value stands for, if it is one of the offered values.
pub fn kind_from_value(value: &str) -> Option<Kind> {
    Kind::ALL.into_iter().find(|k| kind_value(*k) == value)
}

// ---- requests -------------------------------------------------------------------------------

/// Send one request as the signed-in session and pass the answer's text to `done`. A failure is
/// recorded in the diagnostics. The session supplies the bearer.
fn request(
    state: &AppState,
    method: Method,
    path: String,
    body: Option<String>,
    done: impl FnOnce(Result<String, ApiError>) + 'static,
) {
    let api = ApiClient::new(config::API_BASE, state.transport.clone());
    let session = state.session.clone();
    let diagnostics = state.diagnostics.clone();
    let now = now_unix();
    spawn(async move {
        let result = api.call_session(&session, now, method, &path, body).await;
        if let Err(error) = &result {
            record_failure(&diagnostics, now, error);
        }
        done(result);
    });
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, ApiError> {
    serde_json::from_str(text).map_err(|e| ApiError::Decode(e.to_string()))
}

/// Load the card list (`GET /rates/cards`).
fn load_cards(state: &AppState, rates: &Rc<RatesState>) {
    let generation = rates.next_generation();
    rates.cards.set(Loaded::Loading(generation));
    let slot = rates.cards.clone();
    request(
        state,
        Method::Get,
        "/rates/cards".into(),
        None,
        move |result| {
            let value = result.and_then(|text| decode::<Vec<RateCard>>(&text));
            finish(&slot, generation, value);
        },
    );
}

/// Store the answer only if the screen still waits for that request.
fn finish<T: Clone + 'static>(
    slot: &Signal<Loaded<T>>,
    generation: u64,
    value: Result<T, ApiError>,
) {
    let waiting = slot.with(|s| matches!(s, Loaded::Loading(g) if *g == generation));
    if waiting {
        slot.set(match value {
            Ok(v) => Loaded::Ready(v),
            Err(e) => Loaded::Failed(e),
        });
    }
}

/// Load one card (`GET /rates/cards/{id}`). The draft starts from the newest published version.
fn load_card(state: &AppState, rates: &Rc<RatesState>, id: &str) {
    if rates.card_id.get().as_deref() != Some(id) {
        rates.card_id.set(Some(id.to_string()));
        rates.editor.set(None);
        rates.preview.set(Preview::Idle);
        rates.save.set(Save::Idle);
        rates.impact.set(None);
    }
    let generation = rates.next_generation();
    rates.card.set(Loaded::Loading(generation));
    let slot = rates.card.clone();
    let editor = rates.editor.clone();
    request(
        state,
        Method::Get,
        format!("/rates/cards/{id}"),
        None,
        move |result| {
            let value = result.and_then(|text| decode::<RateCard>(&text));
            if let Ok(card) = &value {
                if editor.get().is_none() {
                    let (date, rules) = card
                        .latest_published()
                        .map(|v| (v.effective_from.clone(), v.rules.clone()))
                        .unwrap_or_else(|| (String::new(), Vec::new()));
                    editor.set(Some(Editor::from_version(&date, &rules)));
                }
            }
            finish(&slot, generation, value);
        },
    );
}

/// The card on screen. Loads it when the screen asks for a card it does not hold yet.
fn ensure_card(state: &AppState, rates: &Rc<RatesState>, id: &str) -> Loaded<RateCard> {
    if rates.card_id.get().as_deref() != Some(id) {
        load_card(state, rates, id);
    }
    rates.card.get()
}

/// The card list, loaded the first time the screen is shown.
fn ensure_cards(state: &AppState, rates: &Rc<RatesState>) -> Loaded<Vec<RateCard>> {
    if matches!(rates.cards.get(), Loaded::Idle) {
        load_cards(state, rates);
    }
    rates.cards.get()
}

fn apply_message(state: &AppState, rates: &Rc<RatesState>, message: RatesMsg) {
    match message {
        RatesMsg::AddRule(kind) => edit(rates, |e| e.add_rule(kind)),
        RatesMsg::RemoveRule(i) => edit(rates, |e| {
            e.remove_rule(i);
        }),
        RatesMsg::MoveRule(i, up) => edit(rates, |e| {
            e.move_rule(i, up);
        }),
        RatesMsg::SetKind(i, value) => {
            if let Some(kind) = kind_from_value(&value) {
                edit(rates, |e| {
                    e.set_kind(i, kind);
                });
            }
        }
        RatesMsg::SetLabel(i, label) => edit(rates, |e| {
            e.set_label(i, &label);
        }),
        RatesMsg::SetField(i, field, value) => edit(rates, |e| {
            e.set_field(i, &field, &value);
        }),
        RatesMsg::SetDiscountPercent(i, percent) => edit(rates, |e| {
            e.set_discount_kind(i, percent);
        }),
        RatesMsg::SetBands(i, text) => {
            // A band text that does not fit is kept as typed: the view shows the error where it
            // is made, and the draft is not changed.
            if let Some(mut draft) = rates.editor.get() {
                if draft.set_bands(i, &text).is_ok() {
                    rates.editor.set(Some(draft));
                    rates.save.set(Save::Idle);
                    rates.impact.set(None);
                }
            }
        }
        RatesMsg::SetEffectiveFrom(date) => edit(rates, |e| e.effective_from = date),
        RatesMsg::SetFact(name, value) => {
            let mut facts = rates.facts.get();
            match name.as_str() {
                "date" => facts.date = value,
                "qty" => facts.qty = value,
                "base" => facts.base = value,
                _ if value.trim().is_empty() => {
                    facts.attrs.remove(&name);
                }
                _ => {
                    facts.attrs.insert(name, value);
                }
            }
            rates.facts.set(facts);
        }
        RatesMsg::Preview => preview(state, rates),
        RatesMsg::Save => save(state, rates),
        RatesMsg::CheckImpact(version) => check_impact(state, rates, version),
        RatesMsg::Publish(version) => publish(state, rates, version),
    }
}

/// Change the draft. Any change makes an earlier save or impact check out of date.
fn edit(rates: &Rc<RatesState>, change: impl FnOnce(&mut Editor)) {
    if let Some(mut draft) = rates.editor.get() {
        change(&mut draft);
        rates.editor.set(Some(draft));
        rates.save.set(Save::Idle);
        rates.impact.set(None);
    }
}

fn card_id_of(rates: &Rc<RatesState>) -> Option<String> {
    rates.card_id.get()
}

fn preview(state: &AppState, rates: &Rc<RatesState>) {
    let Some(id) = card_id_of(rates) else { return };
    rates.preview.set(Preview::Loading);
    let body = evaluate_body(&id, None, &rates.facts.get());
    let slot = rates.preview.clone();
    request(
        state,
        Method::Post,
        evaluate_path().into(),
        Some(body),
        move |result| {
            slot.set(
                match result.and_then(|text| read_breakdown(&text).map_err(ApiError::Decode)) {
                    Ok(breakdown) => Preview::Ready(breakdown),
                    Err(error) => Preview::Failed(error),
                },
            );
        },
    );
}

fn save(state: &AppState, rates: &Rc<RatesState>) {
    if matches!(rates.save.get(), Save::InFlight) {
        return;
    }
    let (Some(id), Some(draft), Loaded::Ready(card)) =
        (card_id_of(rates), rates.editor.get(), rates.card.get())
    else {
        return;
    };
    let body = match draft.draft_body(&card.facts_schema) {
        Ok(body) => body,
        Err(problems) => {
            let first = problems
                .first()
                .map(|p| p.message.clone())
                .unwrap_or_default();
            rates.save.set(Save::Failed(ApiError::Invalid(first)));
            return;
        }
    };
    rates.save.set(Save::InFlight);
    let save_slot = rates.save.clone();
    let reload = rates.clone();
    let reload_state = state.clone();
    request(
        state,
        Method::Post,
        versions_path(&id),
        Some(body),
        move |result| match result.and_then(|text| decode::<Version>(&text)) {
            Ok(version) => {
                save_slot.set(Save::Saved(version.number));
                load_card(&reload_state, &reload, &id);
            }
            Err(error) => save_slot.set(Save::Failed(error)),
        },
    );
}

fn check_impact(state: &AppState, rates: &Rc<RatesState>, version: u32) {
    let Some(id) = card_id_of(rates) else { return };
    let impact = rates.impact.clone();
    let save_slot = rates.save.clone();
    request(
        state,
        Method::Get,
        impact_path(&id, version),
        None,
        move |result| match result.and_then(|text| decode::<serde_json::Value>(&text)) {
            Ok(value) => impact.set(value["affected_documents"].as_u64()),
            Err(error) => save_slot.set(Save::Failed(error)),
        },
    );
}

fn publish(state: &AppState, rates: &Rc<RatesState>, version: u32) {
    if matches!(rates.save.get(), Save::InFlight) {
        return;
    }
    let Some(id) = card_id_of(rates) else { return };
    rates.save.set(Save::InFlight);
    let save_slot = rates.save.clone();
    let reload = rates.clone();
    let reload_state = state.clone();
    request(
        state,
        Method::Post,
        publish_path(&id, version),
        None,
        move |result| match result {
            Ok(_) => {
                save_slot.set(Save::Published(version));
                load_card(&reload_state, &reload, &id);
            }
            Err(ApiError::Forbidden) => save_slot.set(Save::Refused(PUBLISH_REFUSED)),
            Err(error) => save_slot.set(Save::Failed(error)),
        },
    );
}

// ---- screens --------------------------------------------------------------------------------

/// The rate cards this tenant can see, each with a link to its screen.
pub fn cards_screen(state: &AppState, rates: &Rc<RatesState>) -> UITree<Msg> {
    let cards = ensure_cards(state, rates);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(2, "Rate cards".to_string());
        match cards {
            Loaded::Idle | Loaded::Loading(_) => {
                c.text("Loading rate cards…".to_string());
            }
            Loaded::Failed(error) => {
                c.with(ui::alert(&error.user_message()));
            }
            Loaded::Ready(list) if list.is_empty() => {
                c.text("No rate cards for this tenant yet.".to_string());
            }
            Loaded::Ready(list) => {
                for card in list {
                    c.text(format!(
                        "{} ({}{})",
                        card.name,
                        card.currency,
                        if card.tax { ", tax" } else { "" }
                    ));
                    let path = format!("/rates/cards/{}", card.id);
                    c.button(format!("Open {}", card.name))
                        .on_click(Msg::Navigate(path));
                }
            }
        }
    })
}

/// One card: its versions, the draft editor, the preview, and the save and publish steps.
pub fn card_screen(state: &AppState, rates: &Rc<RatesState>, id: &str) -> UITree<Msg> {
    let card = ensure_card(state, rates, id);
    let can_edit = state
        .session
        .current()
        .is_some_and(|s| s.has_any_role(EDIT_ROLES));
    UITree::container(|c: &mut ContainerBuilder<Msg>| match card {
        Loaded::Idle | Loaded::Loading(_) => {
            c.text("Loading the rate card…".to_string());
        }
        Loaded::Failed(error) => {
            c.with(ui::alert(&error.user_message()));
        }
        Loaded::Ready(card) => {
            c.heading(2, card.name.clone());
            c.text(format!(
                "Currency {}. {}",
                card.currency,
                if card.tax { "A tax card." } else { "" }
            ));
            for version in &card.versions {
                c.text(format!(
                    "Version {}: {}, effective {}, drafted by {}{}",
                    version.number,
                    match version.state {
                        VersionState::Draft => "draft",
                        VersionState::Published => "published",
                    },
                    version.effective_from,
                    version.author,
                    version
                        .approver
                        .as_ref()
                        .map(|a| format!(", approved by {a}"))
                        .unwrap_or_default()
                ));
            }
            if !can_edit {
                c.text("Only a rate admin can draft or save a version of this card.".to_string());
            }
            if let Some(draft) = rates.editor.get() {
                draft_section(c, rates, &card, &draft, can_edit);
            }
            preview_section(c, rates, &card);
            save_section(c, rates);
        }
    })
}

fn draft_section(
    c: &mut ContainerBuilder<Msg>,
    rates: &Rc<RatesState>,
    card: &RateCard,
    draft: &Editor,
    can_edit: bool,
) {
    let problems = draft.problems(&card.facts_schema);
    c.with(rules_view::<Msg>(draft, &problems));
    if !can_edit {
        return;
    }

    c.text("Effective from".to_string());
    c.input(draft.effective_from.clone())
        .aria("label", "Effective from")
        .on_input(|v| msg(RatesMsg::SetEffectiveFrom(v)));

    for (index, rule) in draft.rules.iter().enumerate() {
        c.with(rule_controls(index, rule));
    }

    c.text("Add a rule".to_string());
    for kind in Kind::ALL {
        c.button(format!("Add {}", kind.label()))
            .on_click(msg(RatesMsg::AddRule(kind)));
    }

    let blocked = !problems.is_empty() || matches!(rates.save.get(), Save::InFlight);
    let save = c.button("Save draft version").on_click(msg(RatesMsg::Save));
    if blocked {
        save.attr("disabled", "disabled");
    }
}

/// The controls for one rule: its name, kind, parameters, and where it sits in the order.
fn rule_controls(index: usize, rule: &Rule) -> UITree<Msg> {
    let number = index + 1;
    let kind = Kind::of(&rule.kind);
    UITree::container(|c: &mut ContainerBuilder<Msg>| {
        c.heading(3, format!("Rule {number}"));
        c.text("Name".to_string());
        c.input(rule.label.clone())
            .aria("label", format!("Name for rule {number}"))
            .on_input(move |v| msg(RatesMsg::SetLabel(index, v)));

        let options = Kind::ALL.map(|k| (kind_value(k), k.label()));
        c.select(options, kind_value(kind))
            .aria("label", format!("Kind for rule {number}"))
            .on_input(move |v| msg(RatesMsg::SetKind(index, v)));

        for field in kind.fields() {
            if *field == "bands" {
                c.text(field_label(field).to_string());
                c.textarea(bands_text(&rule.kind))
                    .aria("label", format!("Bands for rule {number}"))
                    .on_input(move |v| msg(RatesMsg::SetBands(index, v)));
                c.text("One band per line. Use - for the open last band.".to_string());
                continue;
            }
            c.text(field_label(field).to_string());
            c.input(field_text(&rule.kind, field))
                .aria("label", format!("{} for rule {number}", field_label(field)))
                .on_input({
                    let field = field.to_string();
                    move |v| msg(RatesMsg::SetField(index, field.clone(), v))
                });
            if *field == "off" {
                let percent = matches!(
                    rule.kind,
                    RuleKind::Discount {
                        off: crate::rate_card::Off::Percent(_)
                    }
                );
                c.select(
                    [("percent", "Fraction off"), ("flat", "Flat amount off")],
                    if percent { "percent" } else { "flat" },
                )
                .aria("label", format!("Discount type for rule {number}"))
                .on_input(move |v| msg(RatesMsg::SetDiscountPercent(index, v == "percent")));
            }
        }

        c.button(format!("Move rule {number} up"))
            .on_click(msg(RatesMsg::MoveRule(index, true)));
        c.button(format!("Move rule {number} down"))
            .on_click(msg(RatesMsg::MoveRule(index, false)));
        c.button(format!("Remove rule {number}"))
            .on_click(msg(RatesMsg::RemoveRule(index)));
    })
}

fn preview_section(c: &mut ContainerBuilder<Msg>, rates: &Rc<RatesState>, card: &RateCard) {
    let facts = rates.facts.get();
    c.heading(3, "Preview".to_string());
    c.text("The preview prices the published version in force on the date.".to_string());
    c.text("Date".to_string());
    c.input(facts.date.clone())
        .aria("label", "Preview date")
        .on_input(|v| msg(RatesMsg::SetFact("date".into(), v)));
    c.text("Quantity".to_string());
    c.input(facts.qty.clone())
        .aria("label", "Preview quantity")
        .on_input(|v| msg(RatesMsg::SetFact("qty".into(), v)));
    c.text("Base amount".to_string());
    c.input(facts.base.clone())
        .aria("label", "Preview base amount")
        .on_input(|v| msg(RatesMsg::SetFact("base".into(), v)));
    for field in &card.facts_schema {
        let name = field.name.clone();
        c.text(name.clone());
        c.input(facts.attrs.get(&name).cloned().unwrap_or_default())
            .aria("label", format!("Preview {name}"))
            .on_input(move |v| msg(RatesMsg::SetFact(name.clone(), v)));
    }
    c.button("Preview the price")
        .on_click(msg(RatesMsg::Preview));

    match rates.preview.get() {
        Preview::Idle => {}
        Preview::Loading => {
            c.text("Pricing…".to_string());
        }
        Preview::Ready(breakdown) => {
            c.with(breakdown_view::<Msg>(&breakdown));
        }
        Preview::Failed(error) => {
            c.with(ui::alert(&error.user_message()));
        }
    }
}

fn save_section(c: &mut ContainerBuilder<Msg>, rates: &Rc<RatesState>) {
    match rates.save.get() {
        Save::Idle => {}
        Save::InFlight => {
            c.with(ui::live_text("Saving…"));
        }
        Save::Saved(number) => {
            c.with(ui::live_text(&format!("Saved draft version {number}.")));
            c.button(format!("Check what version {number} would change"))
                .on_click(msg(RatesMsg::CheckImpact(number)));
            if let Some(count) = rates.impact.get() {
                c.with(ui::live_text(&format!(
                    "Version {number} would change {count} document(s) already priced."
                )));
            }
            c.button(format!("Publish version {number}"))
                .on_click(msg(RatesMsg::Publish(number)));
            c.text(
                "A second rate admin publishes: the server refuses the author's own version."
                    .to_string(),
            );
        }
        Save::Published(number) => {
            c.with(ui::live_text(&format!("Published version {number}.")));
        }
        Save::Refused(text) => {
            c.with(ui::alert(text));
        }
        Save::Failed(error) => {
            c.with(ui::alert(&error.user_message()));
        }
    }
}
