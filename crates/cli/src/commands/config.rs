use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use upio::preprocess::PreprocessConfig;
use upio::registry::{service_schemas, UploaderId};
use upio_config::{Config, ConfigKey};

use upio_ui::style::{self, Screen};
use upio_ui::{Column, Component, Detail, Entry, Header, Marker, Rule, Section, Summary, Tone};

use crate::cli::ConfigAction;

/// Run the `config` command: get, set, or print the config path.
pub fn run(action: ConfigAction, config_path: Option<&Path>) -> Result<()> {
    match action {
        ConfigAction::Get { key, show_secrets } => get(config_path, key, show_secrets),
        ConfigAction::Set { key, value } => set(config_path, &key, &value),
        ConfigAction::Path => {
            println!("{}", path_of(config_path).display());
            Ok(())
        }
    }
}

fn get(config_path: Option<&Path>, key: Option<String>, show_secrets: bool) -> Result<()> {
    let config = load_config(config_path)?;

    let Some(key) = key else {
        if style::interactive() {
            print_summary(&config, config_path, show_secrets);
        } else {
            println!("{}", raw_toml(&config, show_secrets)?);
        }
        return Ok(());
    };

    let key = parse_key(&key)?;
    let value = config.get_value(&key);
    if style::interactive() {
        ValueReport {
            key,
            value: &value,
            show_secrets,
        }
        .print();
    } else {
        println!("{}", raw_value(key, &value, show_secrets));
    }
    Ok(())
}

fn set(config_path: Option<&Path>, key: &str, value: &str) -> Result<()> {
    let key = parse_key(key)?;
    let mut config = load_config(config_path)?;
    config.set_value(&key, value)?;
    save_config(&config, config_path)?;

    let cleared = value.is_empty() || value == "none";
    let (shown, tone) = if cleared {
        ("(cleared)".to_string(), Tone::Muted)
    } else {
        display_value(key, value, false)
    };
    SetReport {
        key,
        shown,
        tone,
        cleared,
        path: path_of(config_path),
    }
    .print();
    Ok(())
}

struct ValueReport<'a> {
    key: ConfigKey,
    value: &'a str,
    show_secrets: bool,
}

impl Component for ValueReport<'_> {
    fn render(&self, screen: Screen) -> Vec<String> {
        let (text, tone) = display_value(self.key, self.value, self.show_secrets);
        let label = self.key.as_str();
        let width = value_width(screen, style::visible_width(&label));
        let mut lines = Header::new("config", &label).render(screen);
        lines.push(String::new());
        let entry = value_entry(&label, text, tone, width);
        lines.extend(Section::new("config", Tone::Accent, "", vec![entry]).render(screen));
        lines
    }
}

struct SetReport {
    key: ConfigKey,
    shown: String,
    tone: Tone,
    cleared: bool,
    path: PathBuf,
}

impl Component for SetReport {
    fn render(&self, screen: Screen) -> Vec<String> {
        let label = self.key.as_str();
        let width = value_width(screen, style::visible_width(&label));
        let marker = if self.cleared {
            Marker::new("[-]", Tone::Muted)
        } else {
            marker_for(self.tone)
        };
        let entry = Entry::item(
            marker,
            &label,
            Tone::Plain,
            false,
            vec![Column::left(self.shown.clone(), width, self.tone)],
            Some(Detail::new(
                format!("saved to {}", self.path.display()),
                Tone::Muted,
            )),
            false,
        )
        .compact();
        let mut lines = Header::new("config", "set").render(screen);
        lines.push(String::new());
        lines.extend(Section::new("config", Tone::Accent, "", vec![entry]).render(screen));
        lines
    }
}

fn print_summary(config: &Config, config_path: Option<&Path>, show_secrets: bool) {
    ConfigReport {
        config,
        path: &path_of(config_path),
        show_secrets,
    }
    .print();
}

struct ConfigReport<'a> {
    config: &'a Config,
    path: &'a Path,
    show_secrets: bool,
}

impl Component for ConfigReport<'_> {
    fn render(&self, screen: Screen) -> Vec<String> {
        summary_lines(self.config, self.path, self.show_secrets, screen)
    }
}

