//! Save dialogs and human-readable export rendering.

use crate::domain::{CardDefinition, CardStack, StackRole, Workspace};
use crate::services::{
    pick_directory, prepare_save_target, save_card_pool_file, save_decks_file, save_text_export,
    ExportFormat, FileTarget, SaveFileOutcome,
};
use dioxus::prelude::*;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveKind {
    CardPool,
    Decks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SaveCompletion {
    pub path: String,
    pub target: FileTarget,
    pub format: ExportFormat,
    pub filename_customized: bool,
}

impl SaveKind {
    fn title(self) -> &'static str {
        match self {
            Self::CardPool => "Save card pool",
            Self::Decks => "Save decks",
        }
    }

    fn intent(self) -> &'static str {
        match self {
            Self::CardPool => "Save this card pool for future use.",
            Self::Decks => "Save the decks and sideboards in Deck construction.",
        }
    }

    fn uniquify(self) -> bool {
        self == Self::Decks
    }
}

impl ExportFormat {
    fn key(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::StandardMarkdown => "markdown",
            Self::PlainText => "text",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::StandardMarkdown => "Standard Markdown",
            Self::PlainText => "Plain text",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "markdown" => Self::StandardMarkdown,
            "text" => Self::PlainText,
            _ => Self::Json,
        }
    }
}

