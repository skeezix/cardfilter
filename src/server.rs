//! Server-function backend for local web mode.

use crate::domain::{ApplicationData, CardPoolFile, DecksFile};
#[cfg(feature = "server")]
use crate::domain::{CardDefinition, PackDefinition, Workspace};
#[cfg(feature = "server")]
use crate::services::AssetCardStatus;
use crate::services::{AssetCacheStatus, ExportFormat, FileTarget, SaveFileOutcome, UiPreferences};
use dioxus::prelude::*;
#[cfg(feature = "server")]
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
#[derive(Debug, Deserialize)]
struct RawCard {
    code: String,
    name: String,
    type_code: String,
    sphere_code: Option<String>,
    cost: Option<serde_json::Value>,
    traits: Option<String>,
    text: Option<String>,
    pack_name: String,
    pack_code: String,
    quantity: Option<u16>,
    imagesrc: Option<String>,
}

#[cfg(feature = "server")]
#[derive(Debug, Deserialize)]
struct RawPack {
    code: String,
    name: String,
    cycle_position: u16,
    available: String,
}

#[get("/api/application")]
pub async fn load_application() -> Result<ApplicationData, ServerFnError> {
    let raw_packs: Vec<RawPack> =
        serde_json::from_str(include_str!("../assets/data/packs_all.json")).map_err(|error| {
            ServerFnError::new(format!("Could not parse bundled packs: {error}"))
        })?;
    let mut packs: Vec<PackDefinition> = raw_packs
        .into_iter()
        .map(|pack| PackDefinition {
            pack_code: pack.code,
            name: pack.name,
            release_group: release_group(pack.cycle_position).to_string(),
            release_date: pack.available,
        })
        .collect();
    packs.sort_by(|left, right| left.release_date.cmp(&right.release_date));
    let pack_groups: std::collections::BTreeMap<String, String> = packs
        .iter()
        .map(|pack| (pack.pack_code.clone(), pack.release_group.clone()))
        .collect();

    let raw_cards: Vec<RawCard> = read_card_database()?;
    let mut catalog: Vec<CardDefinition> = raw_cards
        .into_iter()
        .map(|card| {
            let has_art = art_path(&card.code).is_file();
            CardDefinition {
                has_art,
                card_id: card.code,
                name: card.name,
                card_type: card.type_code,
                sphere: card.sphere_code.unwrap_or_else(|| "neutral".to_string()),
                cost: card.cost.map(|cost| match cost {
                    serde_json::Value::String(value) => value,
                    other => other.to_string(),
                }),
                traits: card.traits.unwrap_or_default(),
                text: card.text.unwrap_or_default(),
                pack_name: card.pack_name,
                release_group: pack_groups
                    .get(&card.pack_code)
                    .cloned()
                    .unwrap_or_default(),
                pack_code: card.pack_code,
                quantity: card.quantity.unwrap_or(1),
            }
        })
        .collect();
    catalog.sort_by(|left, right| left.name.cmp(&right.name));

    let workspace = Workspace::demo(&catalog);
    Ok(ApplicationData {
        catalog,
        packs,
        workspace,
    })
}

#[post("/api/files/prepare-save")]
pub async fn prepare_save_target(
    base_filename: String,
    uniquify: bool,
    format: ExportFormat,
    preferred_directory: String,
) -> Result<FileTarget, ServerFnError> {
    let preferred_directory = std::path::PathBuf::from(preferred_directory);
    let directory = if preferred_directory.is_dir() {
        preferred_directory
    } else {
        default_export_directory()?
    };
    let filename = available_filename(&directory, &base_filename, uniquify, format)?;
    Ok(FileTarget {
        directory: directory.display().to_string(),
        filename,
    })
}

#[post("/api/files/pick-directory")]
pub async fn pick_directory(
    current_directory: String,
    base_filename: String,
    uniquify: bool,
    format: ExportFormat,
) -> Result<Option<FileTarget>, ServerFnError> {
    let starting_directory = if current_directory.is_empty() {
        default_export_directory()?
    } else {
        std::path::PathBuf::from(current_directory)
    };
    let Some(directory) = native_pick_folder(&starting_directory).await? else {
        return Ok(None);
    };
    let filename = available_filename(&directory, &base_filename, uniquify, format)?;
    Ok(Some(FileTarget {
        directory: directory.display().to_string(),
        filename,
    }))
}

