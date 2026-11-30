//! Core card and workspace state, independent of UI and storage.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDefinition {
    pub card_id: String,
    pub name: String,
    pub card_type: String,
    pub sphere: String,
    pub cost: Option<String>,
    pub traits: String,
    pub text: String,
    pub pack_name: String,
    pub pack_code: String,
    pub release_group: String,
    pub quantity: u16,
    pub has_art: bool,
}

impl CardDefinition {
    #[cfg(test)]
    pub fn matches(&self, filter: &FilterSpec) -> bool {
        let query = filter.query.trim().to_lowercase();
        self.matches_normalized_query(filter, &query)
    }

    pub(crate) fn matches_normalized_query(&self, filter: &FilterSpec, query: &str) -> bool {
        let text_matches = query.is_empty()
            || contains_case_insensitive(&self.name, query)
            || contains_case_insensitive(&self.traits, query)
            || contains_case_insensitive(&self.text, query)
            || contains_case_insensitive(&self.pack_name, query);
        let type_matches = filter.card_type == "all" || self.card_type == filter.card_type;
        let sphere_matches = filter.sphere == "all" || self.sphere == filter.sphere;
        let cost_matches = filter.costs.is_empty()
            || self
                .cost
                .as_ref()
                .is_some_and(|cost| filter.costs.contains(cost));
        let pack_matches = filter.pack_code == "all" || self.pack_code == filter.pack_code;
        let release_matches =
            filter.release_group == "all" || self.release_group == filter.release_group;
        let art_matches = !filter.art_only || self.has_art;
        text_matches
            && type_matches
            && sphere_matches
            && cost_matches
            && pack_matches
            && release_matches
            && art_matches
    }
}

