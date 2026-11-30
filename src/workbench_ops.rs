//! State changes shared by the workbench and its transfer dialogs.

use crate::domain::{CardDefinition, CardStack, FilterSpec, StackRole, TransferMode, Workspace};
use crate::workbench::{PullRequest, TransferItem};
use dioxus::prelude::*;
use std::collections::BTreeMap;

pub(crate) fn portable_filename_component(name: &str) -> String {
    let mut component = String::new();
    let mut previous_was_separator = false;
    for character in name.trim().chars() {
        if character.is_ascii_alphanumeric() || character == '-' {
            component.push(character);
            previous_was_separator = false;
        } else if !previous_was_separator && !component.is_empty() {
            component.push('_');
            previous_was_separator = true;
        }
    }
    while component.ends_with('_') {
        component.pop();
    }
    if component.is_empty() {
        "untitled".to_string()
    } else {
        component
    }
}

pub(crate) fn cards_in_selected_stack(
    catalog: &[CardDefinition],
    workspace: &Workspace,
    filter: &FilterSpec,
) -> Vec<CardDefinition> {
    let Some(stack) = workspace.selected_stack() else {
        return Vec::new();
    };
    let query = filter.query.trim().to_lowercase();
    catalog
        .iter()
        .filter(|card| stack.entries.contains_key(&card.card_id))
        .filter(|card| card.matches_normalized_query(filter, &query))
        .cloned()
        .collect()
}

pub(crate) fn cards_in_source(
    catalog: &[CardDefinition],
    workspace: &Workspace,
    source_id: &str,
) -> Vec<CardDefinition> {
    if source_id == "catalog" {
        return catalog.to_vec();
    }
    let Some(source) = workspace
        .stacks
        .iter()
        .find(|stack| stack.stack_id == source_id)
    else {
        return Vec::new();
    };
    catalog
        .iter()
        .filter(|card| source.entries.contains_key(&card.card_id))
        .cloned()
        .collect()
}

pub(crate) fn pull_source_options(workspace: &Workspace) -> Vec<(String, String)> {
    let mut sources = Vec::new();
    // The full catalog is useful only when growing the card pool itself.
    if workspace
        .selected_stack()
        .is_some_and(|stack| stack.role == StackRole::CardPool)
    {
        sources.push(("catalog".to_string(), "Entire game catalog".to_string()));
    }
    sources.extend(
        workspace
            .stacks
            .iter()
            .filter(|stack| stack.stack_id != workspace.selected_stack_id)
            .map(|stack| {
                (
                    stack.stack_id.clone(),
                    format!("{} ({})", stack.name, stack.role.label()),
                )
            }),
    );
    sources
}

pub(crate) fn transfer_manifest(cards: &[CardDefinition], stack: &CardStack) -> Vec<TransferItem> {
    cards
        .iter()
        .filter_map(|card| {
            let quantity = stack.entries.get(&card.card_id).copied()?;
            Some(TransferItem {
                card_id: card.card_id.clone(),
                name: card.name.clone(),
                cost: card.cost.clone().unwrap_or_else(|| "—".to_string()),
                traits: card.traits.clone(),
                quantity,
                available_quantity: quantity,
            })
        })
        .collect()
}

pub(crate) fn invalid_count_for(stack: &crate::domain::CardStack, workspace: &Workspace) -> usize {
    let Some(pool) = workspace.pool() else {
        return 0;
    };
    if stack.role == StackRole::CardPool {
        return 0;
    }
    stack
        .entries
        .keys()
        .filter(|card_id| !pool.entries.contains_key(*card_id))
        .count()
}

pub(crate) fn commit(
    workspace: &mut Signal<Workspace>,
    undo_stack: &mut Signal<Vec<Workspace>>,
    redo_stack: &mut Signal<Vec<Workspace>>,
    status: &mut Signal<String>,
    message: &str,
    operation: impl FnOnce(&mut Workspace),
) {
    // One complete snapshot makes every user edit independently undoable.
    undo_stack.write().push(workspace());
    redo_stack.write().clear();
    workspace.with_mut(operation);
    status.set(format!("{message} — Undo is available"));
}

pub(crate) fn undo(
    workspace: &mut Signal<Workspace>,
    undo_stack: &mut Signal<Vec<Workspace>>,
    redo_stack: &mut Signal<Vec<Workspace>>,
    status: &mut Signal<String>,
) {
    if let Some(previous) = undo_stack.write().pop() {
        redo_stack.write().push(workspace());
        workspace.set(previous);
        status.set("Undid the last workspace change".to_string());
    }
}

