use std::path::Path;

use anyhow::{bail, Result};
use upio_config::{Config, Settings};

pub mod config;
#[cfg(debug_assertions)]
pub mod demo;
pub mod download;
pub mod list;
pub mod mirror;
pub mod preprocess;
pub mod upload;

pub fn load_config(config_path: Option<&Path>) -> Result<Config> {
    let settings = Settings::load_from_or_default(config_path)?;
    Ok(settings.extract()?)
}

pub fn resolve_concurrency(cli: Option<usize>, config: &Config) -> Result<usize> {
    let concurrency = cli.unwrap_or(config.global.download.concurrency);
    if concurrency == 0 {
        bail!("concurrency must be at least 1");
    }
    Ok(concurrency)
}