fn contains_case_insensitive(haystack: &str, lowercase_needle: &str) -> bool {
    // Most card data is ASCII, so avoid allocating a lowercase copy on that path.
    if lowercase_needle.is_ascii() {
        haystack
            .as_bytes()
            .windows(lowercase_needle.len())
            .any(|window| window.eq_ignore_ascii_case(lowercase_needle.as_bytes()))
    } else {
        haystack.to_lowercase().contains(lowercase_needle)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDefinition {
    pub pack_code: String,
    pub name: String,
    pub release_group: String,
    pub release_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterSpec {
    pub query: String,
    pub card_type: String,
    pub sphere: String,
    pub costs: BTreeSet<String>,
    pub pack_code: String,
    pub release_group: String,
    pub art_only: bool,
}

impl Default for FilterSpec {
    fn default() -> Self {
        Self {
            query: String::new(),
            card_type: "all".to_string(),
            sphere: "all".to_string(),
            costs: BTreeSet::new(),
            pack_code: "all".to_string(),
            release_group: "all".to_string(),
            art_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StackRole {
    CardPool,
    Deck,
    Sideboard,
    Experiment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferMode {
    Copy,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    SameStack,
    StackNotFound,
    CannotMoveFromPool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPoolFile {
    pub format: String,
    pub version: u16,
    pub game_name: String,
    pub card_pool: CardStack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecksFile {
    pub format: String,
    pub version: u16,
    pub game_name: String,
    pub decks: Vec<CardStack>,
}

impl std::fmt::Display for TransferError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SameStack => formatter.write_str("source and destination stacks are the same"),
            Self::StackNotFound => formatter.write_str("source or destination stack was not found"),
            Self::CannotMoveFromPool => formatter.write_str(
                "cards can be copied from the card pool, but moving would change availability",
            ),
        }
    }
}

impl StackRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::CardPool => "Card pool",
            Self::Deck => "Deck",
            Self::Sideboard => "Sideboard",
            Self::Experiment => "Experiment",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            Self::CardPool => "pool",
            Self::Deck => "deck",
            Self::Sideboard => "sideboard",
            Self::Experiment => "experiment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardStack {
    pub stack_id: String,
    pub name: String,
    pub role: StackRole,
    pub entries: BTreeMap<String, u16>,
}

impl CardStack {
    pub fn total_cards(&self) -> u32 {
        self.entries
            .values()
            .map(|quantity| u32::from(*quantity))
            .sum()
    }

    pub fn unique_cards(&self) -> usize {
        self.entries.len()
    }

    pub fn add(&mut self, card_id: &str, quantity: u16) {
        let entry = self.entries.entry(card_id.to_string()).or_default();
        *entry = entry.saturating_add(quantity);
    }

    pub fn remove(&mut self, card_id: &str, quantity: u16) {
        let Some(current) = self.entries.get_mut(card_id) else {
            return;
        };
        *current = current.saturating_sub(quantity);
        if *current == 0 {
            self.entries.remove(card_id);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub game_name: String,
    pub selected_stack_id: String,
    pub stacks: Vec<CardStack>,
    pub next_stack_number: u32,
}

impl Workspace {
    #[cfg(any(feature = "server", feature = "desktop"))]
    pub fn demo(catalog: &[CardDefinition]) -> Self {
        let pool_entries = catalog
            .iter()
            .filter(|card| card.pack_name == "Core Set")
            .map(|card| (card.card_id.clone(), card.quantity.max(1)))
            .collect();
        let deck_entries = [
            ("01005".to_string(), 1),
            ("01006".to_string(), 1),
            ("01007".to_string(), 1),
            ("01028".to_string(), 2),
            ("01034".to_string(), 2),
        ]
        .into_iter()
        .collect();
        Self {
            name: "Core Set workshop".to_string(),
            game_name: "The Lord of the Rings LCG".to_string(),
            selected_stack_id: "main_deck".to_string(),
            stacks: vec![
                CardStack {
                    stack_id: "card_pool".to_string(),
                    name: "Core Set card pool".to_string(),
                    role: StackRole::CardPool,
                    entries: pool_entries,
                },
                CardStack {
                    stack_id: "main_deck".to_string(),
                    name: "Three Hunters draft".to_string(),
                    role: StackRole::Deck,
                    entries: deck_entries,
                },
                CardStack {
                    stack_id: "sideboard".to_string(),
                    name: "Possible swaps".to_string(),
                    role: StackRole::Sideboard,
                    entries: BTreeMap::new(),
                },
            ],
            next_stack_number: 1,
        }
    }

    pub fn selected_stack(&self) -> Option<&CardStack> {
        self.stacks
            .iter()
            .find(|stack| stack.stack_id == self.selected_stack_id)
    }

    pub fn selected_stack_mut(&mut self) -> Option<&mut CardStack> {
        self.stacks
            .iter_mut()
            .find(|stack| stack.stack_id == self.selected_stack_id)
    }

    pub fn pool(&self) -> Option<&CardStack> {
        self.stacks
            .iter()
            .find(|stack| stack.role == StackRole::CardPool)
    }

    pub fn card_pool_file(&self) -> Option<CardPoolFile> {
        Some(CardPoolFile {
            format: "cardfilter-card-pool".to_string(),
            version: 1,
            game_name: self.game_name.clone(),
            card_pool: self.pool()?.clone(),
        })
    }

    pub fn decks_file(&self) -> DecksFile {
        DecksFile {
            format: "cardfilter-decks".to_string(),
            version: 1,
            game_name: self.game_name.clone(),
            decks: self
                .stacks
                .iter()
                .filter(|stack| matches!(stack.role, StackRole::Deck | StackRole::Sideboard))
                .cloned()
                .collect(),
        }
    }

    pub fn load_card_pool_file(&mut self, file: CardPoolFile) -> bool {
        if file.format != "cardfilter-card-pool"
            || file.version != 1
            || file.card_pool.role != StackRole::CardPool
        {
            return false;
        }
        let Some(pool) = self
            .stacks
            .iter_mut()
            .find(|stack| stack.role == StackRole::CardPool)
        else {
            return false;
        };
        // Pool imports must not disturb decks already built in this workspace.
        pool.name = file.card_pool.name;
        pool.entries = file.card_pool.entries;
        true
    }

    pub fn load_decks_file(&mut self, file: DecksFile) -> bool {
        if file.format != "cardfilter-decks"
            || file.version != 1
            || file.decks.is_empty()
            || file
                .decks
                .iter()
                .any(|stack| !matches!(stack.role, StackRole::Deck | StackRole::Sideboard))
        {
            return false;
        }
        // Saved construction stacks replace each other; the pool and experiments stay local.
        self.stacks
            .retain(|stack| !matches!(stack.role, StackRole::Deck | StackRole::Sideboard));
        let mut first_id = None;
        for (index, mut stack) in file.decks.into_iter().enumerate() {
            stack.stack_id = format!("loaded_deck_{}", index + 1);
            first_id.get_or_insert_with(|| stack.stack_id.clone());
            self.stacks.push(stack);
        }
        if let Some(first_id) = first_id {
            self.selected_stack_id = first_id;
        }
        true
    }

    pub fn rename_selected_stack(&mut self, name: String) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let Some(stack) = self.selected_stack_mut() else {
            return false;
        };
        stack.name = name.to_string();
        true
    }

    pub fn clone_selected(&mut self) {
        let Some(mut cloned) = self.selected_stack().cloned() else {
            return;
        };
        let new_id = format!("experiment_{}", self.next_stack_number);
        self.next_stack_number += 1;
        cloned.stack_id = new_id.clone();
        cloned.name = format!("{} copy", cloned.name);
        cloned.role = StackRole::Experiment;
        self.selected_stack_id = new_id;
        self.stacks.push(cloned);
    }

    pub fn add_experiment(&mut self) {
        let new_id = format!("experiment_{}", self.next_stack_number);
        let number = self.next_stack_number;
        self.next_stack_number += 1;
        self.stacks.push(CardStack {
            stack_id: new_id.clone(),
            name: format!("Idea stack {number}"),
            role: StackRole::Experiment,
            entries: BTreeMap::new(),
        });
        self.selected_stack_id = new_id;
    }

    pub fn add_deck(&mut self) {
        let number = self.next_stack_number;
        let new_id = format!("deck_{number}");
        self.next_stack_number += 1;
        self.stacks.push(CardStack {
            stack_id: new_id.clone(),
            name: format!("Deck {number}"),
            role: StackRole::Deck,
            entries: BTreeMap::new(),
        });
        self.selected_stack_id = new_id;
    }

    pub fn remove_stack(&mut self, stack_id: &str) -> bool {
        let removable = self
            .stacks
            .iter()
            .find(|stack| stack.stack_id == stack_id)
            .is_some_and(|stack| stack.role != StackRole::CardPool);
        if !removable {
            return false;
        }
        self.stacks.retain(|stack| stack.stack_id != stack_id);
        if self.selected_stack_id == stack_id {
            self.selected_stack_id = self
                .pool()
                .or_else(|| self.stacks.first())
                .map(|stack| stack.stack_id.clone())
                .unwrap_or_default();
        }
        true
    }

    pub fn unavailable_in_selected(&self) -> BTreeSet<String> {
        let Some(pool) = self.pool() else {
            return BTreeSet::new();
        };
        let Some(selected) = self.selected_stack() else {
            return BTreeSet::new();
        };
        if selected.role == StackRole::CardPool {
            return BTreeSet::new();
        }
        selected
            .entries
            .keys()
            .filter(|card_id| !pool.entries.contains_key(*card_id))
            .cloned()
            .collect()
    }

    pub fn transfer_quantities(
        &mut self,
        source_stack_id: &str,
        destination_stack_id: &str,
        requested: &BTreeMap<String, u16>,
        mode: TransferMode,
    ) -> Result<usize, TransferError> {
        if source_stack_id == destination_stack_id {
            return Err(TransferError::SameStack);
        }

        let source = self
            .stacks
            .iter()
            .find(|stack| stack.stack_id == source_stack_id)
            .ok_or(TransferError::StackNotFound)?;
        if source.role == StackRole::CardPool && mode == TransferMode::Move {
            // The pool defines availability, so consuming it would change deck legality.
            return Err(TransferError::CannotMoveFromPool);
        }

        // Resolve the full manifest before borrowing either stack mutably.
        let transfers: Vec<(String, u16)> = source
            .entries
            .iter()
            .filter_map(|(card_id, available)| {
                let quantity = requested
                    .get(card_id)
                    .copied()
                    .unwrap_or_default()
                    .min(*available);
                (quantity > 0).then(|| (card_id.clone(), quantity))
            })
            .collect();
        let transferred_count = transfers.len();

        let destination = self
            .stacks
            .iter_mut()
            .find(|stack| stack.stack_id == destination_stack_id)
            .ok_or(TransferError::StackNotFound)?;
        for (card_id, quantity) in &transfers {
            destination.add(card_id, *quantity);
        }

        if mode == TransferMode::Move {
            let source = self
                .stacks
                .iter_mut()
                .find(|stack| stack.stack_id == source_stack_id)
                .ok_or(TransferError::StackNotFound)?;
            for (card_id, quantity) in transfers {
                source.remove(&card_id, quantity);
            }
        }

        Ok(transferred_count)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationData {
    pub catalog: Vec<CardDefinition>,
    pub packs: Vec<PackDefinition>,
    pub workspace: Workspace,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_too_many_cards_removes_the_entry() {
        let mut stack = CardStack {
            stack_id: "test".into(),
            name: "Test".into(),
            role: StackRole::Deck,
            entries: [("01001".to_string(), 2)].into_iter().collect(),
        };
        stack.remove("01001", 9);
        assert!(stack.entries.is_empty());
    }

    #[test]
    fn matching_is_case_insensitive_and_combines_facets() {
        let card = CardDefinition {
            card_id: "01007".into(),
            name: "Éowyn".into(),
            card_type: "hero".into(),
            sphere: "spirit".into(),
            cost: Some("2".into()),
            traits: "Noble. Rohan.".into(),
            text: String::new(),
            pack_name: "Core Set".into(),
            pack_code: "Core".into(),
            release_group: "Core sets".into(),
            quantity: 1,
            has_art: true,
        };
        let filter = FilterSpec {
            query: "rohan".into(),
            card_type: "hero".into(),
            sphere: "spirit".into(),
            costs: ["1".to_string(), "2".to_string()].into_iter().collect(),
            pack_code: "Core".into(),
            release_group: "Core sets".into(),
            art_only: true,
        };
        assert!(card.matches(&filter));
        let mut excluded_cost = filter;
        excluded_cost.costs = ["1".to_string(), "3".to_string()].into_iter().collect();
        assert!(!card.matches(&excluded_cost));
    }

    #[test]
    fn moving_cards_preserves_quantities_and_removes_the_source_entries() {
        let mut workspace = transfer_test_workspace(StackRole::Deck);
        let selected = [("01001".to_string(), 2)].into_iter().collect();

        let count = workspace
            .transfer_quantities("source", "destination", &selected, TransferMode::Move)
            .unwrap();

        assert_eq!(count, 1);
        assert!(!workspace.stacks[0].entries.contains_key("01001"));
        assert_eq!(workspace.stacks[1].entries.get("01001"), Some(&3));
    }

    #[test]
    fn copying_cards_keeps_the_source_entries() {
        let mut workspace = transfer_test_workspace(StackRole::Deck);
        let selected = [("01001".to_string(), 2)].into_iter().collect();

        workspace
            .transfer_quantities("source", "destination", &selected, TransferMode::Copy)
            .unwrap();

        assert_eq!(workspace.stacks[0].entries.get("01001"), Some(&2));
        assert_eq!(workspace.stacks[1].entries.get("01001"), Some(&3));
    }

    #[test]
    fn transferring_a_requested_quantity_leaves_the_remainder() {
        let mut workspace = transfer_test_workspace(StackRole::Deck);
        let requested = [("01001".to_string(), 1)].into_iter().collect();

        workspace
            .transfer_quantities("source", "destination", &requested, TransferMode::Move)
            .unwrap();

        assert_eq!(workspace.stacks[0].entries.get("01001"), Some(&1));
        assert_eq!(workspace.stacks[1].entries.get("01001"), Some(&2));
    }

    #[test]
    fn moving_from_the_card_pool_is_rejected() {
        let mut workspace = transfer_test_workspace(StackRole::CardPool);
        let selected = [("01001".to_string(), 2)].into_iter().collect();

        let result =
            workspace.transfer_quantities("source", "destination", &selected, TransferMode::Move);

        assert_eq!(result, Err(TransferError::CannotMoveFromPool));
    }

    #[test]
    fn card_pool_files_replace_only_the_card_pool() {
        let source = transfer_test_workspace(StackRole::CardPool);
        let file = source.card_pool_file().unwrap();
        let mut target = transfer_test_workspace(StackRole::CardPool);
        target.stacks[0].name = "Old pool".into();
        target.stacks[0].entries.clear();
        target.stacks[1].entries.insert("01002".into(), 3);

        assert!(target.load_card_pool_file(file));
        assert_eq!(target.stacks[0].name, "Source");
        assert_eq!(target.stacks[0].entries.get("01001"), Some(&2));
        assert_eq!(target.stacks[1].entries.get("01002"), Some(&3));
    }

    #[test]
    fn deck_files_exclude_and_preserve_non_deck_stacks() {
        let mut source = transfer_test_workspace(StackRole::CardPool);
        source.stacks.push(CardStack {
            stack_id: "deck".into(),
            name: "The deck".into(),
            role: StackRole::Deck,
            entries: [("01002".to_string(), 2)].into_iter().collect(),
        });
        source.stacks.push(CardStack {
            stack_id: "experiment".into(),
            name: "Scratch idea".into(),
            role: StackRole::Experiment,
            entries: [("01003".to_string(), 1)].into_iter().collect(),
        });
        let file = source.decks_file();

        assert_eq!(file.decks.len(), 2);
        assert!(file
            .decks
            .iter()
            .all(|stack| matches!(stack.role, StackRole::Deck | StackRole::Sideboard)));

        let mut target = transfer_test_workspace(StackRole::CardPool);
        target.stacks.push(CardStack {
            stack_id: "old_experiment".into(),
            name: "Keep this idea".into(),
            role: StackRole::Experiment,
            entries: BTreeMap::new(),
        });
        assert!(target.load_decks_file(file));
        assert!(target.stacks.iter().any(|stack| stack.name == "Source"));
        assert!(target
            .stacks
            .iter()
            .any(|stack| stack.name == "Keep this idea"));
        assert!(target.stacks.iter().any(|stack| stack.name == "The deck"));
        assert!(!target
            .stacks
            .iter()
            .any(|stack| stack.name == "Scratch idea"));
    }

    #[test]
    fn stack_names_can_be_changed_without_changing_contents() {
        let mut workspace = transfer_test_workspace(StackRole::Deck);
        assert!(workspace.rename_selected_stack("Rohan allies".into()));
        assert_eq!(workspace.stacks[0].name, "Rohan allies");
        assert_eq!(workspace.stacks[0].entries.get("01001"), Some(&2));
    }

    #[test]
    fn added_decks_are_included_in_the_decks_document() {
        let mut workspace = transfer_test_workspace(StackRole::CardPool);
        workspace.add_deck();
        let added_id = workspace.selected_stack_id.clone();
        workspace
            .selected_stack_mut()
            .expect("new deck")
            .add("01002", 3);

        let file = workspace.decks_file();

        assert!(file
            .decks
            .iter()
            .any(|stack| stack.stack_id == added_id && stack.entries.get("01002") == Some(&3)));
    }

    #[test]
    fn non_pool_stacks_can_be_removed_but_the_pool_cannot() {
        let mut workspace = transfer_test_workspace(StackRole::CardPool);
        workspace.add_deck();
        let deck_id = workspace.selected_stack_id.clone();

        assert!(workspace.remove_stack(&deck_id));
        assert_eq!(workspace.selected_stack_id, "source");
        assert!(!workspace
            .stacks
            .iter()
            .any(|stack| stack.stack_id == deck_id));
        assert!(!workspace.remove_stack("source"));
        assert!(workspace
            .stacks
            .iter()
            .any(|stack| stack.stack_id == "source"));
    }

    fn transfer_test_workspace(source_role: StackRole) -> Workspace {
        Workspace {
            name: "Test".into(),
            game_name: "Test".into(),
            selected_stack_id: "source".into(),
            stacks: vec![
                CardStack {
                    stack_id: "source".into(),
                    name: "Source".into(),
                    role: source_role,
                    entries: [("01001".to_string(), 2)].into_iter().collect(),
                },
                CardStack {
                    stack_id: "destination".into(),
                    name: "Destination".into(),
                    role: StackRole::Sideboard,
                    entries: [("01001".to_string(), 1)].into_iter().collect(),
                },
            ],
            next_stack_number: 1,
        }
    }
}
