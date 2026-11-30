//! Platform-neutral operations used by the shared Dioxus UI.
//!
//! Web builds forward these calls to Dioxus server functions. Desktop builds
//! execute the same operations locally without an HTTP server.

#[cfg(not(feature = "desktop"))]
use crate::domain::{ApplicationData, CardPoolFile, DecksFile};
#[cfg(not(feature = "desktop"))]
use crate::server;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AssetCardStatus {
    pub card_id: String,
    pub name: String,
    pub pack_name: String,
    pub image_available: bool,
    pub fetchable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AssetCacheStatus {
    pub cache_directory: String,
    pub database_present: bool,
    pub cards: Vec<AssetCardStatus>,
    pub available_count: usize,
    pub missing_count: usize,
    pub no_source_count: usize,
}

pub(crate) const MIN_GALLERY_CARD_WIDTH: u16 = 110;
pub(crate) const MAX_GALLERY_CARD_WIDTH: u16 = 280;
pub(crate) const DEFAULT_GALLERY_CARD_WIDTH: u16 = 150;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct UiPreferences {
    pub version: u8,
    pub gallery_card_width: u16,
    pub stack_navigator_collapsed: bool,
    pub card_pool_export_directory: String,
    pub decks_export_directory: String,
    pub deck_quick_save_filename: String,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            version: 2,
            gallery_card_width: DEFAULT_GALLERY_CARD_WIDTH,
            stack_navigator_collapsed: false,
            card_pool_export_directory: String::new(),
            decks_export_directory: String::new(),
            deck_quick_save_filename: String::new(),
        }
    }
}

impl UiPreferences {
    pub(crate) fn normalized(&self) -> Self {
        let mut normalized = self.clone();
        normalized.version = 2;
        normalized.gallery_card_width = normalized
            .gallery_card_width
            .clamp(MIN_GALLERY_CARD_WIDTH, MAX_GALLERY_CARD_WIDTH);
        normalized
    }
}