#[post("/api/files/save-card-pool")]
pub async fn save_card_pool_file(
    target: FileTarget,
    file: CardPoolFile,
    overwrite: bool,
) -> Result<SaveFileOutcome, ServerFnError> {
    if file.format != "cardfilter-card-pool"
        || file.version != 1
        || file.card_pool.role != crate::domain::StackRole::CardPool
    {
        return Err(ServerFnError::new("Invalid Cardfilter card-pool document"));
    }
    save_json_file(target, &file, overwrite)
}

#[post("/api/files/save-decks")]
pub async fn save_decks_file(
    target: FileTarget,
    file: DecksFile,
    overwrite: bool,
) -> Result<SaveFileOutcome, ServerFnError> {
    if file.format != "cardfilter-decks"
        || file.version != 1
        || file.decks.iter().any(|stack| {
            !matches!(
                stack.role,
                crate::domain::StackRole::Deck | crate::domain::StackRole::Sideboard
            )
        })
    {
        return Err(ServerFnError::new("Invalid Cardfilter decks document"));
    }
    save_json_file(target, &file, overwrite)
}

#[post("/api/files/export-text")]
pub async fn save_text_export(
    target: FileTarget,
    contents: String,
    format: ExportFormat,
    overwrite: bool,
) -> Result<SaveFileOutcome, ServerFnError> {
    if format == ExportFormat::Json {
        return Err(ServerFnError::new(
            "JSON documents must use the structured save operation",
        ));
    }
    save_bytes_file(target, contents.as_bytes(), format, overwrite)
}

#[post("/api/files/load-card-pool")]
pub async fn pick_and_load_card_pool() -> Result<Option<CardPoolFile>, ServerFnError> {
    let starting_directory = default_export_directory()?;
    let Some(path) = native_pick_json_file(&starting_directory).await? else {
        return Ok(None);
    };
    let file: CardPoolFile = read_json_file(&path)?;
    if file.format != "cardfilter-card-pool"
        || file.version != 1
        || file.card_pool.role != crate::domain::StackRole::CardPool
    {
        return Err(ServerFnError::new(format!(
            "{} is not a Cardfilter card-pool file",
            path.display()
        )));
    }
    Ok(Some(file))
}

#[post("/api/files/load-decks")]
pub async fn pick_and_load_decks() -> Result<Option<DecksFile>, ServerFnError> {
    let starting_directory = default_export_directory()?;
    let Some(path) = native_pick_json_file(&starting_directory).await? else {
        return Ok(None);
    };
    let file: DecksFile = read_json_file(&path)?;
    if file.format != "cardfilter-decks"
        || file.version != 1
        || file.decks.is_empty()
        || file.decks.iter().any(|stack| {
            !matches!(
                stack.role,
                crate::domain::StackRole::Deck | crate::domain::StackRole::Sideboard
            )
        })
    {
        return Err(ServerFnError::new(format!(
            "{} is not a Cardfilter decks file",
            path.display()
        )));
    }
    Ok(Some(file))
}

#[get("/api/assets/status")]
pub async fn asset_cache_status() -> Result<AssetCacheStatus, ServerFnError> {
    let database_present = card_database_path().is_file();
    let mut cards: Vec<AssetCardStatus> = if database_present {
        read_card_database()?
            .into_iter()
            .map(|card| AssetCardStatus {
                image_available: art_path(&card.code).is_file(),
                fetchable: card
                    .imagesrc
                    .as_deref()
                    .is_some_and(|path| !path.is_empty()),
                card_id: card.code,
                name: card.name,
                pack_name: card.pack_name,
            })
            .collect()
    } else {
        Vec::new()
    };
    cards.sort_by(|left, right| left.name.cmp(&right.name));
    let available_count = cards.iter().filter(|card| card.image_available).count();
    let missing_count = cards
        .iter()
        .filter(|card| card.fetchable && !card.image_available)
        .count();
    let no_source_count = cards.iter().filter(|card| !card.fetchable).count();
    Ok(AssetCacheStatus {
        cache_directory: cache_root().display().to_string(),
        database_present,
        cards,
        available_count,
        missing_count,
        no_source_count,
    })
}

#[get("/api/preferences/ui")]
pub async fn load_ui_preferences() -> Result<UiPreferences, ServerFnError> {
    let path = ui_preferences_path();
    if !path.is_file() {
        let preferences = UiPreferences::default();
        write_ui_preferences(&path, &preferences)?;
        return Ok(preferences);
    }
    let bytes = std::fs::read(&path).map_err(|error| {
        ServerFnError::new(format!("Could not read {}: {error}", path.display()))
    })?;
    let preferences: UiPreferences = serde_json::from_slice(&bytes).map_err(|error| {
        ServerFnError::new(format!("Could not parse {}: {error}", path.display()))
    })?;
    let normalized = preferences.normalized();
    if normalized != preferences {
        write_ui_preferences(&path, &normalized)?;
    }
    Ok(normalized)
}

