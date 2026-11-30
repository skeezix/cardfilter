//! Quantity-aware push and pull dialogs.

use crate::domain::{CardDefinition, CardStack, FilterSpec, PackDefinition, StackRole};
use crate::services::UiPreferences;
use crate::ui::{card_art_src, CardHoverSummary, EmptyStack, FilterPanel, GalleryScaleControl};
use crate::workbench::TransferItem;
use dioxus::prelude::*;
use std::collections::BTreeSet;

#[component]
pub(crate) fn PushModal(
    source_name: String,
    source_role: StackRole,
    targets: Vec<CardStack>,
    mut destination: Signal<String>,
    mut rows: Signal<Vec<TransferItem>>,
    on_copy: EventHandler<MouseEvent>,
    on_move: EventHandler<MouseEvent>,
    on_cancel: EventHandler<MouseEvent>,
) -> Element {
    let total: u32 = rows.read().iter().map(|row| u32::from(row.quantity)).sum();
    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "transfer_modal push_modal", role: "dialog", aria_modal: "true", aria_labelledby: "push_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", "Push visible cards" }
                        h2 { id: "push_title", "From {source_name}" }
                    }
                    button { class: "icon_button modal_cancel", aria_label: "Close", onclick: move |event| on_cancel.call(event), "×" }
                }
                label { class: "modal_select",
                    span { "Destination stack" }
                    select {
                        value: destination,
                        onchange: move |event| destination.set(event.value()),
                        for target in targets {
                            option { value: target.stack_id, "{target.name} ({target.role.label()})" }
                        }
                    }
                }
                p { class: "modal_hint", "The manifest starts with exactly the cards visible in the current filtered view." }
                div { class: "transfer_table_wrap",
                    table { class: "transfer_table",
                        thead { tr { th { "Card" } th { "Cost" } th { "Traits" } th { "Quantity" } th { "" } } }
                        tbody {
                            for row in rows() {
                                tr { key: "{row.card_id}",
                                    td { strong { "{row.name}" } }
                                    td { "{row.cost}" }
                                    td { "{row.traits}" }
                                    td {
                                        div { class: "quantity_stepper compact",
                                            button {
                                                aria_label: "Reduce {row.name} quantity",
                                                disabled: row.quantity <= 1,
                                                onclick: {
                                                    let card_id = row.card_id.clone();
                                                    move |_| if let Some(item) = rows.write().iter_mut().find(|item| item.card_id == card_id) {
                                                        item.quantity = item.quantity.saturating_sub(1).max(1);
                                                    }
                                                },
                                                "−"
                                            }
                                            output { "{row.quantity}" }
                                            button {
                                                aria_label: "Increase {row.name} quantity",
                                                disabled: row.quantity >= row.available_quantity,
                                                onclick: {
                                                    let card_id = row.card_id.clone();
                                                    move |_| if let Some(item) = rows.write().iter_mut().find(|item| item.card_id == card_id) {
                                                        item.quantity = item.quantity.saturating_add(1).min(item.available_quantity);
                                                    }
                                                },
                                                "+"
                                            }
                                        }
                                    }
                                    td {
                                        button {
                                            class: "trash_button",
                                            aria_label: "Remove {row.name} from manifest",
                                            title: "Remove row",
                                            onclick: {
                                                let card_id = row.card_id.clone();
                                                move |_| rows.write().retain(|item| item.card_id != card_id)
                                            },
                                            "⌫"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                footer { class: "modal_footer",
                    span { "{rows.read().len()} unique · {total} cards" }
                    div { class: "modal_actions",
                        button { class: "button ghost", onclick: move |event| on_cancel.call(event), "Cancel" }
                        button { class: "button ghost", disabled: rows.read().is_empty() || destination().is_empty() || source_role == StackRole::CardPool, onclick: move |event| on_move.call(event), "Move to" }
                        button { class: "button primary", disabled: rows.read().is_empty() || destination().is_empty(), onclick: move |event| on_copy.call(event), "Copy to" }
                    }
                }
                if source_role == StackRole::CardPool {
                    p { class: "transfer_note", "Card-pool contents can be copied, but not moved, so availability remains intact." }
                }
            }
        }
    }
}

#[component]
pub(crate) fn PullModal(
    destination_name: String,
    sources: Vec<(String, String)>,
    mut source: Signal<String>,
    filter: Signal<FilterSpec>,
    packs: Vec<PackDefinition>,
    cards: Vec<CardDefinition>,
    available_cards: Vec<CardDefinition>,
    source_total: usize,
    mut selection: Signal<BTreeSet<String>>,
    can_move: bool,
    preferences: Signal<UiPreferences>,
    on_copy: EventHandler<MouseEvent>,
    on_move: EventHandler<MouseEvent>,
    on_cancel: EventHandler<MouseEvent>,
) -> Element {
    let mut gallery = use_signal(|| true);
    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "transfer_modal pull_modal", role: "dialog", aria_modal: "true", aria_labelledby: "pull_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", "Pull cards into" }
                        h2 { id: "pull_title", "{destination_name}" }
                    }
                    button { class: "icon_button modal_cancel", aria_label: "Close", onclick: move |event| on_cancel.call(event), "×" }
                }
                div { class: "pull_source_bar",
                    label { class: "modal_select",
                        span { "Source" }
                        select {
                            value: source,
                            onchange: move |event| {
                                // Selections belong to one source and must not leak into another.
                                source.set(event.value());
                                selection.write().clear();
                                filter.set(FilterSpec::default());
                            },
                            for (id, name) in sources { option { value: id, "{name}" } }
                        }
                    }
                    div { class: "segmented", aria_label: "Picker view mode",
                        button { class: if gallery() { "active" } else { "" }, onclick: move |_| gallery.set(true), "Gallery" }
                        button { class: if !gallery() { "active" } else { "" }, onclick: move |_| gallery.set(false), "List" }
                    }
                    if gallery() {
                        GalleryScaleControl { preferences }
                    }
                    button {
                        class: "text_button inline",
                        disabled: cards.is_empty(),
                        onclick: {
                            let visible_ids: Vec<String> = cards.iter().map(|card| card.card_id.clone()).collect();
                            move |_| selection.write().extend(visible_ids.clone())
                        },
                        "Select visible"
                    }
                    button { class: "text_button inline", disabled: selection.read().is_empty(), onclick: move |_| selection.write().clear(), "Clear" }
                }
                div { class: "pull_workspace",
                    FilterPanel { filter, packs, available_cards, match_count: cards.len(), total_count: source_total }
                    section { class: "picker_browser",
                        if cards.is_empty() {
                            EmptyStack { has_filter: true }
                        } else if gallery() {
                            div { class: "picker_grid", style: "--gallery-card-width: {preferences().gallery_card_width}px",
                                for card in cards.clone() {
                                    label { key: "{card.card_id}", class: if selection.read().contains(&card.card_id) { "picker_card selected" } else { "picker_card" },
                                        input {
                                            r#type: "checkbox",
                                            checked: selection.read().contains(&card.card_id),
                                            onchange: {
                                                let card_id = card.card_id.clone();
                                                move |_| toggle_set(&mut selection, card_id.clone())
                                            },
                                        }
                                        img { src: card_art_src(&card), alt: "{card.name}", loading: "lazy", decoding: "async" }
                                        strong { "{card.name}" }
                                        span { {format!("{} · {}", card.cost.clone().unwrap_or_else(|| "—".into()), card.traits)} }
                                        CardHoverSummary { card: card.clone() }
                                    }
                                }
                            }
                        } else {
                            table { class: "transfer_table picker_table",
                                thead { tr { th { "Pick" } th { "Card" } th { "Cost" } th { "Traits" } th { "Pack" } } }
                                tbody { for card in cards.clone() {
                                    tr { key: "{card.card_id}",
                                        td { input { r#type: "checkbox", checked: selection.read().contains(&card.card_id), onchange: { let card_id = card.card_id.clone(); move |_| toggle_set(&mut selection, card_id.clone()) } } }
                                        td { class: "list_card_cell",
                                            strong { "{card.name}" }
                                            CardHoverSummary { card: card.clone() }
                                        }
                                        td { {card.cost.clone().unwrap_or_else(|| "—".into())} }
                                        td { "{card.traits}" }
                                        td { "{card.pack_name}" }
                                    }
                                } }
                            }
                        }
                    }
                }
                footer { class: "modal_footer",
                    span { "{selection.read().len()} selected" }
                    div { class: "modal_actions",
                        button { class: "button ghost", onclick: move |event| on_cancel.call(event), "Cancel" }
                        button { class: "button ghost", disabled: selection.read().is_empty() || !can_move, onclick: move |event| on_move.call(event), "Move from" }
                        button { class: "button primary", disabled: selection.read().is_empty(), onclick: move |event| on_copy.call(event), "Copy from" }
                    }
                }
            }
        }
    }
}

fn toggle_set(selection: &mut Signal<BTreeSet<String>>, card_id: String) {
    if selection.read().contains(&card_id) {
        selection.write().remove(&card_id);
    } else {
        selection.write().insert(card_id);
    }
}
