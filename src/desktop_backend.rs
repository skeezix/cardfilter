//! Native implementation of Cardfilter's platform services.
//!
//! Unlike the web adapter, these functions run directly inside the desktop
//! process. Writable data lives in the current user's application-data folder.

use crate::domain::{
    ApplicationData, CardDefinition, CardPoolFile, DecksFile, PackDefinition, StackRole, Workspace,
};
use crate::services::{
    ArtworkFetchStatus, AssetCacheStatus, AssetCardStatus, ExportFormat, FileTarget,
    SaveFileOutcome, UiPreferences,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

type Result<T> = std::result::Result<T, String>;

static ARTWORK_FETCH_STATUS: OnceLock<Mutex<ArtworkFetchStatus>> = OnceLock::new();
static ARTWORK_FETCH_CANCEL: AtomicBool = AtomicBool::new(false);

fn artwork_status_cell() -> &'static Mutex<ArtworkFetchStatus> {
    ARTWORK_FETCH_STATUS.get_or_init(|| Mutex::new(ArtworkFetchStatus::default()))
}

fn with_artwork_status<T>(update: impl FnOnce(&mut ArtworkFetchStatus) -> T) -> T {
    let mut status = artwork_status_cell()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    update(&mut status)
}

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

#[derive(Debug, Deserialize)]
struct RawPack {
    code: String,
    name: String,
    cycle_position: u16,
    available: String,
}