#[post("/api/preferences/ui")]
pub async fn save_ui_preferences(preferences: UiPreferences) -> Result<(), ServerFnError> {
    write_ui_preferences(&ui_preferences_path(), &preferences.normalized())
}

#[post("/api/assets/database/fetch")]
pub async fn fetch_card_database() -> Result<String, ServerFnError> {
    let response = reqwest::get("https://ringsdb.com/api/public/cards")
        .await
        .map_err(|error| ServerFnError::new(format!("Card database request failed: {error}")))?
        .error_for_status()
        .map_err(|error| ServerFnError::new(format!("RingsDB returned an error: {error}")))?;
    let bytes = response
        .bytes()
        .await
        .map_err(|error| ServerFnError::new(format!("Could not read card database: {error}")))?;
    serde_json::from_slice::<Vec<RawCard>>(&bytes).map_err(|error| {
        ServerFnError::new(format!("RingsDB returned invalid card JSON: {error}"))
    })?;
    write_atomically(&card_database_path(), &bytes)?;
    Ok("Downloaded the RingsDB card database".to_string())
}

#[post("/api/assets/art/fetch")]
pub async fn fetch_card_art(card_id: String) -> Result<bool, ServerFnError> {
    validate_card_id(&card_id)?;
    let card = read_card_database()?
        .into_iter()
        .find(|card| card.code == card_id)
        .ok_or_else(|| ServerFnError::new("Card is not in the local database"))?;
    let Some(image_source) = card.imagesrc.filter(|path| !path.is_empty()) else {
        return Ok(false);
    };
    let url = format!(
        "https://ringsdb.com/{}",
        image_source.trim_start_matches('/')
    );
    let response = reqwest::get(url)
        .await
        .map_err(|error| ServerFnError::new(format!("Artwork request failed: {error}")))?
        .error_for_status()
        .map_err(|error| ServerFnError::new(format!("RingsDB returned an error: {error}")))?;
    let is_image = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("image/"));
    if !is_image {
        return Err(ServerFnError::new(
            "RingsDB response was not an image; leaving the cache unchanged",
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| ServerFnError::new(format!("Could not read artwork: {error}")))?;
    write_atomically(&art_path(&card_id), &bytes)?;
    Ok(true)
}

#[post("/api/assets/art/delete")]
pub async fn delete_card_art(card_id: String) -> Result<bool, ServerFnError> {
    validate_card_id(&card_id)?;
    let path = art_path(&card_id);
    if !path.is_file() {
        return Ok(false);
    }
    std::fs::remove_file(path)
        .map_err(|error| ServerFnError::new(format!("Could not delete artwork: {error}")))?;
    Ok(true)
}

#[cfg(feature = "server")]
fn cache_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
}

#[cfg(feature = "server")]
fn card_database_path() -> std::path::PathBuf {
    cache_root().join("data").join("cards_all.json")
}

#[cfg(feature = "server")]
fn art_path(card_id: &str) -> std::path::PathBuf {
    cache_root()
        .join("card_art")
        .join(format!("image_code_{card_id}.png"))
}

#[cfg(feature = "server")]
fn ui_preferences_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("config")
        .join("uiprefs.json")
}

#[cfg(feature = "server")]
fn write_ui_preferences(
    path: &std::path::Path,
    preferences: &UiPreferences,
) -> Result<(), ServerFnError> {
    let bytes = serde_json::to_vec_pretty(&preferences).map_err(|error| {
        ServerFnError::new(format!("Could not serialize UI preferences: {error}"))
    })?;
    write_atomically(path, &bytes)
}

#[cfg(feature = "server")]
fn read_card_database() -> Result<Vec<RawCard>, ServerFnError> {
    let path = card_database_path();
    let json = std::fs::read_to_string(&path).map_err(|error| {
        ServerFnError::new(format!(
            "The local card database is missing or unreadable at {}: {error}. Open Asset Cache Manager to download it.",
            path.display()
        ))
    })?;
    serde_json::from_str(&json).map_err(|error| {
        ServerFnError::new(format!("Could not parse local card database: {error}"))
    })
}

