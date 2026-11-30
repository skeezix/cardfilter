//! Cache inspection, repair, and download controls.

#[cfg(not(feature = "desktop"))]
use crate::services::fetch_card_art;
#[cfg(feature = "desktop")]
use crate::services::{artwork_fetch_status, cancel_artwork_fetch, start_artwork_fetch};
use crate::services::{
    asset_cache_status, delete_card_art, fetch_card_database, open_asset_cache_directory,
    purge_asset_cache, AssetCardStatus,
};
use dioxus::prelude::*;

#[component]
pub(crate) fn AssetCacheManager(on_close: EventHandler<MouseEvent>) -> Element {
    let mut cache = use_resource(asset_cache_status);
    let mut query = use_signal(String::new);
    let mut fetching = use_signal(|| false);
    let mut stop_requested = use_signal(|| false);
    let mut completed = use_signal(|| 0usize);
    let mut fetch_total = use_signal(|| 0usize);
    let mut failures = use_signal(|| 0usize);
    let mut message = use_signal(String::new);
    let mut confirm_purge = use_signal(|| false);
    let mut purging = use_signal(|| false);

    #[cfg(feature = "desktop")]
    let _artwork_progress = use_future(move || async move {
        // Native downloads outlive this modal, so reconnect to their process-wide status.
        loop {
            if let Ok(status) = artwork_fetch_status().await {
                let was_fetching = fetching();
                let had_status = fetch_total() > 0;
                fetching.set(status.running);
                stop_requested.set(status.cancel_requested);
                completed.set(status.completed);
                fetch_total.set(status.total);
                failures.set(status.failures);

                if !status.running && status.total > 0 && (was_fetching || !had_status) {
                    message.set(if status.cancel_requested {
                        format!(
                            "Cancelled after {} attempts; {} failed.",
                            status.completed, status.failures
                        )
                    } else {
                        format!(
                            "Artwork pass finished; {} requests failed and may be retried.",
                            status.failures
                        )
                    });
                    cache.restart();
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
    });

    let snapshot = cache().and_then(Result::ok);
    let cards: Vec<AssetCardStatus> = snapshot
        .as_ref()
        .map(|status| {
            let needle = query().trim().to_lowercase();
            status
                .cards
                .iter()
                .filter(|card| {
                    needle.is_empty()
                        || card.name.to_lowercase().contains(&needle)
                        || card.pack_name.to_lowercase().contains(&needle)
                        || card.card_id.to_lowercase().contains(&needle)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let percent = if fetch_total() == 0 {
        0
    } else {
        completed() * 100 / fetch_total()
    };

    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "asset_modal", role: "dialog", aria_modal: "true", aria_labelledby: "asset_manager_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", "Local-first data" }
                        h2 { id: "asset_manager_title", "Asset Cache Manager" }
                    }
                    button { class: "icon_button modal_cancel", aria_label: "Close", disabled: purging(), onclick: move |event| on_close.call(event), "×" }
                }
                p { class: "asset_intro",
                    "Cardfilter always reads cards and artwork from this local cache. RingsDB is contacted only when you explicitly request a missing database or missing artwork."
                }

                match snapshot {
                    None => rsx! { div { class: "asset_loading", "Inspecting the local cache…" } },
                    Some(status) => rsx! {
                      div { class: "asset_body",
                        div { class: "asset_location",
                            strong { "Cache directory" }
                            code { title: "{status.cache_directory}", "{status.cache_directory}" }
                            if cfg!(feature = "desktop") {
                                button {
                                    class: "button ghost",
                                    disabled: fetching() || purging(),
                                    onclick: move |_| {
                                        spawn(async move {
                                            match open_asset_cache_directory().await {
                                                Ok(result) => message.set(result),
                                                Err(error) => message.set(format!("Could not open cache folder: {error}")),
                                            }
                                        });
                                    },
                                    "Open folder"
                                }
                            }
                        }
                        section { class: "asset_summary",
                            div { class: if status.database_present { "asset_stat good" } else { "asset_stat missing" },
                                strong { if status.database_present { "Ready" } else { "Missing" } }
                                span { "Card database" }
                            }
                            div { class: "asset_stat good",
                                strong { "{status.available_count}" }
                                span { "Artwork cached" }
                            }
                            div { class: if status.missing_count == 0 { "asset_stat good" } else { "asset_stat missing" },
                                strong { "{status.missing_count}" }
                                span { "Artwork missing" }
                            }
                            div { class: "asset_stat neutral",
                                strong { "{status.no_source_count}" }
                                span { "No RingsDB image" }
                            }
                        }

                        div { class: "asset_commands",
                            div {
                                strong { "Card database" }
                                span { "Equivalent to: curl -L -o cards_all.json ringsdb.com/api/public/cards" }
                            }
                            button {
                                class: "button ghost",
                                disabled: fetching() || purging(),
                                onclick: move |_| {
                                    message.set("Downloading the card database…".to_string());
                                    spawn(async move {
                                        match fetch_card_database().await {
                                            Ok(result) => message.set(result),
                                            Err(error) => message.set(format!("Database download failed: {error}")),
                                        }
                                        cache.restart();
                                    });
                                },
                                if status.database_present { "Refresh database" } else { "Fetch database" }
                            }
                        }

                        div { class: "asset_commands",
                            div {
                                strong { "Missing artwork" }
                                span { "Downloads sequentially from RingsDB; individual failures are skipped and can be retried later." }
                            }
                            if fetching() {
                                span { class: "cache_status available", "Downloading in background" }
                            } else {
                                button {
                                    class: "button primary",
                                    disabled: status.missing_count == 0 || purging(),
                                    onclick: {
                                        let missing_ids: Vec<String> = status.cards.iter()
                                            .filter(|card| card.fetchable && !card.image_available)
                                            .map(|card| card.card_id.clone())
                                            .collect();
                                        move |_| {
                                            fetching.set(true);
                                            stop_requested.set(false);
                                            completed.set(0);
                                            failures.set(0);
                                            fetch_total.set(missing_ids.len());
                                            message.set("Fetching missing artwork…".to_string());
                                            let ids = missing_ids.clone();
                                            #[cfg(feature = "desktop")]
                                            spawn(async move {
                                                // A native worker keeps downloading when the WebView is hidden.
                                                match start_artwork_fetch(ids).await {
                                                    Ok(status) => {
                                                        fetching.set(status.running);
                                                        completed.set(status.completed);
                                                        fetch_total.set(status.total);
                                                        failures.set(status.failures);
                                                    }
                                                    Err(error) => {
                                                        fetching.set(false);
                                                        message.set(format!("Could not start artwork download: {error}"));
                                                    }
                                                }
                                            });
                                            #[cfg(not(feature = "desktop"))]
                                            spawn(async move {
                                                for card_id in ids {
                                                    if stop_requested() {
                                                        break;
                                                    }
                                                    if fetch_card_art(card_id).await.is_err() {
                                                        failures += 1;
                                                    }
                                                    completed += 1;
                                                }
                                                let stopped = stop_requested();
                                                fetching.set(false);
                                                message.set(if stopped {
                                                    format!("Cancelled after {} attempts; {} failed.", completed(), failures())
                                                } else {
                                                    format!("Artwork pass finished; {} requests failed and may be retried.", failures())
                                                });
                                                cache.restart();
                                            });
                                        }
                                    },
                                    "Fetch missing artwork"
                                }
                            }
                        }

                        if cfg!(feature = "desktop") {
                            div { class: "asset_commands destructive_command",
                                div {
                                    strong { "Purge desktop cache" }
                                    span { "Deletes the local card database and every cached artwork file. Saved card pools and decks are not affected." }
                                }
                                button {
                                    class: "button danger",
                                    disabled: fetching() || purging(),
                                    onclick: move |_| confirm_purge.set(true),
                                    "Purge cache"
                                }
                            }
                        }

                        if confirm_purge() {
                            div { class: "purge_confirmation", role: "alertdialog", aria_labelledby: "purge_cache_title",
                                div {
                                    strong { id: "purge_cache_title", "Delete the complete desktop asset cache?" }
                                    span { "This removes the card database and all downloaded artwork. It cannot be undone. Your saved card pools and decks remain untouched." }
                                }
                                div { class: "modal_actions",
                                    button {
                                        class: "button ghost",
                                        disabled: purging(),
                                        onclick: move |_| confirm_purge.set(false),
                                        "Cancel"
                                    }
                                    button {
                                        class: "button danger",
                                        disabled: purging(),
                                        onclick: move |_| {
                                            purging.set(true);
                                            message.set("Purging the desktop asset cache…".to_string());
                                            spawn(async move {
                                                match purge_asset_cache().await {
                                                    Ok(result) => message.set(result),
                                                    Err(error) => message.set(format!("Could not purge cache: {error}")),
                                                }
                                                purging.set(false);
                                                confirm_purge.set(false);
                                                cache.restart();
                                            });
                                        },
                                        if purging() { "Purging…" } else { "Purge cache permanently" }
                                    }
                                }
                            }
                        }

                        if fetching() || fetch_total() > 0 {
                            div { class: "asset_progress",
                                progress { max: fetch_total(), value: completed() }
                                span { "{completed()} / {fetch_total()} · {percent}%" }
                                if fetching() {
                                    button {
                                        class: "button danger compact",
                                        disabled: stop_requested(),
                                        onclick: move |_| {
                                            stop_requested.set(true);
                                            #[cfg(feature = "desktop")]
                                            spawn(async move {
                                                if let Err(error) = cancel_artwork_fetch().await {
                                                    stop_requested.set(false);
                                                    message.set(format!("Could not cancel artwork download: {error}"));
                                                }
                                            });
                                        },
                                        if stop_requested() { "Cancelling…" } else { "Cancel" }
                                    }
                                }
                            }
                        }
                        if !message().is_empty() {
                            p { class: "asset_message", "{message}" }
                        }

                        div { class: "asset_table_toolbar",
                            label {
                                span { "Filter cards" }
                                input {
                                    r#type: "search",
                                    placeholder: "Name, pack, or card ID…",
                                    value: query,
                                    oninput: move |event| query.set(event.value()),
                                }
                            }
                            span { "Showing {cards.len()} of {status.cards.len()} cards" }
                        }
                        div { class: "asset_table_wrap",
                            table { class: "asset_table",
                                thead { tr { th { "Card" } th { "Pack" } th { "Status" } th { "" } } }
                                tbody {
                                    for card in cards {
                                        tr { key: "{card.card_id}",
                                            td { strong { "{card.name}" } small { "{card.card_id}" } }
                                            td { "{card.pack_name}" }
                                            td {
                                                if card.image_available {
                                                    span { class: "cache_status available", "Cached" }
                                                } else if card.fetchable {
                                                    span { class: "cache_status missing", "Missing" }
                                                } else {
                                                    span { class: "cache_status unavailable", "No image source" }
                                                }
                                            }
                                            td {
                                                button {
                                                    class: "trash_button",
                                                    disabled: !card.image_available || fetching() || purging(),
                                                    aria_label: "Delete cached artwork for {card.name}",
                                                    title: "Delete cached artwork",
                                                    onclick: {
                                                        let card_id = card.card_id.clone();
                                                        let card_name = card.name.clone();
                                                        move |_| {
                                                            let id = card_id.clone();
                                                            let name = card_name.clone();
                                                            spawn(async move {
                                                                match delete_card_art(id).await {
                                                                    Ok(true) => message.set(format!("Deleted cached artwork for {name}.")),
                                                                    Ok(false) => message.set(format!("No cached artwork existed for {name}.")),
                                                                    Err(error) => message.set(format!("Could not delete artwork: {error}")),
                                                                }
                                                                cache.restart();
                                                            });
                                                        }
                                                    },
                                                    "⌫"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                      }
                    },
                }

                footer { class: "modal_footer",
                    span { "Restart or reload the workbench after cache changes so its card gallery is recalculated." }
                    button { class: "button ghost", disabled: purging(), onclick: move |event| on_close.call(event), "Close" }
                }
            }
        }
    }
}
