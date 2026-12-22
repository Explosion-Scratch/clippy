use crate::config::model::{AppConfig, app_support_dir, normalize_path};
use crate::fs::layout::write_atomic;
use anyhow::{Context, Result};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub struct ConfigPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
}

pub fn resolve_paths() -> Result<ConfigPaths> {
    let config_dir = app_support_dir()?;
    Ok(ConfigPaths {
        config_file: config_dir.join("config.json"),
        config_dir,
    })
}

pub fn load_config() -> Result<AppConfig> {
    let paths = resolve_paths()?;
    if !paths.config_file.exists() {
        fs::create_dir_all(&paths.config_dir)?;
        let config = AppConfig::default();
        save_config_internal(&config, &paths.config_file)?;
        return Ok(config);
    }
    let bytes = fs::read(&paths.config_file)
        .with_context(|| format!("Failed to read config at {}", paths.config_file.display()))?;
    let config: AppConfig = serde_json::from_slice(&bytes)
        .with_context(|| format!("Failed to parse config at {}", paths.config_file.display()))?;
    Ok(config)
}

pub fn save_config(config: &AppConfig) -> Result<()> {
    let paths = resolve_paths()?;
    fs::create_dir_all(&paths.config_dir)?;
    save_config_internal(config, &paths.config_file)
}

pub fn set_data_dir(path: PathBuf) -> Result<()> {
    // An unreadable config must not be replaced: it may point to the history.
    let mut config = load_config()?;
    config.override_data_dir = Some(normalize_path(&path));
    save_config(&config)
}

fn save_config_internal(config: &AppConfig, path: &Path) -> Result<()> {
    let mut value = serde_json::to_value(config)?;
    if let Value::Object(map) = &mut value {
        map.insert(
            "version".into(),
            Value::String(env!("CARGO_PKG_VERSION").to_string()),
        );
    }
    let json = serde_json::to_vec_pretty(&value)?;
    write_atomic(path, &json)
}

pub fn ensure_data_dir(config: &AppConfig) -> Result<PathBuf> {
    let path = config.data_dir()?;
    fs::create_dir_all(&path)
        .with_context(|| format!("Failed to create data directory {}", path.display()))?;
    Ok(path)
}
