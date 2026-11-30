//! Reusable card browsing, filtering, and navigation components.

use crate::domain::{CardDefinition, FilterSpec, PackDefinition};
use crate::services::{
    save_ui_preferences, UiPreferences, MAX_GALLERY_CARD_WIDTH, MIN_GALLERY_CARD_WIDTH,
};
use dioxus::prelude::*;
use std::collections::BTreeSet;

#[cfg(not(feature = "desktop"))]
const ASSET_DIRECTORY: Asset = asset!("/assets");
#[cfg(feature = "desktop")]
const PLAYER_BACK: Asset = asset!("/assets/player_back.jpg");

#[component]
pub(crate) fn StackTile(
    stack: crate::domain::CardStack,
    selected: bool,
    invalid_count: usize,
    on_select: EventHandler<String>,
) -> Element {
    let label = stack.role.label();
    let role_class = stack.role.css_class();
    rsx! {
        button {
            class: if selected { format!("stack_tile {role_class} selected") } else { format!("stack_tile {role_class}") },
            onclick: move |_| on_select.call(stack.stack_id.clone()),
            div { class: "stack_visual",
                div { class: "card_edge edge_three" }
                div { class: "card_edge edge_two" }
                div { class: "card_edge edge_one" }
                div { class: "stack_face",
                    span { class: "stack_monogram", "{stack.name.chars().next().unwrap_or('C')}" }
                    small { "{label}" }
                }
            }
            div { class: "stack_copy",
                strong { "{stack.name}" }
                span { "{stack.total_cards()} cards · {stack.unique_cards()} unique" }
                if invalid_count > 0 {
                    em { "⚠ {invalid_count} unavailable" }
                }
            }
        }
    }
}

