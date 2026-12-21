//! Generation of the documentation tables.
//!
//! The services and preprocessing tables are derived from [`UploaderId`] and
//! [`STRATEGIES`], so adding a service or strategy updates the docs with
//! `cargo run -p upio --example readme` instead of a manual edit. Each table
//! sits between `BEGIN`/`END` marker comments that [`sync_blocks`] replaces in
//! place.

use crate::preprocess::tools::Tool;
use crate::preprocess::{RuleTrigger, STRATEGIES};
use crate::registry::UploaderId;
use crate::service::{AuthRequirement, FieldRole, ServiceField};
use crate::UploaderCapabilities;

type Render = fn() -> String;

const BLOCKS: &[(&str, Render)] = &[
    ("services", services_table),
    ("strategies", strategies_table),
    ("service_config", service_config_reference),
    ("service_extras", service_extras_table),
];

/// Files synced by the docs command, relative to the repository root, with the
/// generated blocks each file owns.
pub const TARGETS: &[(&str, &[&str])] = &[
    ("README.md", &["services", "service_config"]),
    ("docs/preprocessing.md", &["strategies"]),
    ("docs/library.md", &["service_extras"]),
];

const OPTIONAL_TOKEN_NOTE: &str = "\\* Optional. Anonymous uploads work without auth, however \
                                   some functionality may be locked behind it.";

/// An error produced while syncing documentation.
#[derive(Debug, PartialEq, Eq)]
pub enum DocsError {
    /// A generated block has no `BEGIN` marker.
    MissingBlock(String),
    /// A `BEGIN` marker has no matching `END` marker.
    UnterminatedBlock(String),
}

impl std::fmt::Display for DocsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DocsError::MissingBlock(block) => write!(
                f,
                "missing the '{block}' block; add <!-- BEGIN generated: {block} --> and \
                 <!-- END generated: {block} --> to the document"
            ),
            DocsError::UnterminatedBlock(block) => {
                write!(
                    f,
                    "the '{block}' block has no <!-- END generated: {block} --> marker"
                )
            }
        }
    }
}

impl std::error::Error for DocsError {}

/// Replace every generated block in `text` with the table rendered from the
/// current code.
///
/// Returns an error when a block's markers are missing, since that block would
/// otherwise silently go stale.
pub fn sync(text: &str) -> Result<String, DocsError> {
    let blocks = BLOCKS.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    sync_blocks(text, &blocks)
}

/// Replace the named generated blocks in `text`.
pub fn sync_blocks(text: &str, blocks: &[&str]) -> Result<String, DocsError> {
    let eol = line_ending(text);
    blocks.iter().try_fold(text.to_string(), |text, block| {
        let name = *block;
        let render = BLOCKS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, render)| *render)
            .ok_or_else(|| DocsError::MissingBlock(name.to_string()))?;
        replace_block(&text, name, &render(), eol)
    })
}

/// The services table and, when a service accepts anonymous uploads, the
/// footnote that explains the `Optional*` marker.
pub fn services_table() -> String {
    let mut has_optional_token = false;

    let rows = UploaderId::ALL
        .iter()
        .map(|id| {
            let def = id.def();
            let auth = match def.auth_requirement() {
                AuthRequirement::Required => "Yes",
                AuthRequirement::Optional => {
                    has_optional_token = true;
                    "Optional\\*"
                }
                AuthRequirement::None => "No",
            };

            vec![
                def.display_name.to_string(),
                auth.to_string(),
                yes_no(def.supports_folders()),
                yes_no(def.download.is_some()),
                capabilities_label(id.capabilities()),
            ]
        })
        .collect::<Vec<_>>();

    let mut table = render_table(
        &[
            "Service",
            "Auth Required",
            "Folder / album",
            "Download",
            "Capabilities",
        ],
        &rows,
    );

    if has_optional_token {
        table.push_str("\n\n");
        table.push_str(OPTIONAL_TOKEN_NOTE);
    }

    table
}