pub(crate) fn redo(
    workspace: &mut Signal<Workspace>,
    undo_stack: &mut Signal<Vec<Workspace>>,
    redo_stack: &mut Signal<Vec<Workspace>>,
    status: &mut Signal<String>,
) {
    if let Some(next) = redo_stack.write().pop() {
        undo_stack.write().push(workspace());
        workspace.set(next);
        status.set("Redid the workspace change".to_string());
    }
}

pub(crate) fn change_one_card(
    workspace: &mut Signal<Workspace>,
    undo_stack: &mut Signal<Vec<Workspace>>,
    redo_stack: &mut Signal<Vec<Workspace>>,
    status: &mut Signal<String>,
    card_id: String,
    add: bool,
) {
    let action = if add {
        "Added one card"
    } else {
        "Removed one card"
    };
    commit(
        workspace,
        undo_stack,
        redo_stack,
        status,
        action,
        move |workspace| {
            if let Some(stack) = workspace.selected_stack_mut() {
                if add {
                    stack.add(&card_id, 1);
                } else {
                    stack.remove(&card_id, 1);
                }
            }
        },
    );
}

pub(crate) fn execute_push(
    workspace: &mut Signal<Workspace>,
    undo_stack: &mut Signal<Vec<Workspace>>,
    redo_stack: &mut Signal<Vec<Workspace>>,
    status: &mut Signal<String>,
    rows: &[TransferItem],
    destination_stack_id: String,
    mode: TransferMode,
) {
    let source_stack_id = workspace().selected_stack_id;
    let quantities: BTreeMap<String, u16> = rows
        .iter()
        .map(|row| (row.card_id.clone(), row.quantity))
        .collect();
    // Work on a clone so a rejected transfer cannot partially alter live state.
    let mut next_workspace = workspace();
    match next_workspace.transfer_quantities(
        &source_stack_id,
        &destination_stack_id,
        &quantities,
        mode,
    ) {
        Ok(0) => status.set("No cards were transferred".to_string()),
        Ok(count) => {
            undo_stack.write().push(workspace());
            redo_stack.write().clear();
            workspace.set(next_workspace);
            let verb = if mode == TransferMode::Copy {
                "Copied"
            } else {
                "Moved"
            };
            status.set(format!("{verb} {count} unique cards — Undo is available"));
        }
        Err(error) => status.set(format!("Transfer failed: {error}")),
    }
}

pub(crate) fn execute_pull(
    catalog: &[CardDefinition],
    workspace: &mut Signal<Workspace>,
    undo_stack: &mut Signal<Vec<Workspace>>,
    redo_stack: &mut Signal<Vec<Workspace>>,
    status: &mut Signal<String>,
    request: PullRequest,
) {
    let PullRequest {
        source_stack_id,
        selected,
        mode,
    } = request;
    let destination_stack_id = workspace().selected_stack_id;
    if source_stack_id == "catalog" {
        // The catalog is a reference list, not a stack with quantities to consume.
        if mode == TransferMode::Move {
            status.set("The catalog is a reference source and cannot be moved from".to_string());
            return;
        }
        let additions: Vec<(String, u16)> = catalog
            .iter()
            .filter(|card| selected.contains(&card.card_id))
            .map(|card| (card.card_id.clone(), card.quantity.max(1)))
            .collect();
        let count = additions.len();
        commit(
            workspace,
            undo_stack,
            redo_stack,
            status,
            &format!("Copied {count} unique cards from the catalog"),
            move |workspace| {
                if let Some(destination) = workspace
                    .stacks
                    .iter_mut()
                    .find(|stack| stack.stack_id == destination_stack_id)
                {
                    for (card_id, quantity) in additions {
                        destination.add(&card_id, quantity);
                    }
                }
            },
        );
        return;
    }

    let quantities: BTreeMap<String, u16> = workspace()
        .stacks
        .iter()
        .find(|stack| stack.stack_id == source_stack_id)
        .map(|source| {
            source
                .entries
                .iter()
                .filter(|(card_id, _)| selected.contains(*card_id))
                .map(|(card_id, quantity)| (card_id.clone(), *quantity))
                .collect()
        })
        .unwrap_or_default();
    let mut next_workspace = workspace();
    match next_workspace.transfer_quantities(
        &source_stack_id,
        &destination_stack_id,
        &quantities,
        mode,
    ) {
        Ok(0) => status.set("No cards were transferred".to_string()),
        Ok(count) => {
            undo_stack.write().push(workspace());
            redo_stack.write().clear();
            workspace.set(next_workspace);
            let verb = if mode == TransferMode::Copy {
                "Copied"
            } else {
                "Moved"
            };
            status.set(format!("{verb} {count} unique cards — Undo is available"));
        }
        Err(error) => status.set(format!("Transfer failed: {error}")),
    }
}