#[cfg(feature = "server")]
fn write_atomically(path: &std::path::Path, bytes: &[u8]) -> Result<(), ServerFnError> {
    let parent = path
        .parent()
        .ok_or_else(|| ServerFnError::new("Cache destination has no parent directory"))?;
    std::fs::create_dir_all(parent).map_err(|error| {
        ServerFnError::new(format!("Could not create cache directory: {error}"))
    })?;
    // Never expose a half-written cache file to another request.
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| ServerFnError::new(format!("Could not write cache file: {error}")))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| ServerFnError::new(format!("Could not finish cache file: {error}")))
}

#[cfg(feature = "server")]
fn validate_card_id(card_id: &str) -> Result<(), ServerFnError> {
    // Card IDs become filenames, so reject path syntax at the server boundary.
    if card_id.is_empty()
        || !card_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err(ServerFnError::new("Invalid card identifier"));
    }
    Ok(())
}

#[cfg(feature = "server")]
fn default_export_directory() -> Result<std::path::PathBuf, ServerFnError> {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("exports");
    std::fs::create_dir_all(&directory).map_err(|error| {
        ServerFnError::new(format!("Could not create the export directory: {error}"))
    })?;
    Ok(directory)
}

#[cfg(all(feature = "server", target_os = "macos"))]
async fn native_pick_folder(
    starting_directory: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, ServerFnError> {
    run_macos_picker(
        r#"
on run argv
    try
        set chosenFolder to choose folder with prompt "Choose a Cardfilter destination folder" default location (POSIX file (item 1 of argv))
        return POSIX path of chosenFolder
    on error number -128
        return ""
    end try
end run
"#,
        starting_directory,
    )
}

#[cfg(all(feature = "server", target_os = "macos"))]
async fn native_pick_json_file(
    starting_directory: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, ServerFnError> {
    run_macos_picker(
        r#"
on run argv
    try
        set chosenFile to choose file with prompt "Choose a Cardfilter JSON file" default location (POSIX file (item 1 of argv))
        return POSIX path of chosenFile
    on error number -128
        return ""
    end try
end run
"#,
        starting_directory,
    )
}

#[cfg(all(feature = "server", target_os = "macos"))]
fn run_macos_picker(
    script: &str,
    starting_directory: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, ServerFnError> {
    let output = std::process::Command::new("osascript")
        .args(["-e", script, "--"])
        .arg(starting_directory)
        .output()
        .map_err(|error| ServerFnError::new(format!("Could not open macOS picker: {error}")))?;
    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        return Err(ServerFnError::new(format!(
            "macOS picker failed: {}",
            details.trim()
        )));
    }
    let selected = String::from_utf8_lossy(&output.stdout);
    let selected = selected.trim_end_matches(['\r', '\n']);
    if selected.is_empty() {
        Ok(None)
    } else {
        Ok(Some(std::path::PathBuf::from(selected)))
    }
}

#[cfg(all(feature = "server", not(target_os = "macos")))]
async fn native_pick_folder(
    starting_directory: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, ServerFnError> {
    Ok(rfd::AsyncFileDialog::new()
        .set_directory(starting_directory)
        .pick_folder()
        .await
        .map(|handle| handle.path().to_path_buf()))
}

#[cfg(all(feature = "server", not(target_os = "macos")))]
async fn native_pick_json_file(
    starting_directory: &std::path::Path,
) -> Result<Option<std::path::PathBuf>, ServerFnError> {
    Ok(rfd::AsyncFileDialog::new()
        .set_directory(starting_directory)
        .add_filter("Cardfilter JSON", &["json"])
        .pick_file()
        .await
        .map(|handle| handle.path().to_path_buf()))
}

#[cfg(feature = "server")]
fn normalize_export_filename(
    filename: &str,
    format: ExportFormat,
) -> Result<String, ServerFnError> {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return Err(ServerFnError::new("Filename cannot be empty"));
    }
    let candidate = std::path::Path::new(trimmed);
    if candidate.file_name().and_then(|name| name.to_str()) != Some(trimmed)
        || trimmed == "."
        || trimmed == ".."
    {
        return Err(ServerFnError::new(
            "Filename must not contain directory separators",
        ));
    }
    Ok(format.apply_extension(trimmed))
}

#[cfg(feature = "server")]
fn available_filename(
    directory: &std::path::Path,
    base_filename: &str,
    uniquify: bool,
    format: ExportFormat,
) -> Result<String, ServerFnError> {
    if !directory.is_dir() {
        return Err(ServerFnError::new(
            "The selected export folder does not exist",
        ));
    }
    let base = normalize_export_filename(base_filename, format)?;
    if !uniquify || !directory.join(&base).exists() {
        return Ok(base);
    }
    let suffix = format!(".{}", format.extension());
    let stem = base.strip_suffix(&suffix).unwrap_or(&base);
    for number in 1..=9999 {
        let candidate = format!("{stem}_{number}{suffix}");
        if !directory.join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err(ServerFnError::new(
        "Could not find an unused filename in the selected folder",
    ))
}

#[cfg(feature = "server")]
fn save_json_file<T: Serialize>(
    target: FileTarget,
    value: &T,
    overwrite: bool,
) -> Result<SaveFileOutcome, ServerFnError> {
    let json = serde_json::to_vec_pretty(value)
        .map_err(|error| ServerFnError::new(format!("Could not serialize JSON: {error}")))?;
    save_bytes_file(target, &json, ExportFormat::Json, overwrite)
}

#[cfg(feature = "server")]
fn save_bytes_file(
    target: FileTarget,
    bytes: &[u8],
    format: ExportFormat,
    overwrite: bool,
) -> Result<SaveFileOutcome, ServerFnError> {
    let directory = std::path::PathBuf::from(target.directory);
    if !directory.is_dir() {
        return Err(ServerFnError::new(
            "The selected destination folder does not exist",
        ));
    }
    let filename = normalize_export_filename(&target.filename, format)?;
    let destination = directory.join(filename);
    if destination.exists() && !overwrite {
        return Ok(SaveFileOutcome::AlreadyExists {
            path: destination.display().to_string(),
        });
    }
    write_atomically(&destination, bytes)?;
    Ok(SaveFileOutcome::Saved {
        path: destination.display().to_string(),
    })
}

#[cfg(feature = "server")]
fn read_json_file<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
) -> Result<T, ServerFnError> {
    let json = std::fs::read(path).map_err(|error| {
        ServerFnError::new(format!("Could not read {}: {error}", path.display()))
    })?;
    serde_json::from_slice(&json)
        .map_err(|error| ServerFnError::new(format!("Could not parse {}: {error}", path.display())))
}

#[cfg(feature = "server")]
fn release_group(position: u16) -> &'static str {
    match position {
        1 | 2 => "Core sets",
        10 => "Shadows of Mirkwood cycle",
        11 | 12 => "Dwarrowdelf cycle",
        13 | 14 => "Against the Shadow cycle",
        15 | 16 => "Ring-maker cycle",
        17..=19 => "Angmar Awakened cycle",
        20..=22 => "Dream-chaser cycle",
        23 | 24 => "Haradrim cycle",
        25..=27 => "Ered Mithrin cycle",
        28 | 29 => "Vengeance of Mordor cycle",
        30..=33 => "A Long-extended Party cycles",
        40 => "The Hobbit saga",
        41 => "The Lord of the Rings saga",
        50 => "Standalone scenarios",
        60 | 61 => "Starter products",
        70 => "Messenger of the King",
        _ => "Other releases",
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;

    fn test_directory(label: &str) -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("cardfilter-{label}-{nonce}"))
    }

    #[test]
    fn deck_filename_suggestions_skip_existing_suffixes() {
        let directory = test_directory("filenames");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("decks_three_hunters.json"), b"{}").unwrap();
        std::fs::write(directory.join("decks_three_hunters_1.json"), b"{}").unwrap();

        let suggestion = available_filename(
            &directory,
            "decks_three_hunters.json",
            true,
            ExportFormat::Json,
        );

        assert_eq!(suggestion.unwrap(), "decks_three_hunters_2.json");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn saving_an_existing_file_requires_explicit_overwrite() {
        let directory = test_directory("overwrite");
        std::fs::create_dir_all(&directory).unwrap();
        let target = FileTarget {
            directory: directory.display().to_string(),
            filename: "card_pool_test.json".into(),
        };
        let document = serde_json::json!({ "name": "test" });

        assert!(matches!(
            save_json_file(target.clone(), &document, false).unwrap(),
            SaveFileOutcome::Saved { .. }
        ));
        assert!(matches!(
            save_json_file(target.clone(), &document, false).unwrap(),
            SaveFileOutcome::AlreadyExists { .. }
        ));
        assert!(matches!(
            save_json_file(target, &document, true).unwrap(),
            SaveFileOutcome::Saved { .. }
        ));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