pub(crate) async fn load_application() -> Result<ApplicationData> {
    ensure_seed_database()?;
    let raw_packs: Vec<RawPack> =
        serde_json::from_str(include_str!("../assets/data/packs_all.json"))
            .map_err(|error| format!("Could not parse bundled packs: {error}"))?;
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
    let pack_groups: BTreeMap<String, String> = packs
        .iter()
        .map(|pack| (pack.pack_code.clone(), pack.release_group.clone()))
        .collect();

    let artwork_directory = cache_root()?.join("card_art");
    let mut catalog: Vec<CardDefinition> = read_card_database()?
        .into_iter()
        .map(|card| CardDefinition {
            has_art: artwork_directory
                .join(format!("image_code_{}.png", card.code))
                .is_file(),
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

pub(crate) async fn load_ui_preferences() -> Result<UiPreferences> {
    load_ui_preferences_now()
}

pub(crate) fn load_ui_preferences_now() -> Result<UiPreferences> {
    let path = ui_preferences_path()?;
    if !path.is_file() {
        let preferences = UiPreferences::default();
        write_json_atomically(&path, &preferences)?;
        return Ok(preferences);
    }
    let preferences: UiPreferences = read_json_file(&path)?;
    let normalized = preferences.normalized();
    if normalized != preferences {
        write_json_atomically(&path, &normalized)?;
    }
    Ok(normalized)
}

pub(crate) async fn save_ui_preferences(preferences: UiPreferences) -> Result<()> {
    write_json_atomically(&ui_preferences_path()?, &preferences.normalized())
}

pub(crate) fn save_window_geometry(
    position: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
) -> Result<()> {
    let mut preferences = load_ui_preferences_now().unwrap_or_default();
    if let Some((x, y)) = position {
        preferences.window_x = Some(x);
        preferences.window_y = Some(y);
    }
    if let Some((width, height)) = size {
        preferences.window_width = Some(width);
        preferences.window_height = Some(height);
    }
    preferences.window_maximized = false;
    preferences.window_geometry_version = 2;
    write_json_atomically(&ui_preferences_path()?, &preferences.normalized())
}

pub(crate) async fn prepare_save_target(
    base_filename: String,
    uniquify: bool,
    format: ExportFormat,
) -> Result<FileTarget> {
    let directory = default_export_directory()?;
    let filename = available_filename(&directory, &base_filename, uniquify, format)?;
    Ok(FileTarget {
        directory: directory.display().to_string(),
        filename,
    })
}

pub(crate) async fn pick_directory(
    current_directory: String,
    base_filename: String,
    uniquify: bool,
    format: ExportFormat,
) -> Result<Option<FileTarget>> {
    let starting_directory = if current_directory.is_empty() {
        default_export_directory()?
    } else {
        PathBuf::from(current_directory)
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

pub(crate) async fn save_card_pool_file(
    target: FileTarget,
    file: CardPoolFile,
    overwrite: bool,
) -> Result<SaveFileOutcome> {
    if file.format != "cardfilter-card-pool"
        || file.version != 1
        || file.card_pool.role != StackRole::CardPool
    {
        return Err("Invalid Cardfilter card-pool document".to_string());
    }
    save_json_file(target, &file, overwrite)
}

pub(crate) async fn save_decks_file(
    target: FileTarget,
    file: DecksFile,
    overwrite: bool,
) -> Result<SaveFileOutcome> {
    if file.format != "cardfilter-decks"
        || file.version != 1
        || file
            .decks
            .iter()
            .any(|stack| !matches!(stack.role, StackRole::Deck | StackRole::Sideboard))
    {
        return Err("Invalid Cardfilter decks document".to_string());
    }
    save_json_file(target, &file, overwrite)
}

pub(crate) async fn save_text_export(
    target: FileTarget,
    contents: String,
    format: ExportFormat,
    overwrite: bool,
) -> Result<SaveFileOutcome> {
    if format == ExportFormat::Json {
        return Err("JSON documents must use the structured save operation".to_string());
    }
    save_bytes_file(target, contents.as_bytes(), format, overwrite)
}

pub(crate) async fn pick_and_load_card_pool() -> Result<Option<CardPoolFile>> {
    let starting_directory = default_export_directory()?;
    let Some(path) = native_pick_json_file(&starting_directory).await? else {
        return Ok(None);
    };
    let file: CardPoolFile = read_json_file(&path)?;
    if file.format != "cardfilter-card-pool"
        || file.version != 1
        || file.card_pool.role != StackRole::CardPool
    {
        return Err(format!(
            "{} is not a Cardfilter card-pool file",
            path.display()
        ));
    }
    Ok(Some(file))
}

pub(crate) async fn pick_and_load_decks() -> Result<Option<DecksFile>> {
    let starting_directory = default_export_directory()?;
    let Some(path) = native_pick_json_file(&starting_directory).await? else {
        return Ok(None);
    };
    let file: DecksFile = read_json_file(&path)?;
    if file.format != "cardfilter-decks"
        || file.version != 1
        || file.decks.is_empty()
        || file
            .decks
            .iter()
            .any(|stack| !matches!(stack.role, StackRole::Deck | StackRole::Sideboard))
    {
        return Err(format!("{} is not a Cardfilter decks file", path.display()));
    }
    Ok(Some(file))
}

pub(crate) async fn asset_cache_status() -> Result<AssetCacheStatus> {
    let database_present = card_database_path()?.is_file();
    let artwork_directory = cache_root()?.join("card_art");
    let mut cards: Vec<AssetCardStatus> = if database_present {
        read_card_database()?
            .into_iter()
            .map(|card| AssetCardStatus {
                image_available: artwork_directory
                    .join(format!("image_code_{}.png", card.code))
                    .is_file(),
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
        cache_directory: cache_root()?.display().to_string(),
        database_present,
        cards,
        available_count,
        missing_count,
        no_source_count,
    })
}

pub(crate) async fn fetch_card_database() -> Result<String> {
    let response = reqwest::get("https://ringsdb.com/api/public/cards")
        .await
        .map_err(|error| format!("Card database request failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("RingsDB returned an error: {error}"))?;
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("Could not read card database: {error}"))?;
    serde_json::from_slice::<Vec<RawCard>>(&bytes)
        .map_err(|error| format!("RingsDB returned invalid card JSON: {error}"))?;
    write_atomically(&card_database_path()?, &bytes)?;
    Ok("Downloaded the RingsDB card database".to_string())
}

pub(crate) async fn start_artwork_fetch(card_ids: Vec<String>) -> Result<ArtworkFetchStatus> {
    if with_artwork_status(|status| status.running) {
        return Err("An artwork download is already running".to_string());
    }

    let sources: BTreeMap<String, String> = read_card_database()?
        .into_iter()
        .filter_map(|card| card.imagesrc.map(|source| (card.code, source)))
        .collect();
    let mut downloads = Vec::with_capacity(card_ids.len());
    for card_id in card_ids {
        validate_card_id(&card_id)?;
        if let Some(source) = sources.get(&card_id).filter(|source| !source.is_empty()) {
            downloads.push((card_id, source.clone()));
        }
    }

    ARTWORK_FETCH_CANCEL.store(false, Ordering::Release);
    let initial = ArtworkFetchStatus {
        running: !downloads.is_empty(),
        cancel_requested: false,
        completed: 0,
        total: downloads.len(),
        failures: 0,
    };
    with_artwork_status(|status| *status = initial.clone());

    if downloads.is_empty() {
        return Ok(initial);
    }

    std::thread::Builder::new()
        .name("cardfilter-artwork-fetch".to_string())
        .spawn(move || run_artwork_fetch(downloads))
        .map_err(|error| {
            with_artwork_status(|status| status.running = false);
            format!("Could not start the artwork download worker: {error}")
        })?;
    Ok(initial)
}

pub(crate) async fn artwork_fetch_status() -> Result<ArtworkFetchStatus> {
    Ok(with_artwork_status(|status| status.clone()))
}

pub(crate) async fn cancel_artwork_fetch() -> Result<ArtworkFetchStatus> {
    ARTWORK_FETCH_CANCEL.store(true, Ordering::Release);
    Ok(with_artwork_status(|status| {
        if status.running {
            status.cancel_requested = true;
        }
        status.clone()
    }))
}

fn run_artwork_fetch(downloads: Vec<(String, String)>) {
    let client = match reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(45))
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            with_artwork_status(|status| {
                status.failures = status.total;
                status.completed = status.total;
                status.running = false;
            });
            return;
        }
    };

    for (card_id, image_source) in downloads {
        if ARTWORK_FETCH_CANCEL.load(Ordering::Acquire) {
            break;
        }
        let failed = fetch_card_art_blocking(&client, &card_id, &image_source).is_err();
        with_artwork_status(|status| {
            status.completed += 1;
            if failed {
                status.failures += 1;
            }
        });
    }
    with_artwork_status(|status| status.running = false);
}

fn fetch_card_art_blocking(
    client: &reqwest::blocking::Client,
    card_id: &str,
    image_source: &str,
) -> Result<()> {
    let url = format!(
        "https://ringsdb.com/{}",
        image_source.trim_start_matches('/')
    );
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("Artwork request failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("RingsDB returned an error: {error}"))?;
    let is_image = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("image/"));
    if !is_image {
        return Err("RingsDB response was not an image; leaving the cache unchanged".to_string());
    }
    let bytes = response
        .bytes()
        .map_err(|error| format!("Could not read artwork: {error}"))?;
    write_atomically(&art_path(card_id)?, &bytes)
}

pub(crate) async fn delete_card_art(card_id: String) -> Result<bool> {
    validate_card_id(&card_id)?;
    let path = art_path(&card_id)?;
    if !path.is_file() {
        return Ok(false);
    }
    std::fs::remove_file(path).map_err(|error| format!("Could not delete artwork: {error}"))?;
    Ok(true)
}

pub(crate) async fn purge_asset_cache() -> Result<String> {
    purge_asset_cache_now()
}

pub(crate) async fn open_asset_cache_directory() -> Result<String> {
    let directory = cache_root()?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the asset cache directory: {error}"))?;

    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(target_os = "linux")]
    let mut command = std::process::Command::new("xdg-open");
    #[cfg(target_os = "windows")]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    return Err("Opening the cache directory is unsupported on this operating system".to_string());

    command
        .arg(&directory)
        .spawn()
        .map_err(|error| format!("Could not open the asset cache directory: {error}"))?;
    Ok(format!("Opened {}", directory.display()))
}

pub(crate) fn purge_asset_cache_now() -> Result<String> {
    let data_directory = data_root()?;
    let cache_directory = cache_root()?;
    if cache_directory.parent() != Some(data_directory.as_path())
        || cache_directory.file_name().and_then(|name| name.to_str()) != Some("cache")
    {
        return Err("Refusing to purge an unexpected cache path".to_string());
    }
    if !cache_directory.exists() {
        return Ok(format!(
            "The desktop asset cache was already empty ({})",
            cache_directory.display()
        ));
    }
    let metadata = std::fs::symlink_metadata(&cache_directory)
        .map_err(|error| format!("Could not inspect the desktop asset cache: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("Refusing to purge a cache path that is not a real directory".to_string());
    }
    std::fs::remove_dir_all(&cache_directory)
        .map_err(|error| format!("Could not purge the desktop asset cache: {error}"))?;
    Ok(format!(
        "Purged the desktop card database and artwork cache at {}",
        cache_directory.display()
    ))
}

pub(crate) fn read_card_art(card_id: &str) -> Result<Vec<u8>> {
    validate_card_id(card_id)?;
    std::fs::read(art_path(card_id)?).map_err(|error| format!("Artwork is unavailable: {error}"))
}

fn project_directories() -> Result<directories::ProjectDirs> {
    directories::ProjectDirs::from("ca", "JeffMitchell", "Cardfilter")
        .ok_or_else(|| "Could not determine the current user's application-data folder".to_string())
}

fn data_root() -> Result<PathBuf> {
    Ok(project_directories()?.data_local_dir().to_path_buf())
}

fn cache_root() -> Result<PathBuf> {
    Ok(data_root()?.join("cache"))
}

fn ui_preferences_path() -> Result<PathBuf> {
    Ok(data_root()?.join("config").join("uiprefs.json"))
}

fn card_database_path() -> Result<PathBuf> {
    Ok(cache_root()?.join("cards_all.json"))
}

fn art_path(card_id: &str) -> Result<PathBuf> {
    Ok(cache_root()?
        .join("card_art")
        .join(format!("image_code_{card_id}.png")))
}

fn ensure_seed_database() -> Result<()> {
    let path = card_database_path()?;
    if path.is_file() {
        return Ok(());
    }
    write_atomically(&path, include_bytes!("../assets/data/cards_all.json"))
}

fn read_card_database() -> Result<Vec<RawCard>> {
    let path = card_database_path()?;
    let json = std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "The local card database is missing or unreadable at {}: {error}. Open Asset Cache Manager to download it.",
            path.display()
        )
    })?;
    serde_json::from_str(&json)
        .map_err(|error| format!("Could not parse local card database: {error}"))
}

fn default_export_directory() -> Result<PathBuf> {
    let directory = data_root()?.join("exports");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the export directory: {error}"))?;
    Ok(directory)
}

fn validate_card_id(card_id: &str) -> Result<()> {
    if card_id.is_empty()
        || !card_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err("Invalid card identifier".to_string());
    }
    Ok(())
}

fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| "Destination has no parent directory".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create data directory: {error}"))?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write temporary file: {error}"))?;
    #[cfg(target_os = "windows")]
    if path.exists() {
        std::fs::remove_file(path)
            .map_err(|error| format!("Could not replace existing file: {error}"))?;
    }
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish writing file: {error}"))
}

fn write_json_atomically(path: &Path, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not serialize {}: {error}", path.display()))?;
    write_atomically(path, &bytes)
}

fn normalize_export_filename(filename: &str, format: ExportFormat) -> Result<String> {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return Err("Filename cannot be empty".to_string());
    }
    let candidate = Path::new(trimmed);
    if candidate.file_name().and_then(|name| name.to_str()) != Some(trimmed)
        || trimmed == "."
        || trimmed == ".."
    {
        return Err("Filename must not contain directory separators".to_string());
    }
    Ok(format.apply_extension(trimmed))
}

fn available_filename(
    directory: &Path,
    base_filename: &str,
    uniquify: bool,
    format: ExportFormat,
) -> Result<String> {
    if !directory.is_dir() {
        return Err("The selected export folder does not exist".to_string());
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
    Err("Could not find an unused filename in the selected folder".to_string())
}

fn save_json_file<T: Serialize>(
    target: FileTarget,
    value: &T,
    overwrite: bool,
) -> Result<SaveFileOutcome> {
    let json = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not serialize JSON: {error}"))?;
    save_bytes_file(target, &json, ExportFormat::Json, overwrite)
}

fn save_bytes_file(
    target: FileTarget,
    bytes: &[u8],
    format: ExportFormat,
    overwrite: bool,
) -> Result<SaveFileOutcome> {
    let directory = PathBuf::from(target.directory);
    if !directory.is_dir() {
        return Err("The selected destination folder does not exist".to_string());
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

fn read_json_file<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let json = std::fs::read(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    serde_json::from_slice(&json)
        .map_err(|error| format!("Could not parse {}: {error}", path.display()))
}

#[cfg(target_os = "macos")]
async fn native_pick_folder(starting_directory: &Path) -> Result<Option<PathBuf>> {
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

#[cfg(target_os = "macos")]
async fn native_pick_json_file(starting_directory: &Path) -> Result<Option<PathBuf>> {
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

#[cfg(target_os = "macos")]
fn run_macos_picker(script: &str, starting_directory: &Path) -> Result<Option<PathBuf>> {
    let output = std::process::Command::new("osascript")
        .args(["-e", script, "--"])
        .arg(starting_directory)
        .output()
        .map_err(|error| format!("Could not open macOS picker: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "macOS picker failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let selected = String::from_utf8_lossy(&output.stdout);
    let selected = selected.trim_end_matches(['\r', '\n']);
    if selected.is_empty() {
        Ok(None)
    } else {
        Ok(Some(PathBuf::from(selected)))
    }
}

#[cfg(not(target_os = "macos"))]
async fn native_pick_folder(starting_directory: &Path) -> Result<Option<PathBuf>> {
    Ok(rfd::AsyncFileDialog::new()
        .set_directory(starting_directory)
        .pick_folder()
        .await
        .map(|handle| handle.path().to_path_buf()))
}

#[cfg(not(target_os = "macos"))]
async fn native_pick_json_file(starting_directory: &Path) -> Result<Option<PathBuf>> {
    Ok(rfd::AsyncFileDialog::new()
        .set_directory(starting_directory)
        .add_filter("Cardfilter JSON", &["json"])
        .pick_file()
        .await
        .map(|handle| handle.path().to_path_buf()))
}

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
