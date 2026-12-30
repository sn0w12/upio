use std::path::Path;

use anyhow::Result;

use upio::registry::UploaderId;
use upio_ui::{Component, Detail, Entry, Header, Marker, Screen, Section, Tone};

use super::load_config;

/// Run the `list` command: show services and what they accept.
pub fn run(config_path: Option<&Path>) -> Result<()> {
    let config = load_config(config_path)?;
    let disabled = config.global.disabled_uploaders;
    let rows = UploaderId::ALL
        .iter()
        .map(|id| {
            let enabled = !disabled.contains(&id.name().to_string());
            (
                id.name().to_string(),
                enabled,
                id.capabilities().names().join(", "),
            )
        })
        .collect();
    Services { rows }.print();
    Ok(())
}

struct Services {
    rows: Vec<(String, bool, String)>,
}

impl Component for Services {
    fn render(&self, screen: Screen) -> Vec<String> {
        let mut lines = Header::new("list", format!("{} services", self.rows.len())).render(screen);
        lines.push(String::new());

        let entries = self
            .rows
            .iter()
            .map(|(name, enabled, capabilities)| {
                let (marker, status) = if *enabled {
                    (Marker::new("[√]", Tone::Good), "enabled")
                } else {
                    (Marker::new("[!]", Tone::Warn), "disabled")
                };
                Entry::item(
                    marker,
                    name.clone(),
                    Tone::Plain,
                    false,
                    Vec::new(),
                    Some(Detail::new(
                        format!("{status} · {capabilities}"),
                        Tone::Muted,
                    )),
                    false,
                )
            })
            .collect();
        lines.extend(Section::new("services", Tone::Accent, "", entries).render(screen));
        lines
    }
}
