use std::path::Path;

use anyhow::Result;

use upio::registry::UploaderId;

use super::load_config;
use crate::output;

/// Run the `list` command: show services and what they accept.
pub fn run(config_path: Option<&Path>) -> Result<()> {
    let config = load_config(config_path)?;
    let disabled = config.global.disabled_uploaders;

    let rows = UploaderId::ALL
        .iter()
        .map(|id| {
            let enabled = !disabled.contains(&id.name().to_string());
            let status = if enabled { "enabled" } else { "disabled" };
            (*id, status, id.capabilities().names().join(", "))
        })
        .collect::<Vec<_>>();

    let rows = rows
        .iter()
        .map(|(id, status, detail)| (id.name(), *status, detail.clone()))
        .collect::<Vec<_>>();

    output::print_table(&rows);
    Ok(())
}
