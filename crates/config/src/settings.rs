use std::path::Path;

use figment::providers::{Format, Toml};
use figment::Figment;
use serde::de::DeserializeOwned;
use upio_core::EndpointField;

use crate::{Config, ConfigError};

/// A layered, figment-backed reader for configuration.
///
/// Layer precedence (later wins):
///
/// 1. The config file at the given path (skipped if it does not exist).
/// 2. Environment variables prefixed with `UPIO_`, where the rest of the name
///    is the config path in upper snake case, e.g. `UPIO_BUNKR_TOKEN` sets
///    `bunkr.token` and `UPIO_GLOBAL_DOWNLOAD_OUTPUT_DIR` sets
///    `global.download.output_dir`.
/// 3. Any explicit overrides added via [`Settings::override_str`].
#[derive(Clone)]
pub struct Settings {
    figment: Figment,
}

impl Settings {
    /// Load from the default config location.
    pub fn load() -> Result<Self, ConfigError> {
        Self::load_from(&Config::path())
    }

    /// Load from an explicit config file path.
    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        let mut figment = Figment::new();
        if path.is_file() {
            figment = figment.merge(Toml::file_exact(path));
        }
        if let Some(env) = env_toml()? {
            figment = figment.merge(Toml::string(&env));
        }
        Ok(Self { figment })
    }

    /// Load from an explicit path, or the default location when `None`.
    pub fn load_from_or_default(path: Option<&Path>) -> Result<Self, ConfigError> {
        match path {
            Some(path) => Self::load_from(path),
            None => Self::load(),
        }
    }

    /// The underlying figment, for consumers that want to layer more sources.
    pub fn figment(&self) -> &Figment {
        &self.figment
    }

    /// Extract the merged configuration.
    pub fn extract(&self) -> Result<Config, ConfigError> {
        Ok(self.figment.extract()?)
    }

    /// Extract an inner value at a dotted path (e.g. `"bunkr.token"`).
    pub fn extract_inner<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, ConfigError> {
        if !self.figment.contains(key) {
            return Ok(None);
        }
        Ok(Some(self.figment.extract_inner(key)?))
    }

    /// Override a key with an explicit value at the highest priority.
    pub fn override_str(&mut self, key: &str, value: &str) {
        let fragment = format!("{} = {:?}", key, value);
        self.figment = self.figment.clone().merge(Toml::string(&fragment));
    }
}

fn env_toml() -> Result<Option<String>, ConfigError> {
    let mut root = toml::Table::new();
    for (name, value) in std::env::vars() {
        let Some(rest) = name.strip_prefix("UPIO_") else {
            continue;
        };
        let Some(path) = env_path(rest) else {
            continue;
        };
        insert_path(&mut root, &path, env_value(&path, value));
    }
    if root.is_empty() {
        Ok(None)
    } else {
        Ok(Some(toml::to_string(&root)?))
    }
}

fn env_path(name: &str) -> Option<String> {
    let global = match name {
        "GLOBAL_DISABLED_UPLOADERS" => "global.disabled_uploaders",
        "GLOBAL_DISABLED_DOWNLOADERS" => "global.disabled_downloaders",
        "GLOBAL_DOWNLOAD_OUTPUT_DIR" => "global.download.output_dir",
        "GLOBAL_DOWNLOAD_CONCURRENCY" => "global.download.concurrency",
        "GLOBAL_DOWNLOAD_RESUME" => "global.download.resume",
        "GLOBAL_DOWNLOAD_ON_CONFLICT" => "global.download.on_conflict",
        "PREPROCESS_ENABLED" => "preprocess.enabled",
        _ => "",
    };
    if !global.is_empty() {
        return Some(global.to_string());
    }

    let mut fields = EndpointField::ALL.to_vec();
    fields.sort_by_key(|field| std::cmp::Reverse(field.key().len()));
    for field in fields {
        let suffix = format!("_{}", field.key().to_ascii_uppercase());
        if let Some(service) = name.strip_suffix(&suffix) {
            if service.is_empty() {
                return None;
            }
            return Some(format!("{}.{}", service.to_ascii_lowercase(), field.key()));
        }
    }
    None
}

fn env_value(path: &str, raw: String) -> toml::Value {
    match path {
        "global.download.concurrency" => raw
            .parse::<i64>()
            .map(toml::Value::Integer)
            .unwrap_or(toml::Value::String(raw)),
        "global.download.resume" | "preprocess.enabled" => raw
            .parse::<bool>()
            .map(toml::Value::Boolean)
            .unwrap_or(toml::Value::String(raw)),
        "global.disabled_uploaders" | "global.disabled_downloaders" => toml::Value::Array(
            raw.split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(|entry| toml::Value::String(entry.to_string()))
                .collect(),
        ),
        _ => toml::Value::String(raw),
    }
}

fn insert_path(root: &mut toml::Table, path: &str, value: toml::Value) {
    let mut parts = path.split('.');
    let Some(last) = parts.next_back() else {
        return;
    };
    let mut table = root;
    for part in parts {
        let entry = table
            .entry(part.to_string())
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        match entry {
            toml::Value::Table(child) => table = child,
            _ => return,
        }
    }
    table.insert(last.to_string(), value);
}
