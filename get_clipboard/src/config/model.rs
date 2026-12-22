use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Holds the configuration and, by default, the history.
const APP_SUPPORT_DIR: &str = "Library/Application Support/com.clippy.get_clipboard";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub override_data_dir: Option<PathBuf>,
    pub version: Option<String>,
    /// Settings this version does not know about are kept as they are.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl AppConfig {
    pub fn data_dir(&self) -> Result<PathBuf> {
        match &self.override_data_dir {
            Some(path) => Ok(path.clone()),
            None => Ok(app_support_dir()?),
        }
    }
}

pub fn home_dir() -> Result<PathBuf> {
    std::env::home_dir()
        .filter(|path| path.is_absolute())
        .context("No home directory found")
}

pub fn app_support_dir() -> Result<PathBuf> {
    Ok(home_dir()?.join(APP_SUPPORT_DIR))
}

pub fn normalize_path(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}