/// The preprocessing strategy table, in canonical chain order.
pub fn strategies_table() -> String {
    let rows = STRATEGIES
        .iter()
        .enumerate()
        .map(|(index, strategy)| {
            let def = strategy.def();
            vec![
                (index + 1).to_string(),
                format!("`{}`", def.id),
                trigger_label(def.trigger),
                def.description.to_string(),
                requirements_label(def.tools),
            ]
        })
        .collect::<Vec<_>>();

    render_table(
        &["#", "Strategy", "Trigger", "What it does", "Requirements"],
        &rows,
    )
}

fn service_config_reference() -> String {
    let mut out = String::from(
        "```toml\n\
         [global]\n\
         disabled_uploaders = []\n\
         disabled_downloaders = []\n\n\
         [global.download]\n\
         output_dir = \".\"\n\
         concurrency = 4\n\
         resume = true\n\
         on_conflict = \"rename\"\n\n\
         [preprocess]\n\
         enabled = false",
    );

    for id in UploaderId::ALL {
        let def = id.def();
        if def.fields.is_empty() {
            continue;
        }
        out.push_str("\n\n[");
        out.push_str(def.name);
        out.push(']');
        for field in def.fields {
            out.push('\n');
            out.push_str(field.field.key());
            out.push_str(" = \"\" # ");
            out.push_str(&field_comment(field));
        }
    }

    out.push_str("\n```");
    out
}

fn field_comment(field: &ServiceField) -> String {
    match field.role {
        FieldRole::UploadRequired | FieldRole::UploadOptional | FieldRole::Download => {
            field.help.to_string()
        }
        FieldRole::Folder | FieldRole::Setting => format!("{} Optional.", field.help),
    }
}

fn service_extras_table() -> String {
    let rows = UploaderId::ALL
        .iter()
        .flat_map(|id| {
            let def = id.def();
            if def.extras.is_empty() {
                return vec![vec![
                    def.display_name.to_string(),
                    "-".to_string(),
                    "-".to_string(),
                    "No additional outputs".to_string(),
                ]];
            }
            def.extras
                .iter()
                .map(|extra| {
                    vec![
                        def.display_name.to_string(),
                        format!("`{}`", extra.label),
                        format!("{:?}", extra.kind).to_lowercase(),
                        extra.description.to_string(),
                    ]
                })
                .collect()
        })
        .collect::<Vec<_>>();
    render_table(&["Service", "Label", "Kind", "Description"], &rows)
}

fn replace_block(text: &str, block: &str, content: &str, eol: &str) -> Result<String, DocsError> {
    let begin = format!("<!-- BEGIN generated: {block} -->");
    let end = format!("<!-- END generated: {block} -->");

    let start = text
        .find(&begin)
        .ok_or_else(|| DocsError::MissingBlock(block.to_string()))?;
    let body_start = start + begin.len();
    let body_end = text[body_start..]
        .find(&end)
        .map(|offset| body_start + offset)
        .ok_or_else(|| DocsError::UnterminatedBlock(block.to_string()))?;

    let mut synced = String::with_capacity(text.len() + content.len());
    synced.push_str(&text[..start]);
    synced.push_str(&begin);
    synced.push_str(eol);
    synced.push_str(eol);
    synced.push_str(&content.replace('\n', eol));
    synced.push_str(eol);
    synced.push_str(eol);
    synced.push_str(&end);
    synced.push_str(&text[body_end + end.len()..]);
    Ok(synced)
}

fn line_ending(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    if crlf > lf {
        "\r\n"
    } else {
        "\n"
    }
}