fn summary_lines(config: &Config, path: &Path, show_secrets: bool, screen: Screen) -> Vec<String> {
    let keys = ConfigKey::all(&service_schemas());
    let max_label = keys
        .iter()
        .map(|key| style::visible_width(&key.as_str()))
        .max()
        .unwrap_or(0);
    let width = value_width(screen, max_label);

    let mut lines = Header::new("config", "")
        .right_tail(path.display().to_string(), Tone::Muted)
        .render(screen);
    lines.push(String::new());

    let defaults = Config::default();
    let mut set = 0;
    let mut sections = Vec::new();
    let mut section_name = String::new();
    let mut entries = Vec::new();

    for &key in &keys {
        let value = config.get_value(&key);
        if !value.is_empty() && value != defaults.get_value(&key) {
            set += 1;
        }

        let label = key.as_str();
        let prefix = label.split('.').next().unwrap_or_default();
        if prefix != section_name {
            if !section_name.is_empty() {
                sections.push(Section::new(
                    std::mem::take(&mut section_name),
                    Tone::Accent,
                    "",
                    std::mem::take(&mut entries),
                ));
            }
            section_name = prefix.to_string();
        }

        let (text, tone) = display_value(key, &value, show_secrets);
        entries.push(value_entry(
            &style::pad_right(&label, max_label),
            text,
            tone,
            width,
        ));
    }
    if !section_name.is_empty() {
        sections.push(Section::new(section_name, Tone::Accent, "", entries));
    }

    for section in &sections {
        lines.extend(section.render(screen));
    }
    let preprocess_width = screen.width.saturating_sub(28).max(7);
    lines.extend(
        Section::new(
            "preprocess",
            Tone::Accent,
            "",
            preprocess_entries(config, preprocess_width),
        )
        .render(screen),
    );

    lines.extend(Rule.render(screen));

    let mut parts = vec![style::paint(
        format!("{set} of {} config keys set", keys.len()),
        Tone::Muted,
    )];
    if !show_secrets
        && keys
            .iter()
            .any(|key| key.is_secret() && !config.get_value(key).is_empty())
    {
        parts.push(style::paint("secrets masked", Tone::Muted));
    }
    lines.extend(Summary::new(parts).render(screen));
    lines
}

fn preprocess_entries(config: &Config, width: usize) -> Vec<Entry> {
    const LABEL_WIDTH: usize = 16;
    let pad = |label: &str| style::pad_right(label, LABEL_WIDTH);
    let mut entries = Vec::new();
    let (state, tone) = preprocess_state(&config.preprocess);
    entries.push(value_entry(&pad("global"), state, tone, width));
    for rule in &config.preprocess.rules {
        entries.push(rule_entry(
            rule,
            config.preprocess.enabled,
            width,
            LABEL_WIDTH,
        ));
    }

    for id in UploaderId::ALL {
        match config.preprocess_override(id.name()) {
            Some(preprocess) => {
                let (state, tone) = preprocess_state(preprocess);
                entries.push(value_entry(
                    &pad(id.name()),
                    format!("override: {state}"),
                    tone,
                    width,
                ));
                for rule in &preprocess.rules {
                    entries.push(rule_entry(rule, preprocess.enabled, width, LABEL_WIDTH));
                }
            }
            None => entries.push(value_entry(
                &pad(id.name()),
                "inherits global".to_string(),
                Tone::Muted,
                width,
            )),
        }
    }
    entries
}

fn rule_entry(
    rule: &upio::preprocess::PreprocessRule,
    enabled: bool,
    width: usize,
    label_width: usize,
) -> Entry {
    let tone = if enabled { Tone::Plain } else { Tone::Muted };
    Entry::item(
        Marker::new("[·]", Tone::Muted),
        style::pad_right(rule.strategy.def().id, label_width),
        tone,
        false,
        vec![Column::left(params_text(&rule.params), width, Tone::Muted)],
        None,
        false,
    )
    .compact()
}

fn value_entry(label: &str, text: String, tone: Tone, width: usize) -> Entry {
    let label_tone = if tone == Tone::Muted {
        Tone::Muted
    } else {
        Tone::Plain
    };
    Entry::item(
        marker_for(tone),
        label,
        label_tone,
        false,
        vec![Column::left(text, width, tone)],
        None,
        false,
    )
    .compact()
}

fn marker_for(tone: Tone) -> Marker {
    match tone {
        Tone::Warn => Marker::new("[!]", Tone::Warn),
        Tone::Bad => Marker::new("[×]", Tone::Bad),
        Tone::Muted => Marker::new("[-]", Tone::Muted),
        _ => Marker::new("[√]", Tone::Good),
    }
}

