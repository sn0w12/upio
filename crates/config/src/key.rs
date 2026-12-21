use std::fmt;
use std::path::PathBuf;

use upio_core::download::ConflictPolicy;
use upio_core::{EndpointField, ServiceSchema};

use crate::config::Config;
use crate::ConfigError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConfigKey {
    GlobalDisabledUploaders,
    GlobalDisabledDownloaders,
    GlobalDownloadOutputDir,
    GlobalDownloadConcurrency,
    GlobalDownloadResume,
    GlobalDownloadOnConflict,
    Service {
        service: &'static str,
        field: EndpointField,
    },
}

impl ConfigKey {
    pub const GLOBAL: &'static [ConfigKey] = &[
        Self::GlobalDisabledUploaders,
        Self::GlobalDisabledDownloaders,
        Self::GlobalDownloadOutputDir,
        Self::GlobalDownloadConcurrency,
        Self::GlobalDownloadResume,
        Self::GlobalDownloadOnConflict,
    ];

    pub const fn service(service: &'static str, field: EndpointField) -> Self {
        Self::Service { service, field }
    }

    /// Every editable key: the global keys followed by each service's
    /// schema fields, in service order.
    pub fn all(services: &[ServiceSchema]) -> Vec<ConfigKey> {
        let mut keys = Self::GLOBAL.to_vec();
        for schema in services {
            for field in schema.fields {
                keys.push(Self::service(schema.name, field.field));
            }
        }
        keys
    }

    /// The dotted key as written in config files and CLI commands.
    pub fn as_str(self) -> String {
        match self {
            Self::GlobalDisabledUploaders => "global.disabled_uploaders".to_string(),
            Self::GlobalDisabledDownloaders => "global.disabled_downloaders".to_string(),
            Self::GlobalDownloadOutputDir => "global.download.output_dir".to_string(),
            Self::GlobalDownloadConcurrency => "global.download.concurrency".to_string(),
            Self::GlobalDownloadResume => "global.download.resume".to_string(),
            Self::GlobalDownloadOnConflict => "global.download.on_conflict".to_string(),
            Self::Service { service, field } => format!("{service}.{}", field.key()),
        }
    }

    pub fn parse(input: &str, services: &[ServiceSchema]) -> Result<Self, ConfigError> {
        if let Some(key) = Self::GLOBAL.iter().find(|key| key.as_str() == input) {
            return Ok(*key);
        }
        let Some((service, field_key)) = input.split_once('.') else {
            return Err(ConfigError::InvalidKey(input.to_string()));
        };
        let Some(schema) = services.iter().find(|schema| schema.name == service) else {
            return Err(ConfigError::InvalidKey(input.to_string()));
        };
        let Some(field) = EndpointField::from_key(field_key) else {
            return Err(ConfigError::InvalidKey(input.to_string()));
        };
        if !schema.fields.iter().any(|entry| entry.field == field) {
            return Err(ConfigError::InvalidKey(input.to_string()));
        }
        Ok(Self::service(schema.name, field))
    }

    /// Whether this key holds a credential that should be masked by default.
    pub fn is_secret(self) -> bool {
        match self {
            Self::Service { field, .. } => field.is_secret(),
            _ => false,
        }
    }

    /// Read the value from a config.
    pub fn get(self, config: &Config) -> String {
        match self {
            Self::GlobalDisabledUploaders => config.global.disabled_uploaders.join(", "),
            Self::GlobalDisabledDownloaders => config.global.disabled_downloaders.join(", "),
            Self::GlobalDownloadOutputDir => config
                .global
                .download
                .output_dir
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            Self::GlobalDownloadConcurrency => config.global.download.concurrency.to_string(),
            Self::GlobalDownloadResume => config.global.download.resume.to_string(),
            Self::GlobalDownloadOnConflict => config.global.download.on_conflict.to_string(),
            Self::Service { service, field } => config
                .service(service)
                .and_then(|endpoint| field.get(endpoint))
                .unwrap_or_default()
                .to_string(),
        }
    }

    /// Set the value on a config. An empty value or `"none"` clears the field.
    pub fn set(self, config: &mut Config, value: &str) -> Result<(), ConfigError> {
        let empty_or_none = value.is_empty() || value == "none";
        let opt = |v: &str| {
            if empty_or_none {
                None
            } else {
                Some(v.to_string())
            }
        };
        match self {
            Self::GlobalDisabledUploaders => {
                config.global.disabled_uploaders = split_list(value);
            }
            Self::GlobalDisabledDownloaders => {
                config.global.disabled_downloaders = split_list(value);
            }
            Self::GlobalDownloadOutputDir => {
                config.global.download.output_dir = opt(value).map(PathBuf::from);
            }
            Self::GlobalDownloadConcurrency => {
                let concurrency = value.parse::<usize>().map_err(|_| {
                    ConfigError::InvalidValue(format!(
                        "invalid concurrency '{}': expected a positive integer",
                        value
                    ))
                })?;
                if concurrency == 0 {
                    return Err(ConfigError::InvalidValue(
                        "concurrency must be at least 1".to_string(),
                    ));
                }
                config.global.download.concurrency = concurrency;
            }
            Self::GlobalDownloadResume => {
                config.global.download.resume = value.parse::<bool>().map_err(|_| {
                    ConfigError::InvalidValue(format!(
                        "invalid resume value '{}': expected true or false",
                        value
                    ))
                })?;
            }
            Self::GlobalDownloadOnConflict => {
                config.global.download.on_conflict = value
                    .parse::<ConflictPolicy>()
                    .map_err(ConfigError::InvalidValue)?;
            }
            Self::Service { service, field } => {
                field.set(config.service_mut(service), opt(value));
            }
        }
        Ok(())
    }
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

impl fmt::Display for ConfigKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_str())
    }
}
