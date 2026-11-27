use crate::domain::Workspace;
use crate::server::{
    pick_directory, prepare_save_target, save_card_pool_file, save_decks_file, FileTarget,
    SaveFileOutcome,
};
use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveKind {
    CardPool,
    Decks,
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

#[component]
pub(crate) fn SaveFileModal(
    kind: SaveKind,
    base_filename: String,
    workspace: Workspace,
    on_saved: EventHandler<String>,
    on_cancel: EventHandler<MouseEvent>,
) -> Element {
    let base_for_prepare = base_filename.clone();
    let preparation = use_resource(move || {
        let base_filename = base_for_prepare.clone();
        async move { prepare_save_target(base_filename, kind.uniquify()).await }
    });
    let mut initialized = use_signal(|| false);
    let mut directory = use_signal(String::new);
    let mut filename = use_signal(String::new);
    let mut saving = use_signal(|| false);
    let mut error = use_signal(String::new);
    let mut conflict_path = use_signal(|| None::<String>);

    if !initialized() {
        if let Some(Ok(target)) = preparation() {
            directory.set(target.directory);
            filename.set(target.filename);
            initialized.set(true);
        }
    }

    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "save_file_modal", role: "dialog", aria_modal: "true", aria_labelledby: "save_file_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", "Portable JSON" }
                        h2 { id: "save_file_title", "{kind.title()}" }
                    }
                    button { class: "icon_button", aria_label: "Close", disabled: saving(), onclick: move |event| on_cancel.call(event), "×" }
                }
                p { class: "save_intent", "{kind.intent()}" }

                if let Some(Err(preparation_error)) = preparation() {
                    p { class: "save_error", "Could not prepare destination: {preparation_error}" }
                } else if !initialized() {
                    p { class: "save_loading", "Preparing the default destination…" }
                } else {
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
                                    let base_filename = base_filename.clone();
                                    move |_| {
                                        let current = directory();
                                        let base = base_filename.clone();
                                        spawn(async move {
                                            match pick_directory(current, base, kind.uniquify()).await {
                                                Ok(Some(target)) => {
                                                    directory.set(target.directory);
                                                    filename.set(target.filename);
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
                                        let snapshot = workspace.clone();
                                        spawn(async move {
                                            match save_document(kind, snapshot, target, true).await {
                                                Ok(SaveFileOutcome::Saved { path }) => on_saved.call(path),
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
                                    let snapshot = workspace.clone();
                                    spawn(async move {
                                        match save_document(kind, snapshot, target, false).await {
                                            Ok(SaveFileOutcome::Saved { path }) => on_saved.call(path),
                                            Ok(SaveFileOutcome::AlreadyExists { path }) => conflict_path.set(Some(path)),
                                            Err(save_error) => error.set(save_error),
                                        }
                                        saving.set(false);
                                    });
                                },
                                if saving() { "Saving…" } else { "Save" }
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
    target: FileTarget,
    overwrite: bool,
) -> Result<SaveFileOutcome, String> {
    match kind {
        SaveKind::CardPool => {
            let file = workspace
                .card_pool_file()
                .ok_or_else(|| "The workspace has no card pool to save.".to_string())?;
            save_card_pool_file(target, file, overwrite)
                .await
                .map_err(|error| error.to_string())
        }
        SaveKind::Decks => save_decks_file(target, workspace.decks_file(), overwrite)
            .await
            .map_err(|error| error.to_string()),
    }
}