fn value_width(screen: Screen, label_width: usize) -> usize {
    screen.width.saturating_sub(label_width + 13).clamp(7, 40)
}

fn preprocess_state(preprocess: &PreprocessConfig) -> (String, Tone) {
    let count = preprocess.rules.len();
    match (preprocess.enabled, count) {
        (false, 0) => ("disabled".to_string(), Tone::Muted),
        (false, count) => (format!("disabled, {count} {}", plural(count)), Tone::Warn),
        (true, 0) => ("enabled, no rules".to_string(), Tone::Warn),
        (true, count) => (format!("enabled, {count} {}", plural(count)), Tone::Good),
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        "rule"
    } else {
        "rules"
    }
}

fn params_text(params: &serde_json::Value) -> String {
    let Some(map) = params.as_object() else {
        return params.to_string();
    };
    map.iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn display_value(key: ConfigKey, value: &str, show_secrets: bool) -> (String, Tone) {
    if value.is_empty() {
        let label = match key {
            ConfigKey::GlobalDisabledUploaders | ConfigKey::GlobalDisabledDownloaders => "(none)",
            _ => "(unset)",
        };
        return (label.to_string(), Tone::Muted);
    }
    if key.is_secret() && !show_secrets {
        return ("[REDACTED]".to_string(), Tone::Warn);
    }
    (value.to_string(), Tone::Plain)
}

fn raw_value(key: ConfigKey, value: &str, show_secrets: bool) -> String {
    if key.is_secret() && !show_secrets && !value.is_empty() {
        "[REDACTED]".to_string()
    } else {
        value.to_string()
    }
}

fn raw_toml(config: &Config, show_secrets: bool) -> Result<String> {
    if show_secrets {
        Ok(config.to_toml()?)
    } else {
        masked_toml(config)
    }
}

/// Serialized TOML with every credential replaced, so the output still parses.
fn masked_toml(config: &Config) -> Result<String> {
    Ok(config.redacted().to_toml()?)
}

fn parse_key(input: &str) -> Result<ConfigKey> {
    let schemas = service_schemas();
    if let Ok(key) = ConfigKey::parse(input, &schemas) {
        return Ok(key);
    }
    let suggestion = ConfigKey::all(&schemas)
        .into_iter()
        .map(|key| (distance(input, &key.as_str()), key))
        .filter(|(distance, _)| *distance <= 3)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, key)| key);
    match suggestion {
        Some(key) => bail!(
            "unknown config key '{}', did you mean '{}'?",
            input,
            key.as_str()
        ),
        None => bail!("unknown config key '{}'", input),
    }
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (index, left) in a.chars().enumerate() {
        let mut current = vec![index + 1];
        for (offset, right) in b.iter().enumerate() {
            let substitution = previous[offset] + usize::from(left != *right);
            current.push(
                substitution
                    .min(previous[offset + 1] + 1)
                    .min(current[offset] + 1),
            );
        }
        previous = current;
    }
    previous[b.len()]
}

fn path_of(config_path: Option<&Path>) -> PathBuf {
    config_path
        .map(Path::to_path_buf)
        .unwrap_or_else(Config::path)
}

fn load_config(config_path: Option<&Path>) -> Result<Config> {
    let path = path_of(config_path);
    if path.is_file() {
        Ok(Config::from_file(&path)?)
    } else {
        Ok(Config::default())
    }
}