#[cfg(feature = "desktop")]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ArtworkFetchStatus {
    pub running: bool,
    pub cancel_requested: bool,
    pub completed: usize,
    pub total: usize,
    pub failures: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileTarget {
    pub directory: String,
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SaveFileOutcome {
    Saved { path: String },
    AlreadyExists { path: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ExportFormat {
    Json,
    StandardMarkdown,
    PlainText,
}

impl ExportFormat {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::StandardMarkdown => "md",
            Self::PlainText => "txt",
        }
    }

    pub(crate) fn apply_extension(self, filename: &str) -> String {
        let lower = filename.to_ascii_lowercase();
        let stem = [".json", ".md", ".txt"]
            .into_iter()
            .find(|suffix| lower.ends_with(suffix))
            .map(|suffix| &filename[..filename.len() - suffix.len()])
            .unwrap_or(filename);
        format!("{stem}.{}", self.extension())
    }
}

#[cfg(not(feature = "desktop"))]
pub(crate) type ServiceResult<T> = Result<T, String>;

#[cfg(feature = "desktop")]
pub(crate) use crate::desktop_backend::{
    artwork_fetch_status, asset_cache_status, cancel_artwork_fetch, delete_card_art,
    fetch_card_database, load_application, load_ui_preferences, open_asset_cache_directory,
    pick_and_load_card_pool, pick_and_load_decks, pick_directory, prepare_save_target,
    purge_asset_cache, save_card_pool_file, save_decks_file, save_text_export, save_ui_preferences,
    start_artwork_fetch,
};

#[cfg(not(feature = "desktop"))]
pub(crate) async fn load_application() -> ServiceResult<ApplicationData> {
    server::load_application()
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn load_ui_preferences() -> ServiceResult<UiPreferences> {
    server::load_ui_preferences()
        .await
        .map(|preferences| preferences.normalized())
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn save_ui_preferences(preferences: UiPreferences) -> ServiceResult<()> {
    server::save_ui_preferences(preferences.normalized())
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn prepare_save_target(
    base_filename: String,
    uniquify: bool,
    format: ExportFormat,
    preferred_directory: String,
) -> ServiceResult<FileTarget> {
    server::prepare_save_target(base_filename, uniquify, format, preferred_directory)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn pick_directory(
    current_directory: String,
    base_filename: String,
    uniquify: bool,
    format: ExportFormat,
) -> ServiceResult<Option<FileTarget>> {
    server::pick_directory(current_directory, base_filename, uniquify, format)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn save_text_export(
    target: FileTarget,
    contents: String,
    format: ExportFormat,
    overwrite: bool,
) -> ServiceResult<SaveFileOutcome> {
    server::save_text_export(target, contents, format, overwrite)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn save_card_pool_file(
    target: FileTarget,
    file: CardPoolFile,
    overwrite: bool,
) -> ServiceResult<SaveFileOutcome> {
    server::save_card_pool_file(target, file, overwrite)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn save_decks_file(
    target: FileTarget,
    file: DecksFile,
    overwrite: bool,
) -> ServiceResult<SaveFileOutcome> {
    server::save_decks_file(target, file, overwrite)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn pick_and_load_card_pool() -> ServiceResult<Option<CardPoolFile>> {
    server::pick_and_load_card_pool()
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn pick_and_load_decks() -> ServiceResult<Option<DecksFile>> {
    server::pick_and_load_decks()
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn asset_cache_status() -> ServiceResult<AssetCacheStatus> {
    server::asset_cache_status()
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn fetch_card_database() -> ServiceResult<String> {
    server::fetch_card_database()
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn fetch_card_art(card_id: String) -> ServiceResult<bool> {
    server::fetch_card_art(card_id)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn delete_card_art(card_id: String) -> ServiceResult<bool> {
    server::delete_card_art(card_id)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn purge_asset_cache() -> ServiceResult<String> {
    Err("Purging the complete cache is available only in desktop mode".to_string())
}

#[cfg(not(feature = "desktop"))]
pub(crate) async fn open_asset_cache_directory() -> ServiceResult<String> {
    Err("Opening the cache directory is available only in desktop mode".to_string())
}

#[cfg(feature = "desktop")]
pub(crate) fn use_runtime_asset_handler() {
    use dioxus::desktop::wry::http::{Response, StatusCode};

    // Cache images stay outside the bundle, so expose only validated card-art requests.
    dioxus::desktop::use_asset_handler("card-cache", move |request, responder| {
        let response = request
            .uri()
            .path()
            .strip_prefix("/card-cache/image_code_")
            .and_then(|path| path.strip_suffix(".png"))
            .ok_or_else(|| "Invalid artwork path".to_string())
            .and_then(crate::desktop_backend::read_card_art)
            .and_then(|bytes| {
                let content_type = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                    "image/png"
                } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
                    "image/jpeg"
                } else {
                    "application/octet-stream"
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", content_type)
                    .body(bytes)
                    .map_err(|error| error.to_string())
            })
            .unwrap_or_else(|message| {
                Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .header("content-type", "text/plain; charset=utf-8")
                    .body(message.into_bytes())
                    .expect("static error response is valid")
            });
        responder.respond(response);
    });
}

#[cfg(not(feature = "desktop"))]
pub(crate) fn use_runtime_asset_handler() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_width_preferences_are_clamped_to_a_usable_range() {
        let too_small = UiPreferences {
            gallery_card_width: 1,
            ..UiPreferences::default()
        };
        let too_large = UiPreferences {
            gallery_card_width: u16::MAX,
            ..UiPreferences::default()
        };

        assert_eq!(
            too_small.normalized().gallery_card_width,
            MIN_GALLERY_CARD_WIDTH
        );
        assert_eq!(
            too_large.normalized().gallery_card_width,
            MAX_GALLERY_CARD_WIDTH
        );
    }

    #[test]
    fn older_preferences_default_the_quick_save_filename() {
        let preferences: UiPreferences = serde_json::from_str(
            r#"{"version":2,"gallery_card_width":150,"stack_navigator_collapsed":false}"#,
        )
        .expect("older preferences remain readable");

        assert!(preferences.deck_quick_save_filename.is_empty());
    }
}
