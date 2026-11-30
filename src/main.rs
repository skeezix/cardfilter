//! Application startup, platform window setup, and top-level dialogs.

mod asset_manager;
#[cfg(feature = "desktop")]
mod desktop_backend;
mod domain;
mod persistence_ui;
#[cfg(any(feature = "web", feature = "server"))]
mod server;
mod services;
mod transfer_ui;
mod ui;
mod workbench;
mod workbench_ops;

use crate::asset_manager::AssetCacheManager;
use crate::services::{load_application, load_ui_preferences, UiPreferences};
use crate::workbench::Workbench;
use dioxus::prelude::*;
use pulldown_cmark::{html, Options, Parser};

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/main.css");
const README_TEXT: &str = include_str!("../README.md");
const BUILD_DATE: &str = match option_env!("CARDFILTER_BUILD_DATE") {
    Some(date) => date,
    None => "development build",
};

#[derive(Debug, Clone, Routable, PartialEq)]
enum Route {
    #[layout(AppShell)]
    #[route("/")]
    Home {},
}

fn main() {
    #[cfg(feature = "desktop")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--purge-desktop-cache"))
    {
        match desktop_backend::purge_asset_cache_now() {
            Ok(message) => {
                println!("{message}");
                return;
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
    }
    #[cfg(feature = "desktop")]
    launch_desktop();
    #[cfg(not(feature = "desktop"))]
    dioxus::launch(App);
}

#[cfg(feature = "desktop")]
fn launch_desktop() {
    use dioxus::desktop::tao::dpi;

    let window_builder = dioxus::desktop::WindowBuilder::new()
        .with_title("Cardfilter — LOTR LCG workbench")
        .with_maximized(false)
        .with_window_icon(
            dioxus::desktop::icon_from_memory(include_bytes!("../assets/icon.png")).ok(),
        );
    // Tao uses logical units on macOS but physical monitor units on Linux and Windows.
    #[cfg(target_os = "macos")]
    let window = window_builder.with_inner_size(dpi::LogicalSize::new(1280, 800));
    #[cfg(not(target_os = "macos"))]
    let window = window_builder.with_inner_size(dpi::PhysicalSize::new(1280, 800));
    let config = dioxus::desktop::Config::new()
        .with_menu(None)
        .with_window(window)
        .with_on_window(move |window, _| {
            if let Some(monitor) = window
                .current_monitor()
                .or_else(|| window.primary_monitor())
            {
                #[cfg(target_os = "macos")]
                let monitor_size = monitor.size().to_logical::<u32>(window.scale_factor());
                #[cfg(not(target_os = "macos"))]
                let monitor_size = monitor.size();
                let width = (monitor_size.width * 85 / 100).max(800);
                let height = (monitor_size.height * 85 / 100).max(600);
                #[cfg(target_os = "macos")]
                window.set_inner_size(dpi::LogicalSize::new(width, height));
                #[cfg(not(target_os = "macos"))]
                window.set_inner_size(dpi::PhysicalSize::new(width, height));

                #[cfg(target_os = "macos")]
                let monitor_position = monitor.position().to_logical::<i32>(window.scale_factor());
                #[cfg(not(target_os = "macos"))]
                let monitor_position = monitor.position();
                let x = monitor_position.x + (monitor_size.width - width) as i32 / 2;
                let y = monitor_position.y + (monitor_size.height - height) as i32 / 2;
                #[cfg(target_os = "macos")]
                window.set_outer_position(dpi::LogicalPosition::new(x, y));
                #[cfg(not(target_os = "macos"))]
                window.set_outer_position(dpi::PhysicalPosition::new(x, y));
            }
        });
    #[cfg(target_os = "linux")]
    let config = {
        use dioxus::desktop::tao::platform::unix::EventLoopBuilderExtUnix;

        // Wayland associates the taskbar icon with the desktop-file application ID.
        let mut event_loop = dioxus::desktop::tao::event_loop::EventLoopBuilder::with_user_event();
        event_loop.with_app_id("ca.codejedi.cardfilter");
        config.with_event_loop(event_loop.build())
    };
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Title { "Cardfilter — LOTR LCG workbench" }
        Router::<Route> {}
    }
}

#[component]
fn AppShell() -> Element {
    crate::services::use_runtime_asset_handler();
    let mut show_asset_manager = use_signal(|| false);
    let mut show_about = use_signal(|| false);
    let mut show_keys = use_signal(|| false);
    let mut show_readme = use_signal(|| false);
    use_effect(|| {
        // A document-level handler keeps shortcuts identical in desktop and web builds.
        let _ = document::eval(
            r#"
            if (window.__cardfilterKeyHandler) {
                document.removeEventListener('keydown', window.__cardfilterKeyHandler);
            }
            window.__cardfilterKeyHandler = (event) => {
                if (event.defaultPrevented || event.isComposing) return;
                const target = event.target;
                const editing = target instanceof HTMLInputElement
                    || target instanceof HTMLTextAreaElement
                    || target instanceof HTMLSelectElement
                    || target?.isContentEditable;
                const modals = document.querySelectorAll('.modal_backdrop');
                const activeModal = modals.length ? modals[modals.length - 1] : null;

                if (event.key === 'Escape' && activeModal) {
                    const cancel = activeModal.querySelector('.modal_cancel');
                    if (cancel && !cancel.disabled) {
                        event.preventDefault();
                        cancel.click();
                    }
                    return;
                }

                if (event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey
                    && event.code === 'Space' && !editing && !activeModal) {
                    const toggle = document.querySelector('.stack_navigator_toggle');
                    if (toggle) {
                        event.preventDefault();
                        toggle.click();
                    }
                    return;
                }

                const isMac = /Mac|iPhone|iPad|iPod/.test(navigator.platform);
                const findModifier = isMac ? event.metaKey : event.ctrlKey;
                const findKey = event.key.toLowerCase() === 'f'
                    || (!isMac && event.ctrlKey && event.key.toLowerCase() === 'g');
                if (findModifier && !event.altKey && !event.shiftKey && findKey) {
                    const root = activeModal || document.querySelector('#workspace');
                    const focusFilter = () => {
                        const input = root?.querySelector('.card_text_filter');
                        if (input) {
                            input.focus();
                            input.select();
                            return true;
                        }
                        return false;
                    };

                    if (focusFilter()) {
                        event.preventDefault();
                        return;
                    }
                    if (!activeModal) {
                        const toggle = root?.querySelector('.filter_toggle');
                        if (toggle) {
                            event.preventDefault();
                            toggle.click();
                            requestAnimationFrame(() => requestAnimationFrame(focusFilter));
                            return;
                        }
                    }
                }

                const saveModifier = isMac ? event.metaKey : event.ctrlKey;
                if (saveModifier && !event.altKey && !event.shiftKey
                    && event.key.toLowerCase() === 's' && !activeModal) {
                    const save = document.querySelector('#deck_quick_save');
                    if (save) {
                        event.preventDefault();
                        save.click();
                    }
                }
            };
            document.addEventListener('keydown', window.__cardfilterKeyHandler);
            "#,
        );
    });
    rsx! {
        header { class: "app_header",
            Link { to: Route::Home {}, class: "brand",
                span { class: "brand_mark", "CF" }
                span {
                    strong { "Cardfilter" }
                    small { "LOTR LCG workbench" }
                }
            }
            div { class: "header_meta",
                span { class: "local_badge", "Local development" }
                button { class: "button ghost", onclick: move |_| show_about.set(true), "About" }
                button { class: "button ghost cache_button", onclick: move |_| show_asset_manager.set(true), "Asset Cache Manager" }
                button { class: "avatar", title: "Local user", "CJ" }
            }
        }
        Outlet::<Route> {}
        if show_about() {
            div { class: "modal_backdrop", role: "presentation",
                section { class: "about_modal", role: "dialog", aria_modal: "true", aria_labelledby: "about_title",
                    header { class: "modal_header",
                        div {
                            p { class: "eyebrow", "Application information" }
                            h2 { id: "about_title", "Cardfilter by Codejedi" }
                        }
                        button { class: "icon_button modal_cancel", aria_label: "Close", onclick: move |_| show_about.set(false), "×" }
                    }
                    dl { class: "about_details",
                        div { dt { "Application" } dd { "Cardfilter" } }
                        div { dt { "Build date" } dd { "{BUILD_DATE}" } }
                    }
                    div { class: "modal_actions",
                        button { class: "button ghost", onclick: move |_| show_keys.set(true), "Keys" }
                        button { class: "button ghost", onclick: move |_| show_readme.set(true), "README" }
                        button { class: "button primary", onclick: move |_| show_about.set(false), "Close" }
                    }
                }
            }
        }
        if show_keys() {
            KeyboardShortcutsModal { on_close: move |_| show_keys.set(false) }
        }
        if show_readme() {
            ReadmeModal { on_close: move |_| show_readme.set(false) }
        }
        if show_asset_manager() {
            AssetCacheManager { on_close: move |_| show_asset_manager.set(false) }
        }
    }
}

#[component]
fn KeyboardShortcutsModal(on_close: EventHandler<MouseEvent>) -> Element {
    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "reference_modal keys_modal", role: "dialog", aria_modal: "true", aria_labelledby: "keys_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", "Keyboard reference" }
                        h2 { id: "keys_title", "Keys" }
                    }
                    button { class: "icon_button modal_cancel", aria_label: "Close", onclick: move |event| on_close.call(event), "×" }
                }
                dl { class: "shortcut_list",
                    div {
                        dt { kbd { "Escape" } }
                        dd { "Close the active dialog when it is safe to cancel." }
                    }
                    div {
                        dt { kbd { "Ctrl" } " + " kbd { "Space" } }
                        dd { "Show or hide the floating stack navigator. This is ignored while typing in a form control." }
                    }
                    div {
                        dt { kbd { "Ctrl" } " + " kbd { "F" } }
                        dd { "Focus and select the current stack's text filter on Windows and Linux. Ctrl+G is also accepted as an alias." }
                    }
                    div {
                        dt { kbd { "Command" } " + " kbd { "F" } }
                        dd { "Focus and select the current stack's text filter on macOS." }
                    }
                    div {
                        dt { kbd { "Ctrl" } " + " kbd { "S" } }
                        dd { "Save decks on Windows and Linux." }
                    }
                    div {
                        dt { kbd { "Command" } " + " kbd { "S" } }
                        dd { "Save decks on macOS." }
                    }
                    div {
                        dt { kbd { "Tab" } " / " kbd { "Shift" } " + " kbd { "Tab" } }
                        dd { "Move forward or backward through buttons and form controls using the normal platform focus order." }
                    }
                }
                p { class: "shortcut_note",
                    "The save shortcut opens the save dialog until a customized JSON deck filename has been saved successfully. It then saves directly to that file."
                }
                div { class: "modal_actions",
                    button { class: "button primary", onclick: move |event| on_close.call(event), "Close" }
                }
            }
        }
    }
}

