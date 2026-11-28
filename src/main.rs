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

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/main.css");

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
        .with_maximized(false);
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
                button { class: "button ghost cache_button", onclick: move |_| show_asset_manager.set(true), "Asset Cache Manager" }
                button { class: "avatar", title: "Local user", "JM" }
            }
        }
        Outlet::<Route> {}
        if show_asset_manager() {
            AssetCacheManager { on_close: move |_| show_asset_manager.set(false) }
        }
    }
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