#[component]
pub(crate) fn FilterPanel(
    filter: Signal<FilterSpec>,
    packs: Vec<PackDefinition>,
    available_cards: Vec<CardDefinition>,
    match_count: usize,
    total_count: usize,
) -> Element {
    let card_types: BTreeSet<String> = available_cards
        .iter()
        .map(|card| card.card_type.clone())
        .collect();
    let spheres: BTreeSet<String> = available_cards
        .iter()
        .map(|card| card.sphere.clone())
        .collect();
    let release_groups: BTreeSet<String> = available_cards
        .iter()
        .map(|card| card.release_group.clone())
        .collect();
    let pack_codes: BTreeSet<String> = available_cards
        .iter()
        .map(|card| card.pack_code.clone())
        .collect();
    let mut costs: Vec<String> = available_cards
        .iter()
        .filter_map(|card| card.cost.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    costs.sort_by_key(|cost| cost.parse::<u16>().unwrap_or(u16::MAX));

    let valid_types = card_types.clone();
    let valid_spheres = spheres.clone();
    let valid_releases = release_groups.clone();
    let valid_packs = pack_codes.clone();
    let valid_costs: BTreeSet<String> = costs.iter().cloned().collect();
    use_effect(move || {
        // Stack changes can leave a selected facet meaningless; clear only stale choices.
        let current = filter();
        let needs_update = (current.card_type != "all"
            && !valid_types.contains(&current.card_type))
            || (current.sphere != "all" && !valid_spheres.contains(&current.sphere))
            || (current.release_group != "all" && !valid_releases.contains(&current.release_group))
            || (current.pack_code != "all" && !valid_packs.contains(&current.pack_code))
            || current.costs.iter().any(|cost| !valid_costs.contains(cost));
        if needs_update {
            filter.with_mut(|current| {
                if current.card_type != "all" && !valid_types.contains(&current.card_type) {
                    current.card_type = "all".to_string();
                }
                if current.sphere != "all" && !valid_spheres.contains(&current.sphere) {
                    current.sphere = "all".to_string();
                }
                if current.release_group != "all"
                    && !valid_releases.contains(&current.release_group)
                {
                    current.release_group = "all".to_string();
                    current.pack_code = "all".to_string();
                }
                if current.pack_code != "all" && !valid_packs.contains(&current.pack_code) {
                    current.pack_code = "all".to_string();
                }
                current.costs.retain(|cost| valid_costs.contains(cost));
            });
        }
    });
    rsx! {
        aside { class: "filter_panel",
            div { class: "filter_heading",
                div {
                    p { class: "eyebrow", "Live subset" }
                    h3 { "Find cards" }
                }
                span { class: "match_badge", "{match_count}" }
            }
            label {
                span { "Search name, trait, text, or pack" }
                input {
                    class: "card_text_filter",
                    r#type: "search",
                    placeholder: "Try Dwarf, Gondor, draw…",
                    value: filter().query,
                    oninput: move |event| filter.write().query = event.value(),
                }
            }
            label {
                span { "Card type" }
                select {
                    value: filter().card_type,
                    onchange: move |event| filter.write().card_type = event.value(),
                    option { value: "all", "All types" }
                    for card_type in card_types {
                        option { value: card_type.clone(), "{pretty_value(&card_type)}" }
                    }
                }
            }
            label {
                span { "Sphere" }
                select {
                    value: filter().sphere,
                    onchange: move |event| filter.write().sphere = event.value(),
                    option { value: "all", "All spheres" }
                    for sphere in spheres {
                        option { value: sphere.clone(), "{pretty_value(&sphere)}" }
                    }
                }
            }
            fieldset { class: "cost_filter",
                legend { "Resource cost" }
                div { class: "cost_options",
                    button {
                        r#type: "button",
                        class: if filter().costs.is_empty() { "cost_option any active" } else { "cost_option any" },
                        onclick: move |_| filter.write().costs.clear(),
                        "Any cost"
                    }
                    for cost in costs {
                        button {
                            r#type: "button",
                            class: if filter().costs.contains(&cost) { "cost_option active" } else { "cost_option" },
                            aria_pressed: filter().costs.contains(&cost),
                            onclick: move |_| {
                                if filter.read().costs.contains(&cost) {
                                    filter.write().costs.remove(&cost);
                                } else {
                                    filter.write().costs.insert(cost.clone());
                                }
                            },
                            "{cost}"
                        }
                    }
                }
            }
            label {
                span { "Release family / cycle" }
                select {
                    value: filter().release_group,
                    onchange: move |event| {
                        let mut current = filter.write();
                        current.release_group = event.value();
                        current.pack_code = "all".to_string();
                    },
                    option { value: "all", "All release families" }
                    for group in release_groups {
                        option { value: group.clone(), "{group}" }
                    }
                }
            }
            label {
                span { "Specific pack or expansion" }
                select {
                    value: filter().pack_code,
                    onchange: move |event| filter.write().pack_code = event.value(),
                    option { value: "all", "All packs in selected family" }
                    for pack in packs.iter().filter(|pack| pack_codes.contains(&pack.pack_code) && (filter().release_group == "all" || pack.release_group == filter().release_group)) {
                        option { value: pack.pack_code.clone(), "{pack.name} · {pack.release_date}" }
                    }
                }
            }
            label { class: "check_row",
                input {
                    r#type: "checkbox",
                    checked: filter().art_only,
                    onchange: move |event| filter.write().art_only = event.checked(),
                }
                span { "Only bundled artwork" }
            }
            div { class: "filter_preview",
                strong { "Showing {match_count} of {total_count} unique cards" }
                p { "This filter only narrows the current view. It never adds, removes, copies, or moves cards." }
            }
            div { class: "filter_actions",
                button {
                    class: "text_button",
                    onclick: move |_| filter.set(FilterSpec::default()),
                    "Reset filter"
                }
            }
        }
    }
}

#[component]
pub(crate) fn CardGallery(
    cards: Vec<CardDefinition>,
    stack: crate::domain::CardStack,
    unavailable: BTreeSet<String>,
    gallery_card_width: u16,
    on_focus: EventHandler<String>,
    on_add: EventHandler<String>,
    on_remove: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "card_grid", style: "--gallery-card-width: {gallery_card_width}px",
            for card in cards {
                article { key: "{card.card_id}", class: if unavailable.contains(&card.card_id) { "card_item unavailable" } else { "card_item" },
                    button { class: "card_art_button", onclick: {
                        let card_id = card.card_id.clone();
                        move |_| on_focus.call(card_id.clone())
                    },
                        img { src: card_art_src(&card), alt: "{card.name}", loading: "lazy", decoding: "async" }
                        if !card.has_art { span { class: "missing_art", "Artwork not bundled" } }
                        if unavailable.contains(&card.card_id) { span { class: "unavailable_badge", "Unavailable" } }
                    }
                    div { class: "card_item_copy",
                        strong { "{card.name}" }
                        span { "{pretty_value(&card.card_type)} · {pretty_value(&card.sphere)}" }
                        div { class: "quantity_stepper",
                            button { aria_label: "Remove one {card.name}", onclick: {
                                let card_id = card.card_id.clone();
                                move |_| on_remove.call(card_id.clone())
                            }, "−" }
                            output { "{stack.entries.get(&card.card_id).copied().unwrap_or_default()}" }
                            button { aria_label: "Add one {card.name}", onclick: {
                                let card_id = card.card_id.clone();
                                move |_| on_add.call(card_id.clone())
                            }, "+" }
                        }
                    }
                    CardHoverSummary { card: card.clone() }
                }
            }
        }
    }
}