fn render_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let widths = headers
        .iter()
        .enumerate()
        .map(|(column, header)| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .chain(std::iter::once(header.chars().count()))
                .max()
                .unwrap_or(0)
                .max(3)
        })
        .collect::<Vec<_>>();

    let line = |cells: &[String]| {
        let padded = cells
            .iter()
            .enumerate()
            .map(|(column, cell)| format!("{:<width$}", cell, width = widths[column]))
            .collect::<Vec<_>>()
            .join(" | ");
        format!("| {padded} |")
    };

    let header = line(
        &headers
            .iter()
            .map(|header| header.to_string())
            .collect::<Vec<_>>(),
    );
    let separator = line(
        &widths
            .iter()
            .map(|width| "-".repeat(*width))
            .collect::<Vec<_>>(),
    );

    std::iter::once(header)
        .chain(std::iter::once(separator))
        .chain(rows.iter().map(|row| line(row)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn yes_no(value: bool) -> String {
    if value {
        "Yes".to_string()
    } else {
        "No".to_string()
    }
}

fn capabilities_label(capabilities: UploaderCapabilities) -> String {
    if capabilities.accepts_any() {
        return "All".to_string();
    }

    capabilities
        .names()
        .into_iter()
        .map(capitalize)
        .collect::<Vec<_>>()
        .join(", ")
}

fn capitalize(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn trigger_label(trigger: RuleTrigger) -> String {
    match trigger {
        RuleTrigger::Always => "Always",
        RuleTrigger::IfOversized => "If oversized",
    }
    .to_string()
}

fn requirements_label(tools: &[Tool]) -> String {
    if tools.is_empty() {
        return "None (pure Rust)".to_string();
    }

    let names = tools
        .iter()
        .map(|tool| tool.binary())
        .collect::<Vec<_>>()
        .join(" + ");
    format!("{names} on `PATH`")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "\
Intro

<!-- BEGIN generated: services -->
stale
<!-- END generated: services -->

Middle

<!-- BEGIN generated: strategies -->
stale
<!-- END generated: strategies -->

<!-- BEGIN generated: service_config -->
stale
<!-- END generated: service_config -->

<!-- BEGIN generated: service_extras -->
stale
<!-- END generated: service_extras -->

Outro
";

    #[test]
    fn sync_replaces_every_block() {
        let synced = sync(DOC).unwrap();

        assert!(!synced.contains("stale"));
        assert!(synced.contains(&services_table()));
        assert!(synced.contains(&strategies_table()));
        assert!(synced.contains(&service_config_reference()));
        assert!(synced.contains(&service_extras_table()));
        assert!(synced.starts_with("Intro"));
        assert!(synced.ends_with("Outro\n"));
    }

    #[test]
    fn sync_blocks_updates_only_the_named_block() {
        let text = "\
Intro

<!-- BEGIN generated: services -->
stale
<!-- END generated: services -->

Outro
";
        let synced = sync_blocks(text, &["services"]).unwrap();

        assert!(synced.contains(&services_table()));
        assert!(synced.starts_with("Intro"));
        assert!(synced.ends_with("Outro\n"));
    }

    #[test]
    fn sync_is_idempotent() {
        let synced = sync(DOC).unwrap();
        assert_eq!(sync(&synced).unwrap(), synced);
    }

    #[test]
    fn sync_preserves_crlf() {
        let doc = DOC.replace('\n', "\r\n");
        let synced = sync(&doc).unwrap();

        assert!(!synced.replace("\r\n", "").contains('\n'));
        assert_eq!(sync(&synced).unwrap(), synced);
    }

    #[test]
    fn missing_block_is_an_error() {
        assert!(matches!(
            sync("nothing here"),
            Err(DocsError::MissingBlock(_))
        ));
    }

    #[test]
    fn unterminated_block_is_an_error() {
        assert!(matches!(
            sync("<!-- BEGIN generated: services -->\n"),
            Err(DocsError::UnterminatedBlock(_))
        ));
    }

    #[test]
    fn optional_token_services_get_a_footnote() {
        let table = services_table();
        let has_optional = UploaderId::ALL
            .iter()
            .any(|id| id.def().auth_requirement() == AuthRequirement::Optional);

        assert_eq!(table.contains(OPTIONAL_TOKEN_NOTE), has_optional);
    }
}
