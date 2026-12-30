use std::path::Path;

use anyhow::Result;
use upio_ui::{Component, Detail, Entry, Header, Marker, Screen, Section, Tone};

use upio::registry::UploaderId;

use super::load_config;

/// Run the `preprocess check` command: report tool availability and validate
/// the configured rules.
pub fn run(config_path: Option<&Path>) -> Result<()> {
    let config = load_config(config_path)?;

    let tools = upio::preprocess::tools::available_tools()
        .into_iter()
        .map(|(tool, available)| {
            let (marker, tone, status) = if available {
                (Marker::new("[√]", Tone::Good), Tone::Good, "available")
            } else {
                (Marker::new("[!]", Tone::Warn), Tone::Warn, "missing")
            };
            Entry::item(
                marker,
                tool.binary(),
                Tone::Plain,
                false,
                Vec::new(),
                Some(Detail::new(status, tone)),
                false,
            )
        })
        .collect::<Vec<_>>();

    let mut checked = Vec::new();
    push_check(&mut checked, "global", &config.preprocess);
    for id in UploaderId::ALL {
        if let Some(preprocess) = config.preprocess_override(id.name()) {
            push_check(&mut checked, id.name(), preprocess);
        }
    }

    Check { tools, checked }.print();
    Ok(())
}

fn push_check(
    entries: &mut Vec<Entry>,
    label: &str,
    preprocess: &upio::preprocess::PreprocessConfig,
) {
    if !preprocess.enabled {
        return;
    }
    let entry = match upio::preprocess::validate_config(preprocess) {
        Ok(()) => Entry::item(
            Marker::new("[√]", Tone::Good),
            label,
            Tone::Plain,
            false,
            Vec::new(),
            Some(Detail::new("valid", Tone::Good)),
            false,
        ),
        Err(error) => Entry::item(
            Marker::new("[×]", Tone::Bad),
            label,
            Tone::Bad,
            false,
            Vec::new(),
            Some(Detail::new(format!("invalid: {error}"), Tone::Bad)),
            false,
        ),
    };
    entries.push(entry);
}

struct Check {
    tools: Vec<Entry>,
    checked: Vec<Entry>,
}

impl Component for Check {
    fn render(&self, screen: Screen) -> Vec<String> {
        let mut lines = Header::new("preprocess", "check").render(screen);
        lines.push(String::new());
        lines.extend(Section::new("tools", Tone::Accent, "", self.tools.clone()).render(screen));
        if !self.checked.is_empty() {
            lines.extend(
                Section::new("preprocess", Tone::Accent, "", self.checked.clone()).render(screen),
            );
        }
        lines
    }
}