#[component]
pub(crate) fn SaveFileModal(
    kind: SaveKind,
    base_filename: String,
    preferred_directory: String,
    workspace: Workspace,
    catalog: Rc<Vec<CardDefinition>>,
    on_directory_changed: EventHandler<String>,
    on_saved: EventHandler<SaveCompletion>,
    on_cancel: EventHandler<MouseEvent>,
) -> Element {
    let base_for_prepare = base_filename.clone();
    let directory_for_prepare = preferred_directory.clone();
    // Preparing a destination chooses names only; opening the modal must not create a file.
    let preparation = use_resource(move || {
        let base_filename = base_for_prepare.clone();
        let preferred_directory = directory_for_prepare.clone();
        async move {
            prepare_save_target(
                base_filename,
                kind.uniquify(),
                ExportFormat::Json,
                preferred_directory,
            )
            .await
        }
    });
    let mut initialized = use_signal(|| false);
    let mut directory = use_signal(String::new);
    let mut filename = use_signal(String::new);
    let mut suggested_filename = use_signal(String::new);
    let mut saving = use_signal(|| false);
    let mut error = use_signal(String::new);
    let mut conflict_path = use_signal(|| None::<String>);
    let mut export_format = use_signal(|| ExportFormat::Json);

    if !initialized() {
        if let Some(Ok(target)) = preparation() {
            directory.set(target.directory);
            filename.set(target.filename.clone());
            suggested_filename.set(target.filename);
            initialized.set(true);
        }
    }

    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "save_file_modal", role: "dialog", aria_modal: "true", aria_labelledby: "save_file_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", if export_format() == ExportFormat::Json { "Portable document" } else { "Readable export" } }
                        h2 { id: "save_file_title", "{kind.title()}" }
                    }
                    button { class: "icon_button modal_cancel", aria_label: "Close", disabled: saving(), onclick: move |event| on_cancel.call(event), "×" }
                }
                p { class: "save_intent",
                    if export_format() == ExportFormat::Json {
                        "{kind.intent()}"
                    } else {
                        "Export a readable snapshot. Markdown and plain-text exports cannot be loaded back into Cardfilter."
                    }
                }

                if let Some(Err(preparation_error)) = preparation() {
                    p { class: "save_error", "Could not prepare destination: {preparation_error}" }
                } else if !initialized() {
                    p { class: "save_loading", "Preparing the default destination…" }
                } else {
                    label { class: "save_field",
                        span { "Format" }
                        select {
                            value: export_format().key(),
                            disabled: saving(),
                            onchange: move |event| {
                                let next = ExportFormat::from_key(&event.value());
                                export_format.set(next);
                                filename.set(next.apply_extension(&filename()));
                                suggested_filename.set(next.apply_extension(&suggested_filename()));
                                conflict_path.set(None);
                                error.set(String::new());
                            },
                            option { value: ExportFormat::Json.key(), "{ExportFormat::Json.label()}" }
                            option { value: ExportFormat::StandardMarkdown.key(), "{ExportFormat::StandardMarkdown.label()}" }
                            option { value: ExportFormat::PlainText.key(), "{ExportFormat::PlainText.label()}" }
                        }
                    }
                    label { class: "save_field",
                        span { "Destination folder" }
                        div { class: "directory_control",
                            output { title: "{directory}", "{directory}" }
                            button {
                                class: "icon_button compact",
                                title: "Choose folder",
                                aria_label: "Choose destination folder",
                                disabled: saving(),
                                onclick: {
                                    move |_| {
                                        let current = directory();
                                        let base = filename();
                                        let format = export_format();
                                        let was_customized = filename() != suggested_filename();
                                        spawn(async move {
                                            match pick_directory(current, base, kind.uniquify(), format).await {
                                                Ok(Some(target)) => {
                                                    directory.set(target.directory.clone());
                                                    filename.set(target.filename.clone());
                                                    if !was_customized {
                                                        suggested_filename.set(target.filename);
                                                    }
                                                    on_directory_changed.call(target.directory);
                                                    conflict_path.set(None);
                                                    error.set(String::new());
                                                }
                                                Ok(None) => {}
                                                Err(pick_error) => error.set(format!("Folder picker failed: {pick_error}")),
                                            }
                                        });
                                    }
                                },
                                "…"
                            }
                        }
                    }
                    label { class: "save_field",
                        span { "Filename" }
                        input {
                            value: filename,
                            disabled: saving(),
                            oninput: move |event| {
                                filename.set(event.value());
                                conflict_path.set(None);
                                error.set(String::new());
                            },
                        }
                    }

                    if let Some(path) = conflict_path() {
                        section { class: "overwrite_warning", role: "alert",
                            strong { "A file already exists at this destination." }
                            code { "{path}" }
                            p { "Overriding will replace that file with the current {kind.title().to_lowercase()}." }
                            div { class: "modal_actions",
                                button { class: "button ghost", disabled: saving(), onclick: move |_| conflict_path.set(None), "Cancel" }
                                button {
                                    class: "button danger",
                                    disabled: saving(),
                                    onclick: move |_| {
                                        saving.set(true);
                                        let target = FileTarget { directory: directory(), filename: filename() };
                                        let saved_target = target.clone();
                                        let filename_customized = filename() != suggested_filename();
                                        let snapshot = workspace.clone();
                                        let cards = catalog.clone();
                                        let format = export_format();
                                        spawn(async move {
                                            match save_document(kind, snapshot, &cards, target, format, true).await {
                                                Ok(SaveFileOutcome::Saved { path }) => on_saved.call(SaveCompletion {
                                                    path,
                                                    target: saved_target,
                                                    format,
                                                    filename_customized,
                                                }),
                                                Ok(SaveFileOutcome::AlreadyExists { .. }) => error.set("The file still exists and could not be overridden.".to_string()),
                                                Err(save_error) => error.set(save_error),
                                            }
                                            saving.set(false);
                                        });
                                    },
                                    "Override"
                                }
                            }
                        }
                    } else {
                        if !error().is_empty() {
                            p { class: "save_error", "{error}" }
                        }
                        div { class: "modal_actions",
                            button { class: "button ghost", disabled: saving(), onclick: move |event| on_cancel.call(event), "Cancel" }
                            button {
                                class: "button primary",
                                disabled: saving() || filename().trim().is_empty(),
                                onclick: move |_| {
                                    saving.set(true);
                                    error.set(String::new());
                                    let target = FileTarget { directory: directory(), filename: filename() };
                                    let saved_target = target.clone();
                                    let filename_customized = filename() != suggested_filename();
                                    let snapshot = workspace.clone();
                                    let cards = catalog.clone();
                                    let format = export_format();
                                    spawn(async move {
                                        match save_document(kind, snapshot, &cards, target, format, false).await {
                                            Ok(SaveFileOutcome::Saved { path }) => on_saved.call(SaveCompletion {
                                                path,
                                                target: saved_target,
                                                format,
                                                filename_customized,
                                            }),
                                            Ok(SaveFileOutcome::AlreadyExists { path }) => conflict_path.set(Some(path)),
                                            Err(save_error) => error.set(save_error),
                                        }
                                        saving.set(false);
                                    });
                                },
                                if saving() { "Saving…" } else if export_format() == ExportFormat::Json { "Save" } else { "Export" }
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn save_document(
    kind: SaveKind,
    workspace: Workspace,
    catalog: &[CardDefinition],
    target: FileTarget,
    format: ExportFormat,
    overwrite: bool,
) -> Result<SaveFileOutcome, String> {
    // Only JSON is loadable; readable formats are deliberately one-way exports.
    if format != ExportFormat::Json {
        let contents = render_export(kind, &workspace, catalog, format)?;
        return save_text_export(target, contents, format, overwrite).await;
    }
    match kind {
        SaveKind::CardPool => {
            let file = workspace
                .card_pool_file()
                .ok_or_else(|| "The workspace has no card pool to save.".to_string())?;
            save_card_pool_file(target, file, overwrite).await
        }
        SaveKind::Decks => save_decks_file(target, workspace.decks_file(), overwrite).await,
    }
}

fn render_export(
    kind: SaveKind,
    workspace: &Workspace,
    catalog: &[CardDefinition],
    format: ExportFormat,
) -> Result<String, String> {
    match (kind, format) {
        (SaveKind::CardPool, ExportFormat::StandardMarkdown) => {
            render_card_pool_markdown(workspace, catalog)
        }
        (SaveKind::CardPool, ExportFormat::PlainText) => render_card_pool_text(workspace, catalog),
        (SaveKind::Decks, ExportFormat::StandardMarkdown) => {
            Ok(render_decks_markdown(workspace, catalog))
        }
        (SaveKind::Decks, ExportFormat::PlainText) => Ok(render_decks_text(workspace, catalog)),
        (_, ExportFormat::Json) => Err("JSON is not a text export format".to_string()),
    }
}

fn render_card_pool_markdown(
    workspace: &Workspace,
    catalog: &[CardDefinition],
) -> Result<String, String> {
    let pool = workspace
        .pool()
        .ok_or_else(|| "The workspace has no card pool to export.".to_string())?;
    let mut output = format!(
        "# Cardpool: {}\n\n## Cards\n\n",
        escape_markdown(&pool.name)
    );
    append_markdown_cards(&mut output, pool, catalog);
    Ok(output)
}

fn render_card_pool_text(
    workspace: &Workspace,
    catalog: &[CardDefinition],
) -> Result<String, String> {
    let pool = workspace
        .pool()
        .ok_or_else(|| "The workspace has no card pool to export.".to_string())?;
    let mut output = format!("Cardpool: {}\n\nCards\n=====\n", pool.name);
    append_plain_cards(&mut output, pool, catalog);
    Ok(output)
}

fn render_decks_markdown(workspace: &Workspace, catalog: &[CardDefinition]) -> String {
    let decks: Vec<&CardStack> = workspace
        .stacks
        .iter()
        .filter(|stack| stack.role == StackRole::Deck)
        .collect();
    let sideboards: Vec<&CardStack> = workspace
        .stacks
        .iter()
        .filter(|stack| stack.role == StackRole::Sideboard)
        .collect();
    let deck_name = decks.first().map_or("Untitled", |deck| deck.name.as_str());
    let mut output = format!("# Deck {}\n\n", escape_markdown(deck_name));
    append_markdown_section(&mut output, "Deck", &decks, catalog);
    append_markdown_section(&mut output, "Sideboard", &sideboards, catalog);
    output
}

fn render_decks_text(workspace: &Workspace, catalog: &[CardDefinition]) -> String {
    let decks: Vec<&CardStack> = workspace
        .stacks
        .iter()
        .filter(|stack| stack.role == StackRole::Deck)
        .collect();
    let sideboards: Vec<&CardStack> = workspace
        .stacks
        .iter()
        .filter(|stack| stack.role == StackRole::Sideboard)
        .collect();
    let deck_name = decks.first().map_or("Untitled", |deck| deck.name.as_str());
    let mut output = format!("Deck {deck_name}\n\n");
    append_plain_section(&mut output, "Deck", &decks, catalog);
    append_plain_section(&mut output, "Sideboard", &sideboards, catalog);
    output
}

fn append_markdown_section(
    output: &mut String,
    title: &str,
    stacks: &[&CardStack],
    catalog: &[CardDefinition],
) {
    output.push_str(&format!("## {title}\n\n"));
    if stacks.is_empty() {
        output.push_str("_No cards._\n\n");
        return;
    }
    for stack in stacks {
        if stacks.len() > 1 {
            output.push_str(&format!("### {}\n\n", escape_markdown(&stack.name)));
        }
        append_markdown_cards(output, stack, catalog);
        output.push('\n');
    }
}

fn append_plain_section(
    output: &mut String,
    title: &str,
    stacks: &[&CardStack],
    catalog: &[CardDefinition],
) {
    output.push_str(title);
    output.push('\n');
    output.push_str(&"=".repeat(title.len()));
    output.push('\n');
    if stacks.is_empty() {
        output.push_str("No cards.\n\n");
        return;
    }
    for stack in stacks {
        if stacks.len() > 1 {
            output.push_str(&format!("[{}]\n", stack.name));
        }
        append_plain_cards(output, stack, catalog);
        output.push('\n');
    }
}

fn append_markdown_cards(output: &mut String, stack: &CardStack, catalog: &[CardDefinition]) {
    let lines = card_lines(stack, catalog);
    if lines.is_empty() {
        output.push_str("_No cards._\n");
    } else {
        for (name, quantity) in lines {
            output.push_str(&format!("- {quantity}x {}\n", escape_markdown(&name)));
        }
    }
}

fn append_plain_cards(output: &mut String, stack: &CardStack, catalog: &[CardDefinition]) {
    let lines = card_lines(stack, catalog);
    if lines.is_empty() {
        output.push_str("No cards.\n");
    } else {
        for (name, quantity) in lines {
            output.push_str(&format!("{quantity}x {name}\n"));
        }
    }
}

fn card_lines(stack: &CardStack, catalog: &[CardDefinition]) -> Vec<(String, u16)> {
    let names: BTreeMap<&str, &str> = catalog
        .iter()
        .map(|card| (card.card_id.as_str(), card.name.as_str()))
        .collect();
    let mut lines: Vec<(String, u16)> = stack
        .entries
        .iter()
        .map(|(card_id, quantity)| {
            (
                names
                    .get(card_id.as_str())
                    .copied()
                    .unwrap_or(card_id)
                    .to_string(),
                *quantity,
            )
        })
        .collect();
    // Stable name ordering keeps exported files pleasant to read and diff.
    lines.sort_by_key(|(name, _)| name.to_lowercase());
    lines
}

fn escape_markdown(value: &str) -> String {
    value
        .chars()
        .flat_map(|character| {
            if matches!(character, '\\' | '*' | '_' | '[' | ']' | '<' | '>' | '#') {
                vec!['\\', character]
            } else {
                vec![character]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(card_id: &str, name: &str) -> CardDefinition {
        CardDefinition {
            card_id: card_id.to_string(),
            name: name.to_string(),
            card_type: "event".to_string(),
            sphere: "spirit".to_string(),
            cost: Some("1".to_string()),
            traits: String::new(),
            text: String::new(),
            pack_name: "Test Pack".to_string(),
            pack_code: "test".to_string(),
            release_group: "Test".to_string(),
            quantity: 1,
            has_art: false,
        }
    }

    fn workspace() -> Workspace {
        Workspace {
            name: "Test workspace".to_string(),
            game_name: "Test game".to_string(),
            selected_stack_id: "deck".to_string(),
            stacks: vec![
                CardStack {
                    stack_id: "pool".to_string(),
                    name: "Core & Friends".to_string(),
                    role: StackRole::CardPool,
                    entries: [("002".to_string(), 3)].into_iter().collect(),
                },
                CardStack {
                    stack_id: "deck".to_string(),
                    name: "Three Hunters".to_string(),
                    role: StackRole::Deck,
                    entries: [("001".to_string(), 2)].into_iter().collect(),
                },
                CardStack {
                    stack_id: "sideboard".to_string(),
                    name: "Swaps".to_string(),
                    role: StackRole::Sideboard,
                    entries: [("002".to_string(), 1)].into_iter().collect(),
                },
            ],
            next_stack_number: 1,
        }
    }

    #[test]
    fn changing_export_format_replaces_known_extensions() {
        assert_eq!(
            ExportFormat::StandardMarkdown.apply_extension("decks_test.json"),
            "decks_test.md"
        );
        assert_eq!(
            ExportFormat::PlainText.apply_extension("decks_test.MD"),
            "decks_test.txt"
        );
        assert_eq!(
            ExportFormat::Json.apply_extension("decks_test.txt"),
            "decks_test.json"
        );
    }

    #[test]
    fn deck_markdown_has_named_deck_and_sideboard_sections() {
        let output = render_decks_markdown(
            &workspace(),
            &[
                card("001", "A Test of Will"),
                card("002", "Unexpected Courage"),
            ],
        );
        assert!(output.starts_with("# Deck Three Hunters\n\n## Deck\n\n"));
        assert!(output.contains("- 2x A Test of Will"));
        assert!(output.contains("## Sideboard\n\n- 1x Unexpected Courage"));
    }

    #[test]
    fn card_pool_plain_text_uses_names_and_quantities() {
        let output = render_card_pool_text(
            &workspace(),
            &[
                card("001", "A Test of Will"),
                card("002", "Unexpected Courage"),
            ],
        )
        .unwrap();
        assert!(output.starts_with("Cardpool: Core & Friends\n\nCards\n====="));
        assert!(output.contains("3x Unexpected Courage"));
    }
}
