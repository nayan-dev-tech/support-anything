//! App data directory layout and atomic JSON persistence (`%LOCALAPPDATA%\SupportAnything`).

use crate::models::{Library, RuntimeId};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Returns `%LOCALAPPDATA%\SupportAnything` (or fallback under temp dir if unset).
pub fn data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.is_empty()
    {
        return PathBuf::from(local).join("SupportAnything");
    }
    std::env::temp_dir().join("SupportAnything")
}

pub fn library_path() -> PathBuf {
    data_dir().join("library.json")
}

pub fn runtimes_dir() -> PathBuf {
    data_dir().join("runtimes")
}

pub fn runtime_dir(id: RuntimeId) -> PathBuf {
    runtimes_dir().join(id.folder_name())
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

pub fn icons_dir() -> PathBuf {
    data_dir().join("icons")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    std::fs::create_dir_all(runtimes_dir())?;
    std::fs::create_dir_all(logs_dir())?;
    std::fs::create_dir_all(cache_dir())?;
    std::fs::create_dir_all(icons_dir())?;
    Ok(())
}

pub fn load_library() -> Library {
    load_library_from(&library_path())
}

pub fn load_library_from(path: &Path) -> Library {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Library::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_library(lib: &Library) -> Result<(), StorageError> {
    ensure_dirs()?;
    save_library_to(lib, &library_path())
}

pub fn save_library_to(lib: &Library, path: &Path) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(lib)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