#[component]
pub(crate) fn GalleryScaleControl(mut preferences: Signal<UiPreferences>) -> Element {
    let gallery_card_width = preferences().gallery_card_width;
    rsx! {
        label {
            class: "gallery_scale_control",
            title: "Scale gallery card faces",
            span { class: "gallery_scale_icon", aria_hidden: "true", "⤢" }
            input {
                r#type: "range",
                min: MIN_GALLERY_CARD_WIDTH,
                max: MAX_GALLERY_CARD_WIDTH,
                step: 10,
                value: gallery_card_width,
                aria_label: "Gallery card width",
                oninput: move |event| {
                    if let Ok(width) = event.value().parse::<u16>() {
                        preferences.write().gallery_card_width = width.clamp(MIN_GALLERY_CARD_WIDTH, MAX_GALLERY_CARD_WIDTH);
                    }
                },
                onchange: move |event| {
                    if let Ok(width) = event.value().parse::<u16>() {
                        let width = width.clamp(MIN_GALLERY_CARD_WIDTH, MAX_GALLERY_CARD_WIDTH);
                        preferences.write().gallery_card_width = width;
                        let snapshot = preferences();
                        // Preference writes are best-effort and should never stall the slider.
                        spawn(async move {
                            let _ = save_ui_preferences(snapshot).await;
                        });
                    }
                },
            }
            output { "{gallery_card_width} px" }
        }
    }
}