#[component]
fn ReadmeModal(on_close: EventHandler<MouseEvent>) -> Element {
    let readme_html = render_markdown(README_TEXT);
    rsx! {
        div { class: "modal_backdrop", role: "presentation",
            section { class: "reference_modal readme_modal", role: "dialog", aria_modal: "true", aria_labelledby: "readme_title",
                header { class: "modal_header",
                    div {
                        p { class: "eyebrow", "Bundled documentation" }
                        h2 { id: "readme_title", "README" }
                    }
                    button { class: "icon_button modal_cancel", aria_label: "Close", onclick: move |event| on_close.call(event), "×" }
                }
                article { class: "readme_content", dangerous_inner_html: readme_html }
                div { class: "modal_actions",
                    button { class: "button primary", onclick: move |event| on_close.call(event), "Close" }
                }
            }
        }
    }
}

fn render_markdown(markdown: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);

    let parser = Parser::new_ext(markdown, options);
    let mut rendered = String::new();
    html::push_html(&mut rendered, parser);
    rendered
}

#[component]
fn Home() -> Element {
    let mut application = use_resource(load_application);
    let mut preferences = use_resource(load_ui_preferences);
    match (application(), preferences()) {
        (Some(Ok(data)), Some(Ok(preferences))) => {
            rsx! { Workbench { initial_data: data, initial_preferences: preferences } }
        }
        (Some(Ok(data)), Some(Err(_))) => {
            rsx! { Workbench { initial_data: data, initial_preferences: UiPreferences::default() } }
        }
        (Some(Err(error)), _) => rsx! {
            main { class: "state_page",
                h1 { "The workbench could not be loaded" }
                p { "{error}" }
                button { onclick: move |_| { application.restart(); preferences.restart(); }, "Try again" }
            }
        },
        _ => rsx! {
            main { class: "state_page loading",
                div { class: "loading_ring" }
                h1 { "Laying out the cards…" }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::render_markdown;

    #[test]
    fn readme_markdown_renders_headings_and_emphasis() {
        let rendered = render_markdown("# Cardfilter\n\nA **useful** tool.");

        assert!(rendered.contains("<h1>Cardfilter</h1>"));
        assert!(rendered.contains("<strong>useful</strong>"));
    }
}