fn save_config(config: &Config, config_path: Option<&Path>) -> Result<()> {
    config.to_file(&path_of(config_path))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use upio::preprocess::{PreprocessRule, PreprocessStrategy};
    use upio::EndpointField;
    use upio_config::UploaderEndpointConfig;

    fn screen() -> Screen {
        Screen {
            width: 100,
            height: 40,
        }
    }

    fn with_preprocess() -> Config {
        let mut config = Config::default();
        config.services.insert(
            "bunkr".to_string(),
            UploaderEndpointConfig {
                preprocess: Some(PreprocessConfig {
                    enabled: true,
                    rules: ["normalize_name", "split_video"]
                        .iter()
                        .map(|id| PreprocessRule::new(PreprocessStrategy::by_id(id).unwrap()))
                        .collect(),
                }),
                ..Default::default()
            },
        );
        config
    }

    #[test]
    fn summary_masks_secrets_by_default() {
        let mut config = Config::default();
        config
            .set_value(
                &ConfigKey::service("pixeldrain", EndpointField::Token),
                "pd-secret",
            )
            .unwrap();
        let text =
            summary_lines(&config, Path::new("/tmp/config.toml"), false, screen()).join("\n");
        assert!(text.contains("pixeldrain.token"));
        assert!(text.contains("[REDACTED]"));
        assert!(!text.contains("pd-secret"));
        assert!(text.contains("secrets masked"));
    }

    #[test]
    fn summary_can_show_secrets() {
        let mut config = Config::default();
        config
            .set_value(
                &ConfigKey::service("pixeldrain", EndpointField::Token),
                "pd-secret",
            )
            .unwrap();
        let text = summary_lines(&config, Path::new("/tmp/config.toml"), true, screen()).join("\n");
        assert!(text.contains("pd-secret"));
        assert!(!text.contains("secrets masked"));
    }

    #[test]
    fn summary_marks_unset_values() {
        let text = summary_lines(
            &Config::default(),
            Path::new("config.toml"),
            false,
            screen(),
        )
        .join("\n");
        assert!(text.contains("(unset)"));
        assert!(text.contains("(none)"));
        assert!(text.contains(&format!(
            "0 of {} config keys set",
            ConfigKey::all(&service_schemas()).len()
        )));
    }

    #[test]
    fn summary_lists_preprocess_rules() {
        let text = summary_lines(
            &with_preprocess(),
            Path::new("config.toml"),
            false,
            screen(),
        )
        .join("\n");
        assert!(text.contains("preprocess"));
        assert!(text.contains("enabled, 2 rules"));
        assert!(text.contains("override: enabled, 2 rules"));
        assert!(text.contains("normalize_name"));
        assert!(text.contains("split_video"));
        assert!(text.contains("replacement="));
    }

    #[test]
    fn summary_marks_inherited_preprocess() {
        let config = Config {
            preprocess: PreprocessConfig {
                enabled: true,
                rules: vec![PreprocessRule::new(
                    PreprocessStrategy::by_id("wrap_zip").unwrap(),
                )],
            },
            ..Config::default()
        };
        let text = summary_lines(&config, Path::new("config.toml"), false, screen()).join("\n");
        assert!(text.contains("global"));
        assert!(text.contains("enabled, 1 rule"));
        assert!(text.contains("bunkr"));
        assert!(text.contains("inherits global"));
    }

    #[test]
    fn summary_marks_disabled_preprocess() {
        let text = summary_lines(
            &Config::default(),
            Path::new("config.toml"),
            false,
            screen(),
        )
        .join("\n");
        assert!(text.contains("preprocess"));
        assert!(text.contains("disabled"));
    }

    #[test]
    fn summary_fits_the_screen() {
        let narrow = Screen {
            width: 40,
            height: 24,
        };
        for line in summary_lines(
            &Config::default(),
            Path::new("/tmp/config.toml"),
            false,
            narrow,
        ) {
            assert!(style::visible_width(&line) <= narrow.width);
        }
    }

    #[test]
    fn masked_toml_hides_every_credential() {
        let mut config = Config::default();
        config
            .set_value(
                &ConfigKey::service("pixeldrain", EndpointField::Token),
                "pd-secret",
            )
            .unwrap();
        config
            .set_value(
                &ConfigKey::service("goonbox", EndpointField::Password),
                "goon-secret",
            )
            .unwrap();
        config
            .set_value(
                &ConfigKey::service("fileditch", EndpointField::Token),
                "fd-secret",
            )
            .unwrap();
        let toml = masked_toml(&config).unwrap();
        assert!(!toml.contains("pd-secret"));
        assert!(!toml.contains("goon-secret"));
        assert!(!toml.contains("fd-secret"));
        assert!(toml.contains("[REDACTED]"));
    }

    #[test]
    fn mistyped_keys_get_a_suggestion() {
        let error = parse_key("bunkr.tokn").unwrap_err().to_string();
        assert_eq!(
            error,
            "unknown config key 'bunkr.tokn', did you mean 'bunkr.token'?"
        );
        assert_eq!(
            parse_key("bunkr.token").unwrap(),
            ConfigKey::service("bunkr", EndpointField::Token)
        );
    }

    #[test]
    fn unrelated_keys_have_no_suggestion() {
        let error = parse_key("nonsense").unwrap_err().to_string();
        assert_eq!(error, "unknown config key 'nonsense'");
    }
}
