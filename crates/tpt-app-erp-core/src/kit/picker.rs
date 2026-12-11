//! K5: an entity picker. A search box over a list route, a manual search (no polling in v1),
//! results that show `code` and `name`, and a selection that stores only the id.

use serde_json::Value;

use super::links::join_query;

/// One result the picker can offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerItem {
    pub id: String,
    pub code: String,
    pub name: String,
}

impl PickerItem {
    /// The item a list record stands for: its `id`, and its `code` and `name` as text. A record
    /// with no name shows its id. `None` when the record has no id.
    pub fn from_record(record: &Value) -> Option<Self> {
        let id = match record.get("id")? {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => return None,
        };
        let text = |key: &str| {
            record
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let name = match text("name") {
            name if name.is_empty() => id.clone(),
            name => name,
        };
        Some(Self {
            id,
            code: text("code"),
            name,
        })
    }

    /// The text shown for the item: `code name`, or only the name when there is no code.
    pub fn label(&self) -> String {
        if self.code.is_empty() {
            self.name.clone()
        } else {
            format!("{} {}", self.code, self.name)
        }
    }
}

/// The state of one picker on one screen. Only the selected id leaves the picker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picker {
    query: String,
    results: Vec<PickerItem>,
    selected: Option<PickerItem>,
}

impl Picker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_query(&mut self, text: &str) {
        self.query = text.to_string();
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// The list request for the current query, or `None` when the query is blank: an empty
    /// search lists nothing, so the picker does not send one. The search is a substring match on
    /// the name, the `name_contains` filter every entity's list declares for a text field.
    pub fn search_path(&self, route: &str) -> Option<String> {
        let query = self.query.trim();
        if query.is_empty() {
            return None;
        }
        Some(format!(
            "{route}?{}",
            join_query(&[("name_contains", query)])
        ))
    }

    /// Show the results of a search. Replaces the previous results.
    pub fn set_results(&mut self, results: Vec<PickerItem>) {
        self.results = results;
    }

    pub fn results(&self) -> &[PickerItem] {
        &self.results
    }

    /// Select the result at `index`. Returns the item, or `None` for a bad index.
    pub fn select(&mut self, index: usize) -> Option<&PickerItem> {
        let item = self.results.get(index)?.clone();
        self.selected = Some(item);
        self.selected.as_ref()
    }

    /// The id to save, if one is selected.
    pub fn selected_id(&self) -> Option<&str> {
        self.selected.as_ref().map(|item| item.id.as_str())
    }

    pub fn clear(&mut self) {
        self.selected = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, code: &str, name: &str) -> PickerItem {
        PickerItem {
            id: id.into(),
            code: code.into(),
            name: name.into(),
        }
    }

    #[test]
    fn a_blank_query_sends_no_search() {
        let mut picker = Picker::new();
        picker.set_query("   ");
        assert_eq!(picker.search_path("/gl/accounts"), None);
    }

    #[test]
    fn the_search_path_names_the_query_and_encodes_it() {
        let mut picker = Picker::new();
        picker.set_query(" cash & bank ");
        assert_eq!(
            picker.search_path("/crm/accounts").as_deref(),
            Some("/crm/accounts?name_contains=cash%20%26%20bank")
        );
    }

    #[test]
    fn a_record_becomes_an_item_and_a_nameless_one_shows_its_id() {
        let named = PickerItem::from_record(&serde_json::json!({
            "id": "u-1", "code": "1000", "name": "Cash"
        }))
        .unwrap();
        assert_eq!(named.label(), "1000 Cash");
        let nameless = PickerItem::from_record(&serde_json::json!({ "id": 7 })).unwrap();
        assert_eq!(nameless.id, "7");
        assert_eq!(nameless.label(), "7");
        assert!(PickerItem::from_record(&serde_json::json!({ "name": "x" })).is_none());
    }

    #[test]
    fn selecting_keeps_only_the_id_for_saving() {
        let mut picker = Picker::new();
        picker.set_results(vec![item("u-1", "1000", "Cash"), item("u-2", "", "Acme")]);
        assert_eq!(picker.select(0).unwrap().label(), "1000 Cash");
        assert_eq!(picker.selected_id(), Some("u-1"));
        assert_eq!(picker.select(1).unwrap().label(), "Acme");
        assert_eq!(picker.selected_id(), Some("u-2"));
        assert!(picker.select(9).is_none());
        picker.clear();
        assert_eq!(picker.selected_id(), None);
    }
}