#[component]
pub(crate) fn StackNavigator(
    stacks: Vec<crate::domain::CardStack>,
    selected_stack_id: String,
    collapsed: bool,
    on_select: EventHandler<String>,
    on_toggle: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        aside {
            class: if collapsed { "stack_navigator collapsed" } else { "stack_navigator" },
            aria_label: "Stack navigator",
            button {
                class: "stack_navigator_toggle",
                aria_label: if collapsed { "Open stack navigator" } else { "Collapse stack navigator" },
                title: if collapsed { "Show stacks" } else { "Hide stacks" },
                onclick: move |event| on_toggle.call(event),
                if collapsed { "‹" } else { "›" }
            }
            if !collapsed {
                div { class: "stack_navigator_body",
                    strong { class: "stack_navigator_heading", "Stacks" }
                    for stack in stacks {
                        button {
                            key: "{stack.stack_id}",
                            class: if stack.stack_id == selected_stack_id { "stack_navigator_item selected" } else { "stack_navigator_item" },
                            title: "View {stack.name}",
                            onclick: move |_| on_select.call(stack.stack_id.clone()),
                            span { class: "stack_navigator_marker {stack.role.css_class()}" }
                            span {
                                strong { "{stack.name}" }
                                small { "{stack.total_cards()} cards" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn CardList(
    cards: Vec<CardDefinition>,
    stack: crate::domain::CardStack,
    unavailable: BTreeSet<String>,
    on_focus: EventHandler<String>,
    on_add: EventHandler<String>,
    on_remove: EventHandler<String>,
) -> Element {
    rsx! {
        div { class: "table_scroll",
            table { class: "card_table",
                thead { tr {
                    th { "Card" }
                    th { "Type" }
                    th { "Sphere" }
                    th { "Cost" }
                    th { "Traits" }
                    th { "Pack" }
                    th { "Quantity" }
                } }
                tbody {
                    for card in cards {
                        tr { key: "{card.card_id}", class: if unavailable.contains(&card.card_id) { "unavailable" } else { "" },
                            td { class: "list_card_cell",
                                button { class: "card_name_button", onclick: {
                                    let card_id = card.card_id.clone();
                                    move |_| on_focus.call(card_id.clone())
                                }, "{card.name}" }
                                if unavailable.contains(&card.card_id) { small { "Unavailable" } }
                                CardHoverSummary { card: card.clone() }
                            }
                            td { "{pretty_value(&card.card_type)}" }
                            td { "{pretty_value(&card.sphere)}" }
                            td { {card.cost.clone().unwrap_or_else(|| "—".to_string())} }
                            td { "{card.traits}" }
                            td { "{card.pack_name}" }
                            td {
                                div { class: "quantity_stepper compact",
                                    button { onclick: {
                                        let card_id = card.card_id.clone();
                                        move |_| on_remove.call(card_id.clone())
                                    }, "−" }
                                    output { "{stack.entries.get(&card.card_id).copied().unwrap_or_default()}" }
                                    button { onclick: {
                                        let card_id = card.card_id.clone();
                                        move |_| on_add.call(card_id.clone())
                                    }, "+" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn FocusView(
    cards: Vec<CardDefinition>,
    stack: crate::domain::CardStack,
    selected_card_id: Signal<String>,
    unavailable: BTreeSet<String>,
    on_add: EventHandler<String>,
    on_remove: EventHandler<String>,
) -> Element {
    let mut pointer_start_x = use_signal(|| None::<f64>);
    let index = cards
        .iter()
        .position(|card| card.card_id == selected_card_id())
        .unwrap_or_default();
    let card = cards.get(index).unwrap_or(&cards[0]).clone();
    let previous_index = if index == 0 {
        cards.len() - 1
    } else {
        index - 1
    };
    let next_index = (index + 1) % cards.len();
    let previous_id = cards[previous_index].card_id.clone();
    let next_id = cards[next_index].card_id.clone();
    let previous_arrow_id = previous_id.clone();
    let next_arrow_id = next_id.clone();
    rsx! {
        div { class: "focus_view",
            div { class: "focus_art_navigation",
                button { class: "focus_arrow previous", aria_label: "Previous card", onclick: move |_| selected_card_id.set(previous_arrow_id.clone()), "‹" }
                div {
                    class: "focus_stage",
                    title: "Drag or swipe left and right to browse cards",
                    onpointerdown: move |event| pointer_start_x.set(Some(event.client_coordinates().x)),
                    onpointercancel: move |_| pointer_start_x.set(None),
                    onpointerup: {
                        let previous_id = previous_id.clone();
                        let next_id = next_id.clone();
                        move |event: Event<PointerData>| {
                            if let Some(start_x) = pointer_start_x() {
                                let distance = event.client_coordinates().x - start_x;
                                // Ignore short movement so ordinary clicks and taps remain clicks.
                                if distance >= 45.0 {
                                    selected_card_id.set(previous_id.clone());
                                } else if distance <= -45.0 {
                                    selected_card_id.set(next_id.clone());
                                }
                            }
                            pointer_start_x.set(None);
                        }
                    },
                    div { class: "ghost_card left" }
                    img { class: "focus_art", draggable: false, src: card_art_src(&card), alt: "{card.name}" }
                    div { class: "ghost_card right" }
                }
                button { class: "focus_arrow next", aria_label: "Next card", onclick: move |_| selected_card_id.set(next_arrow_id.clone()), "›" }
            }
            section { class: "card_inspector",
                p { class: "eyebrow", "{pretty_value(&card.card_type)} · {pretty_value(&card.sphere)}" }
                h3 { "{card.name}" }
                p { class: "traits", "{card.traits}" }
                p { class: "rules_text", dangerous_inner_html: sanitize_card_text(&card.text) }
                dl {
                    div { dt { "Pack" } dd { "{card.pack_name}" } }
                    div { dt { "Cost" } dd { {card.cost.clone().unwrap_or_else(|| "—".to_string())} } }
                    div { dt { "In stack" } dd { "{stack.entries.get(&card.card_id).copied().unwrap_or_default()}" } }
                }
                if unavailable.contains(&card.card_id) {
                    p { class: "legality_warning", "This card is not in the active pool. It remains here so your work is not destroyed." }
                }
                div { class: "focus_actions",
                    button { class: "button ghost", onclick: {
                        let card_id = card.card_id.clone();
                        move |_| on_remove.call(card_id.clone())
                    }, "Remove one" }
                    button { class: "button primary", onclick: {
                        let card_id = card.card_id.clone();
                        move |_| on_add.call(card_id.clone())
                    }, "Add one" }
                }
            }
            div { class: "thumbnail_rail",
                for rail_card in cards.iter().skip(index.saturating_sub(4)).take(9) {
                    button {
                        key: "{rail_card.card_id}",
                        class: if rail_card.card_id == card.card_id { "active" } else { "" },
                        title: "{rail_card.name}",
                        onclick: {
                            let card_id = rail_card.card_id.clone();
                            move |_| selected_card_id.set(card_id.clone())
                        },
                        img { src: card_art_src(rail_card), alt: "", loading: "lazy", decoding: "async" }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn CardHoverSummary(card: CardDefinition) -> Element {
    rsx! {
        aside { class: "card_hover_summary", aria_hidden: "true",
            div { class: "hover_summary_heading",
                strong { "{card.name}" }
                span { {format!("Cost {}", card.cost.clone().unwrap_or_else(|| "—".to_string()))} }
            }
            if !card.traits.is_empty() {
                p { class: "hover_traits", "{card.traits}" }
            }
            p { class: "hover_rules", dangerous_inner_html: sanitize_card_text(&card.text) }
        }
    }
}

#[component]
pub(crate) fn EmptyStack(has_filter: bool) -> Element {
    rsx! {
        div { class: "empty_state",
            div { class: "empty_stack_icon", "▱" }
            if has_filter {
                h3 { "No cards match this filter" }
                p { "Reset or broaden the filter to see this stack again." }
            } else {
                h3 { "This stack is empty" }
                p { "Use “Pull from…” to choose cards from the active pool, another stack, or the game catalog." }
            }
        }
    }
}

fn pretty_value(value: &str) -> String {
    value
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn card_art_src(card: &CardDefinition) -> String {
    #[cfg(feature = "desktop")]
    {
        if card.has_art {
            format!("/card-cache/image_code_{}.png", card.card_id)
        } else {
            PLAYER_BACK.to_string()
        }
    }
    #[cfg(not(feature = "desktop"))]
    if card.has_art {
        format!("{ASSET_DIRECTORY}/card_art/image_code_{}.png", card.card_id)
    } else {
        format!("{ASSET_DIRECTORY}/player_back.jpg")
    }
}

fn sanitize_card_text(text: &str) -> String {
    text.replace("[attack]", "⚔")
        .replace("[defense]", "🛡")
        .replace("[willpower]", "◈")
        .replace("[threat]", "◆")
        .replace("<cite>", "<em>")
        .replace("</cite>", "</em>")
}
