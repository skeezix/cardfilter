//! Main feature screen and its UI state orchestration.

use crate::domain::{
    ApplicationData, CardDefinition, CardStack, FilterSpec, StackRole, TransferMode, Workspace,
};
use crate::persistence_ui::{SaveCompletion, SaveFileModal, SaveKind};
use crate::services::{
    pick_and_load_card_pool, pick_and_load_decks, save_decks_file, save_ui_preferences,
    ExportFormat, FileTarget, SaveFileOutcome, UiPreferences,
};
use crate::transfer_ui::*;
use crate::ui::*;
use crate::workbench_ops::*;
use dioxus::prelude::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Gallery,
    List,
    Focus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransferItem {
    pub card_id: String,
    pub name: String,
    pub cost: String,
    pub traits: String,
    pub quantity: u16,
    pub available_quantity: u16,
}

pub(crate) struct PullRequest {
    pub(crate) source_stack_id: String,
    pub(crate) selected: BTreeSet<String>,
    pub(crate) mode: TransferMode,
}

impl ViewMode {
    fn label(self) -> &'static str {
        match self {
            Self::Gallery => "Gallery",
            Self::List => "List",
            Self::Focus => "Focus",
        }
    }
}

#[component]
pub(crate) fn Workbench(
    initial_data: ApplicationData,
    initial_preferences: UiPreferences,
) -> Element {
    let catalog = std::rc::Rc::new(initial_data.catalog);
    let packs = initial_data.packs;
    let initial_workspace = initial_data.workspace;
    let mut workspace = use_signal(|| initial_workspace);
    let mut filter = use_signal(FilterSpec::default);
    let mut view_mode = use_signal(|| ViewMode::Gallery);
    let mut preferences = use_signal(|| initial_preferences);
    let mut undo_stack = use_signal(Vec::<Workspace>::new);
    let mut redo_stack = use_signal(Vec::<Workspace>::new);
    let mut status = use_signal(|| "Ready".to_string());
    let mut show_filter = use_signal(|| true);
    let mut selected_card_id = use_signal(String::new);
    let mut save_kind = use_signal(|| None::<SaveKind>);
    let mut show_push = use_signal(|| false);
    let mut push_rows = use_signal(Vec::<TransferItem>::new);
    let mut push_destination = use_signal(String::new);
    let mut show_pull = use_signal(|| false);
    let mut pull_source = use_signal(String::new);
    let mut pull_filter = use_signal(FilterSpec::default);
    let mut pull_selection = use_signal(BTreeSet::<String>::new);
    let mut editing_stack_name = use_signal(|| false);
    let mut stack_name_draft = use_signal(String::new);
    let mut pending_stack_delete = use_signal(|| None::<(String, String)>);
    let mut quick_save_running = use_signal(|| false);

    // Derived card lists are memoized because gallery rendering is the hottest UI path.
    let catalog_for_stack_cards = catalog.clone();
    let stack_cards_cache = use_memo(move || {
        cards_in_selected_stack(
            &catalog_for_stack_cards,
            &workspace(),
            &FilterSpec::default(),
        )
    });
    let catalog_for_visible_cards = catalog.clone();
    let visible_cards_cache = use_memo(move || {
        cards_in_selected_stack(&catalog_for_visible_cards, &workspace(), &filter())
    });

    // A signal read clones its value. Keep one render snapshot instead of repeatedly
    // cloning the complete workspace and every stack entry map.
    let workspace_snapshot = workspace();
    let stack = workspace_snapshot.selected_stack().cloned();
    let unavailable = workspace_snapshot.unavailable_in_selected();
    let stack_cards = stack_cards_cache();
    let visible_cards = visible_cards_cache();
    let transfer_targets: Vec<CardStack> = workspace_snapshot
        .stacks
        .iter()
        .filter(|candidate| candidate.stack_id != workspace_snapshot.selected_stack_id)
        .cloned()
        .collect();
    if !transfer_targets
        .iter()
        .any(|candidate| candidate.stack_id == push_destination())
    {
        push_destination.set(
            transfer_targets
                .first()
                .map(|candidate| candidate.stack_id.clone())
                .unwrap_or_default(),
        );
    }

    // The catalog can contain thousands of records. Do not clone and filter it
    // for the pull picker while that modal is closed.
    let pull_sources = if show_pull() {
        pull_source_options(&workspace_snapshot)
    } else {
        Vec::new()
    };
    let pull_source_cards = if show_pull() {
        cards_in_source(&catalog, &workspace_snapshot, &pull_source())
    } else {
        Vec::new()
    };
    let pull_source_total = pull_source_cards.len();
    let pull_filter_snapshot = pull_filter();
    let pull_query = pull_filter_snapshot.query.trim().to_lowercase();
    let pull_visible_cards: Vec<CardDefinition> = pull_source_cards
        .iter()
        .filter(|card| card.matches_normalized_query(&pull_filter_snapshot, &pull_query))
        .cloned()
        .collect();
    let pull_can_move = show_pull()
        && pull_source() != "catalog"
        && workspace_snapshot
            .stacks
            .iter()
            .find(|candidate| candidate.stack_id == pull_source())
            .is_some_and(|source| source.role != StackRole::CardPool);
    let catalog_for_pull_copy = catalog.clone();
    let catalog_for_pull_move = catalog.clone();
    let browser_stack = stack.clone();
    let pool_filename = workspace_snapshot
        .pool()
        .map(|pool| format!("card_pool_{}.json", portable_filename_component(&pool.name)))
        .unwrap_or_else(|| "card_pool_untitled.json".to_string());
    let decks_filename = workspace_snapshot
        .stacks
        .iter()
        .find(|stack| stack.role == StackRole::Deck)
        .map(|deck| format!("decks_{}.json", portable_filename_component(&deck.name)))
        .unwrap_or_else(|| "decks_untitled.json".to_string());
    let workshop_name = workspace_snapshot
        .pool()
        .map(|pool| format!("{} workshop", pool.name))
        .unwrap_or_else(|| "Card pool workshop".to_string());

    if selected_card_id().is_empty() {
        if let Some(card) = visible_cards.first() {
            selected_card_id.set(card.card_id.clone());
        }
    }

    rsx! {
        main { class: "workbench", id: "workspace",
            button {
                class: "shortcut_target",
                id: "deck_quick_save",
                tabindex: "-1",
                aria_hidden: "true",
                disabled: quick_save_running(),
                onclick: move |_| {
                    if workspace().stacks.iter().all(|stack| !matches!(stack.role, StackRole::Deck | StackRole::Sideboard)) {
                        status.set("There are no decks or sideboards to save".to_string());
                        return;
                    }
                    let current_preferences = preferences();
                    if current_preferences.deck_quick_save_filename.is_empty()
                        || current_preferences.decks_export_directory.is_empty()
                    {
                        save_kind.set(Some(SaveKind::Decks));
                        return;
                    }

                    quick_save_running.set(true);
                    status.set("Saving decks…".to_string());
                    let target = FileTarget {
                        directory: current_preferences.decks_export_directory,
                        filename: current_preferences.deck_quick_save_filename,
                    };
                    let document = workspace().decks_file();
                    spawn(async move {
                        match save_decks_file(target, document, true).await {
                            Ok(SaveFileOutcome::Saved { path }) => status.set(format!("Saved to {path}")),
                            Ok(SaveFileOutcome::AlreadyExists { .. }) => {
                                status.set("Could not overwrite the quick-save target; review the destination".to_string());
                                save_kind.set(Some(SaveKind::Decks));
                            }
                            Err(error) => {
                                preferences.write().deck_quick_save_filename.clear();
                                let snapshot = preferences();
                                let message = format!("Quick save failed: {error}");
                                spawn(async move {
                                    let _ = save_ui_preferences(snapshot).await;
                                });
                                status.set(message);
                                save_kind.set(Some(SaveKind::Decks));
                            }
                        }
                        quick_save_running.set(false);
                    });
                },
                "Save decks"
            }
            section { class: "workspace_header",
                div {
                    p { class: "eyebrow", "{workspace_snapshot.game_name}" }
                    h1 { "{workshop_name}" }
                    p { class: "workspace_summary",
                        "Build from a pool, test ideas in disposable stacks, and keep unavailable cards visible instead of losing work."
                    }
                }
                div { class: "workspace_actions",
                    button {
                        class: "button ghost",
                        disabled: undo_stack.read().is_empty(),
                        onclick: move |_| undo(&mut workspace, &mut undo_stack, &mut redo_stack, &mut status),
                        "↶ Undo"
                    }
                    button {
                        class: "button ghost",
                        disabled: redo_stack.read().is_empty(),
                        onclick: move |_| redo(&mut workspace, &mut undo_stack, &mut redo_stack, &mut status),
                        "↷ Redo"
                    }
                    button {
                        class: "button ghost",
                        onclick: move |_| save_kind.set(Some(SaveKind::CardPool)),
                        "Save card pool"
                    }
                    button {
                        class: "button ghost",
                        onclick: move |_| {
                            spawn(async move {
                                match pick_and_load_card_pool().await {
                                    Ok(Some(file)) => {
                                        let mut next = workspace();
                                        if next.load_card_pool_file(file) {
                                            undo_stack.write().push(workspace());
                                            redo_stack.write().clear();
                                            workspace.set(next);
                                            filter.set(FilterSpec::default());
                                            status.set("Loaded card pool — Undo is available".to_string());
                                        } else {
                                            status.set("The selected card-pool file is invalid".to_string());
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => status.set(format!("Load card pool failed: {error}")),
                                }
                            });
                        },
                        "Load card pool"
                    }
                    button {
                        class: "button ghost",
                        disabled: workspace_snapshot.stacks.iter().all(|stack| !matches!(stack.role, StackRole::Deck | StackRole::Sideboard)),
                        onclick: move |_| save_kind.set(Some(SaveKind::Decks)),
                        "Save decks"
                    }
                    button {
                        class: "button ghost",
                        onclick: move |_| {
                            spawn(async move {
                                match pick_and_load_decks().await {
                                    Ok(Some(file)) => {
                                        let mut next = workspace();
                                        if next.load_decks_file(file) {
                                            undo_stack.write().push(workspace());
                                            redo_stack.write().clear();
                                            workspace.set(next);
                                            selected_card_id.set(String::new());
                                            filter.set(FilterSpec::default());
                                            status.set("Loaded decks and sideboards — Undo is available".to_string());
                                        } else {
                                            status.set("The selected decks file is invalid".to_string());
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(error) => status.set(format!("Load decks failed: {error}")),
                                }
                            });
                        },
                        "Load decks"
                    }
                }
            }

            section { class: "tabletop", aria_label: "Card stacks",
                div { class: "stack_lane primary_lane",
                    p { class: "lane_label", "Foundation" }
                    for current_stack in workspace_snapshot.stacks.iter().filter(|stack| stack.role == StackRole::CardPool) {
                        StackTile {
                            key: "{current_stack.stack_id}",
                            stack: current_stack.clone(),
                            selected: current_stack.stack_id == workspace_snapshot.selected_stack_id,
                            invalid_count: 0,
                            on_select: move |stack_id: String| {
                                workspace.write().selected_stack_id = stack_id;
                                selected_card_id.set(String::new());
                                filter.set(FilterSpec::default());
                            },
                        }
                    }
                }
                div { class: "stack_lane",
                    p { class: "lane_label", "Deck construction" }
                    for current_stack in workspace_snapshot.stacks.iter().filter(|stack| matches!(stack.role, StackRole::Deck | StackRole::Sideboard)) {
                        StackTile {
                            key: "{current_stack.stack_id}",
                            stack: current_stack.clone(),
                            selected: current_stack.stack_id == workspace_snapshot.selected_stack_id,
                            invalid_count: invalid_count_for(current_stack, &workspace_snapshot),
                            on_select: move |stack_id: String| {
                                workspace.write().selected_stack_id = stack_id;
                                selected_card_id.set(String::new());
                                filter.set(FilterSpec::default());
                            },
                        }
                    }
                    button {
                        class: "new_stack",
                        onclick: move |_| commit(
                            &mut workspace,
                            &mut undo_stack,
                            &mut redo_stack,
                            &mut status,
                            "Created a new deck",
                            |workspace| workspace.add_deck(),
                        ),
                        span { "+" }
                        "New deck"
                    }
                }
                div { class: "stack_lane idea_lane",
                    p { class: "lane_label", "Ideas and experiments" }
                    for current_stack in workspace_snapshot.stacks.iter().filter(|stack| stack.role == StackRole::Experiment) {
                        StackTile {
                            key: "{current_stack.stack_id}",
                            stack: current_stack.clone(),
                            selected: current_stack.stack_id == workspace_snapshot.selected_stack_id,
                            invalid_count: invalid_count_for(current_stack, &workspace_snapshot),
                            on_select: move |stack_id: String| {
                                workspace.write().selected_stack_id = stack_id;
                                selected_card_id.set(String::new());
                                filter.set(FilterSpec::default());
                            },
                        }
                    }
                    button {
                        class: "new_stack",
                        onclick: move |_| commit(
                            &mut workspace,
                            &mut undo_stack,
                            &mut redo_stack,
                            &mut status,
                            "Created a new idea stack",
                            |workspace| workspace.add_experiment(),
                        ),
                        span { "+" }
                        "New idea stack"
                    }
                }
            }

            if let Some(stack) = browser_stack {
                section { class: "browser_shell", id: "browser",
                    header { class: "browser_header",
                        div {
                            p { class: "eyebrow", "{stack.role.label()}" }
                            if editing_stack_name() {
                                div { class: "stack_name_editor",
                                    input {
                                        value: stack_name_draft,
                                        aria_label: "Stack name",
                                        oninput: move |event| stack_name_draft.set(event.value()),
                                        onkeydown: move |event| {
                                            if event.key() == Key::Enter {
                                                let name = stack_name_draft();
                                                commit(
                                                    &mut workspace,
                                                    &mut undo_stack,
                                                    &mut redo_stack,
                                                    &mut status,
                                                    "Renamed the stack",
                                                    move |workspace| { workspace.rename_selected_stack(name); },
                                                );
                                                editing_stack_name.set(false);
                                            }
                                        },
                                    }
                                    button {
                                        class: "icon_button compact",
                                        aria_label: "Save stack name",
                                        onclick: move |_| {
                                            let name = stack_name_draft();
                                            commit(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                "Renamed the stack",
                                                move |workspace| { workspace.rename_selected_stack(name); },
                                            );
                                            editing_stack_name.set(false);
                                        },
                                        "✓"
                                    }
                                    button { class: "icon_button compact", aria_label: "Cancel rename", onclick: move |_| editing_stack_name.set(false), "×" }
                                }
                            } else {
                                div { class: "stack_title_row",
                                    h2 { "{stack.name}" }
                                    button {
                                        class: "edit_name_button",
                                        aria_label: "Rename {stack.name}",
                                        title: "Rename stack",
                                        onclick: {
                                            let current_name = stack.name.clone();
                                            move |_| {
                                                stack_name_draft.set(current_name.clone());
                                                editing_stack_name.set(true);
                                            }
                                        },
                                        "✎"
                                    }
                                }
                            }
                            div { class: "stack_metrics",
                                span { strong { "{stack.total_cards()}" } " cards" }
                                span { strong { "{stack.unique_cards()}" } " unique" }
                                if !unavailable.is_empty() {
                                    span { class: "warning_metric", strong { "{unavailable.len()}" } " unavailable" }
                                }
                            }
                        }
                        div { class: "browser_actions",
                            button {
                                class: "button ghost filter_toggle",
                                onclick: move |_| show_filter.toggle(),
                                if show_filter() { "Hide filter" } else { "Show filter" }
                            }
                            button {
                                class: "button ghost",
                                onclick: move |_| commit(
                                    &mut workspace,
                                    &mut undo_stack,
                                    &mut redo_stack,
                                    &mut status,
                                    "Cloned the selected stack",
                                    |workspace| workspace.clone_selected(),
                                ),
                                "Clone as idea"
                            }
                            if stack.role != StackRole::CardPool {
                                button {
                                    class: "icon_button delete_stack_button",
                                    aria_label: "Delete {stack.name}",
                                    title: "Delete stack",
                                    onclick: {
                                        let stack_id = stack.stack_id.clone();
                                        let stack_name = stack.name.clone();
                                        move |_| pending_stack_delete.set(Some((stack_id.clone(), stack_name.clone())))
                                    },
                                    "🗑"
                                }
                            }
                        }
                    }

                    div { class: if show_filter() { "browser_body filter_open" } else { "browser_body" },
                        if show_filter() {
                            FilterPanel {
                                filter,
                                packs: packs.clone(),
                                available_cards: stack_cards.clone(),
                                match_count: visible_cards.len(),
                                total_count: stack.unique_cards(),
                            }
                        }

                        section { class: "card_browser", aria_label: "Cards in selected stack",
                            div { class: "view_toolbar",
                                div { class: "view_mode_and_scale",
                                    div { class: "segmented", aria_label: "Card view mode",
                                        for mode in [ViewMode::Gallery, ViewMode::List, ViewMode::Focus] {
                                            button {
                                                class: if view_mode() == mode { "active" } else { "" },
                                                onclick: move |_| view_mode.set(mode),
                                                "{mode.label()}"
                                            }
                                        }
                                    }
                                    if view_mode() == ViewMode::Gallery {
                                        GalleryScaleControl { preferences }
                                    }
                                }
                                div { class: "view_toolbar_actions",
                                    span { class: "result_count", "Showing {visible_cards.len()} of {stack.unique_cards()} unique cards" }
                                    button {
                                        class: "button ghost",
                                        disabled: visible_cards.is_empty() || transfer_targets.is_empty(),
                                        onclick: {
                                            let manifest = transfer_manifest(&visible_cards, &stack);
                                            move |_| {
                                                push_rows.set(manifest.clone());
                                                show_push.set(true);
                                            }
                                        },
                                        "Push to…"
                                    }
                                    button {
                                        class: "button ghost",
                                        onclick: move |_| {
                                            let default_source = if stack.role == StackRole::CardPool {
                                                "catalog".to_string()
                                            } else {
                                                workspace().pool().map(|pool| pool.stack_id.clone()).unwrap_or_else(|| "catalog".to_string())
                                            };
                                            pull_source.set(default_source);
                                            pull_filter.set(FilterSpec::default());
                                            pull_selection.write().clear();
                                            show_pull.set(true);
                                        },
                                        "Pull from…"
                                    }
                                }
                            }

                            if visible_cards.is_empty() {
                                EmptyStack { has_filter: !filter().query.is_empty() || filter().card_type != "all" || filter().sphere != "all" || !filter().costs.is_empty() || filter().pack_code != "all" || filter().release_group != "all" }
                            } else {
                                match view_mode() {
                                    ViewMode::Gallery => rsx! {
                                        CardGallery {
                                            cards: visible_cards.clone(),
                                            stack: stack.clone(),
                                            unavailable: unavailable.clone(),
                                            gallery_card_width: preferences().gallery_card_width,
                                            on_focus: move |card_id| {
                                                selected_card_id.set(card_id);
                                                view_mode.set(ViewMode::Focus);
                                            },
                                            on_add: move |card_id| change_one_card(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                card_id,
                                                true,
                                            ),
                                            on_remove: move |card_id| change_one_card(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                card_id,
                                                false,
                                            ),
                                        }
                                    },
                                    ViewMode::List => rsx! {
                                        CardList {
                                            cards: visible_cards.clone(),
                                            stack: stack.clone(),
                                            unavailable: unavailable.clone(),
                                            on_focus: move |card_id| {
                                                selected_card_id.set(card_id);
                                                view_mode.set(ViewMode::Focus);
                                            },
                                            on_add: move |card_id| change_one_card(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                card_id,
                                                true,
                                            ),
                                            on_remove: move |card_id| change_one_card(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                card_id,
                                                false,
                                            ),
                                        }
                                    },
                                    ViewMode::Focus => rsx! {
                                        FocusView {
                                            cards: visible_cards.clone(),
                                            stack: stack.clone(),
                                            selected_card_id,
                                            unavailable: unavailable.clone(),
                                            on_add: move |card_id| change_one_card(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                card_id,
                                                true,
                                            ),
                                            on_remove: move |card_id| change_one_card(
                                                &mut workspace,
                                                &mut undo_stack,
                                                &mut redo_stack,
                                                &mut status,
                                                card_id,
                                                false,
                                            ),
                                        }
                                    },
                                }
                            }
                        }
                    }
                }
            }

            footer { class: "status_bar",
                span { class: "status_dot" }
                span { "{status}" }
                span { class: "status_hint", "Changes stay local until you save." }
            }

            StackNavigator {
                stacks: workspace_snapshot.stacks.clone(),
                selected_stack_id: workspace_snapshot.selected_stack_id.clone(),
                collapsed: preferences().stack_navigator_collapsed,
                on_select: move |stack_id: String| {
                    workspace.write().selected_stack_id = stack_id;
                    selected_card_id.set(String::new());
                    filter.set(FilterSpec::default());
                },
                on_toggle: move |_| {
                    let collapsed = !preferences().stack_navigator_collapsed;
                    preferences.write().stack_navigator_collapsed = collapsed;
                    let snapshot = preferences();
                    spawn(async move {
                        let _ = save_ui_preferences(snapshot).await;
                    });
                },
            }
        }

        if show_push() {
            PushModal {
                source_name: stack.as_ref().map(|stack| stack.name.clone()).unwrap_or_default(),
                source_role: stack.as_ref().map(|stack| stack.role).unwrap_or(StackRole::Experiment),
                targets: transfer_targets.clone(),
                destination: push_destination,
                rows: push_rows,
                on_copy: move |_| {
                    execute_push(
                        &mut workspace, &mut undo_stack, &mut redo_stack, &mut status,
                        &push_rows(), push_destination(), TransferMode::Copy,
                    );
                    show_push.set(false);
                },
                on_move: move |_| {
                    execute_push(
                        &mut workspace, &mut undo_stack, &mut redo_stack, &mut status,
                        &push_rows(), push_destination(), TransferMode::Move,
                    );
                    show_push.set(false);
                },
                on_cancel: move |_| show_push.set(false),
            }
        }

        if show_pull() {
            PullModal {
                destination_name: stack.as_ref().map(|stack| stack.name.clone()).unwrap_or_default(),
                sources: pull_sources.clone(),
                source: pull_source,
                filter: pull_filter,
                packs: packs.clone(),
                cards: pull_visible_cards.clone(),
                available_cards: pull_source_cards.clone(),
                source_total: pull_source_total,
                selection: pull_selection,
                can_move: pull_can_move,
                preferences,
                on_copy: move |_| {
                    execute_pull(
                        &catalog_for_pull_copy, &mut workspace, &mut undo_stack, &mut redo_stack, &mut status,
                        PullRequest { source_stack_id: pull_source(), selected: pull_selection(), mode: TransferMode::Copy },
                    );
                    show_pull.set(false);
                },
                on_move: move |_| {
                    execute_pull(
                        &catalog_for_pull_move, &mut workspace, &mut undo_stack, &mut redo_stack, &mut status,
                        PullRequest { source_stack_id: pull_source(), selected: pull_selection(), mode: TransferMode::Move },
                    );
                    show_pull.set(false);
                },
                on_cancel: move |_| show_pull.set(false),
            }
        }

        if let Some(kind) = save_kind() {
            SaveFileModal {
                kind,
                base_filename: if kind == SaveKind::CardPool { pool_filename.clone() } else { decks_filename.clone() },
                preferred_directory: if kind == SaveKind::CardPool {
                    preferences().card_pool_export_directory
                } else {
                    preferences().decks_export_directory
                },
                workspace: workspace_snapshot.clone(),
                catalog: catalog.clone(),
                on_directory_changed: move |directory| {
                    if kind == SaveKind::CardPool {
                        preferences.write().card_pool_export_directory = directory;
                    } else {
                        preferences.write().decks_export_directory = directory;
                    }
                    let snapshot = preferences();
                    spawn(async move {
                        let _ = save_ui_preferences(snapshot).await;
                    });
                },
                on_saved: move |completion: SaveCompletion| {
                    if kind == SaveKind::CardPool {
                        preferences.write().card_pool_export_directory = completion.target.directory.clone();
                    } else {
                        let mut current = preferences.write();
                        current.decks_export_directory = completion.target.directory.clone();
                        current.deck_quick_save_filename = if completion.format == ExportFormat::Json
                            && completion.filename_customized
                        {
                            completion.target.filename.clone()
                        } else {
                            String::new()
                        };
                    }
                    let snapshot = preferences();
                    spawn(async move {
                        let _ = save_ui_preferences(snapshot).await;
                    });
                    status.set(format!("Saved to {}", completion.path));
                    save_kind.set(None);
                },
                on_cancel: move |_| save_kind.set(None),
            }
        }

        if let Some((stack_id, stack_name)) = pending_stack_delete() {
            div { class: "modal_backdrop", role: "presentation",
                section { class: "confirm_modal", role: "dialog", aria_modal: "true", aria_labelledby: "delete_stack_title",
                    header { class: "modal_header",
                        div {
                            p { class: "eyebrow", "Delete stack" }
                            h2 { id: "delete_stack_title", "Delete {stack_name}?" }
                        }
                        button { class: "icon_button modal_cancel", aria_label: "Close", onclick: move |_| pending_stack_delete.set(None), "×" }
                    }
                    p { "This removes the stack and all of its card quantities from the current workspace. You can still use Undo immediately afterward." }
                    div { class: "modal_actions",
                        button { class: "button ghost", onclick: move |_| pending_stack_delete.set(None), "Cancel" }
                        button {
                            class: "button danger",
                            onclick: move |_| {
                                let id = stack_id.clone();
                                commit(
                                    &mut workspace,
                                    &mut undo_stack,
                                    &mut redo_stack,
                                    &mut status,
                                    "Deleted the stack",
                                    move |workspace| { workspace.remove_stack(&id); },
                                );
                                pending_stack_delete.set(None);
                                selected_card_id.set(String::new());
                                filter.set(FilterSpec::default());
                            },
                            "Yes, delete"
                        }
                    }
                }
            }
        }
    }
}
