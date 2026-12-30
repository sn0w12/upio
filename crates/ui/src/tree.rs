use std::time::Duration;

use crate::component::Component;
use crate::format;
use crate::style::{self, Screen, Tone};

pub struct Header {
    command: String,
    meta: String,
    right: Option<(String, Tone, bool)>,
}

impl Header {
    pub fn new(command: impl Into<String>, meta: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            meta: meta.into(),
            right: None,
        }
    }

    pub fn elapsed(mut self, elapsed: Duration) -> Self {
        self.right = Some((format::duration(elapsed), Tone::Plain, false));
        self
    }

    pub fn right(mut self, text: impl Into<String>, tone: Tone) -> Self {
        self.right = Some((text.into(), tone, false));
        self
    }

    pub fn right_tail(mut self, text: impl Into<String>, tone: Tone) -> Self {
        self.right = Some((text.into(), tone, true));
        self
    }
}

impl Component for Header {
    fn render(&self, screen: Screen) -> Vec<String> {
        let mut left = format!(
            "  {} {}",
            style::paint("upio", Tone::Strong),
            style::paint(&self.command, Tone::Plain),
        );
        if !self.meta.is_empty() {
            left.push_str(&format!(
                " {}",
                style::paint(format!("· {}", self.meta), Tone::Muted)
            ));
        }
        let line = match &self.right {
            None => style::spread(left, String::new(), screen.width),
            Some((text, tone, tail)) => {
                if *tail {
                    let room = screen
                        .width
                        .saturating_sub(style::visible_width(&left) + 2)
                        .max(1);
                    let shown = style::paint(style::truncate_tail(text, room), *tone);
                    style::spread(left, shown, screen.width)
                } else {
                    let styled = style::paint(text, *tone);
                    style::spread(left, styled, screen.width)
                }
            }
        };
        vec![line]
    }
}

pub struct Rule;

impl Component for Rule {
    fn render(&self, screen: Screen) -> Vec<String> {
        vec![format!("  {}", style::rule(screen.width.saturating_sub(4)))]
    }
}

#[derive(Clone, Debug)]
pub struct Marker {
    pub glyph: String,
    pub tone: Tone,
}

impl Marker {
    pub fn new(glyph: impl Into<String>, tone: Tone) -> Self {
        Self {
            glyph: glyph.into(),
            tone,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnAlign {
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub text: String,
    pub width: usize,
    pub tone: Tone,
    pub align: ColumnAlign,
}

impl Column {
    pub fn new(text: impl Into<String>, width: usize, tone: Tone) -> Self {
        Self {
            text: text.into(),
            width,
            tone,
            align: ColumnAlign::Right,
        }
    }

    pub fn left(text: impl Into<String>, width: usize, tone: Tone) -> Self {
        Self {
            text: text.into(),
            width,
            tone,
            align: ColumnAlign::Left,
        }
    }

    fn render(&self) -> (String, usize) {
        let text = style::truncate(&self.text, self.width);
        let painted = style::paint(&text, self.tone);
        let cell = match self.align {
            ColumnAlign::Left => style::pad_right(&painted, self.width),
            ColumnAlign::Right => style::pad_left(&painted, self.width),
        };
        (format!("  {cell}"), self.width + 2)
    }
}

#[derive(Clone, Debug)]
pub struct Detail {
    pub text: String,
    pub tone: Tone,
}

impl Detail {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

#[derive(Clone, Debug)]
pub enum EntryKind {
    Message {
        text: String,
        tone: Tone,
    },
    Item {
        label: String,
        tone: Tone,
        tail: bool,
        columns: Vec<Column>,
        detail: Option<Detail>,
        placeholder: bool,
        compact: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Entry {
    marker: Marker,
    kind: EntryKind,
    last: bool,
}

impl Entry {
    pub fn message(marker: Marker, text: impl Into<String>, tone: Tone) -> Self {
        Self {
            marker,
            kind: EntryKind::Message {
                text: text.into(),
                tone,
            },
            last: true,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn item(
        marker: Marker,
        label: impl Into<String>,
        tone: Tone,
        tail: bool,
        columns: Vec<Column>,
        detail: Option<Detail>,
        placeholder: bool,
    ) -> Self {
        Self {
            marker,
            kind: EntryKind::Item {
                label: label.into(),
                tone,
                tail,
                columns,
                detail,
                placeholder,
                compact: false,
            },
            last: true,
        }
    }

    pub fn last(mut self, last: bool) -> Self {
        self.last = last;
        self
    }

    pub fn compact(mut self) -> Self {
        if let EntryKind::Item { compact, .. } = &mut self.kind {
            *compact = true;
        }
        self
    }

    fn render_at(&self, last: bool, screen: Screen) -> (Vec<String>, usize) {
        let connector = if last { style::ELBOW } else { style::TEE };
        let prefix = format!("  {} ", style::paint(connector, Tone::Branch));
        let wrap = screen.width + 1;

        match &self.kind {
            EntryKind::Message { text, tone } => {
                let line = format!(
                    "{prefix}{} {}",
                    style::paint(&self.marker.glyph, self.marker.tone),
                    style::paint(text, *tone)
                );
                let rows = style::rows(&line, wrap);
                (vec![line], rows)
            }
            EntryKind::Item {
                label,
                tone,
                tail,
                columns,
                detail,
                placeholder,
                compact,
            } => {
                let columns = columns
                    .iter()
                    .map(Column::render)
                    .collect::<Vec<(String, usize)>>();
                let fixed = style::visible_width(&prefix) + 4;
                let columns_width: usize = columns.iter().map(|(_, width)| width).sum();
                let name_width = screen.width.saturating_sub(fixed + columns_width).max(1);
                let label = if *tail {
                    style::truncate_tail(label, name_width)
                } else {
                    style::truncate(label, name_width)
                };
                let mut line = format!(
                    "{prefix}{} ",
                    style::paint(&self.marker.glyph, self.marker.tone)
                );
                line.push_str(&style::paint(&label, *tone));
                if !*compact {
                    line.push_str(
                        &" ".repeat(name_width.saturating_sub(style::visible_width(&label))),
                    );
                }
                for (column, _) in columns {
                    line.push_str(&column);
                }

                let continuation = if last {
                    "         ".to_string()
                } else {
                    format!("  {}      ", style::paint(style::PIPE, Tone::Branch))
                };

                if let Some(detail) = detail.as_ref().filter(|detail| !detail.text.is_empty()) {
                    let detail_line = format!(
                        "{continuation}{}",
                        style::paint(format!("→ {}", detail.text), detail.tone)
                    );
                    let rows = 1 + style::rows(&detail_line, wrap);
                    return (vec![line, detail_line], rows);
                }
                if *placeholder {
                    let detail_line = format!("{continuation}{}", style::paint("→ …", Tone::Muted));
                    return (vec![line, detail_line], 2);
                }
                (vec![line], 1)
            }
        }
    }
}

impl Component for Entry {
    fn render(&self, screen: Screen) -> Vec<String> {
        self.render_at(self.last, screen).0
    }
}

pub struct Section {
    pub title: String,
    pub tone: Tone,
    pub meta: String,
    pub entries: Vec<Entry>,
    pub overflow_noun: String,
}

impl Section {
    pub fn new(
        title: impl Into<String>,
        tone: Tone,
        meta: impl Into<String>,
        entries: Vec<Entry>,
    ) -> Self {
        Self {
            title: title.into(),
            tone,
            meta: meta.into(),
            entries,
            overflow_noun: "file".to_string(),
        }
    }

    pub fn render_with_budget(&self, screen: Screen, budget: &mut usize) -> Vec<String> {
        let left = format!(
            "  {} {}",
            style::paint(style::ROOT, self.tone),
            style::paint(&self.title, Tone::Strong)
        );
        let mut lines = vec![style::spread(left, self.meta.clone(), screen.width)];
        *budget = budget.saturating_sub(1);

        let mut omitted = 0;
        for (index, entry) in self.entries.iter().enumerate() {
            if *budget == 0 {
                omitted += 1;
                continue;
            }
            let last = index + 1 == self.entries.len();
            let (entry_lines, rows) = entry.render_at(last, screen);
            lines.extend(entry_lines);
            *budget = budget.saturating_sub(rows);
        }
        if omitted > 0 {
            lines.push(format!(
                "       {}",
                style::paint(
                    format!(
                        "… {omitted} more {}{}",
                        self.overflow_noun,
                        if omitted == 1 { "" } else { "s" }
                    ),
                    Tone::Muted
                )
            ));
        }
        lines.push(String::new());
        lines
    }
}

impl Component for Section {
    fn render(&self, screen: Screen) -> Vec<String> {
        let mut budget = usize::MAX;
        self.render_with_budget(screen, &mut budget)
    }
}

pub struct Summary {
    pub parts: Vec<String>,
}

impl Summary {
    pub fn new(parts: Vec<String>) -> Self {
        Self { parts }
    }
}

impl Component for Summary {
    fn render(&self, screen: Screen) -> Vec<String> {
        let separator = format!(" {} ", style::paint("·", Tone::Muted));
        let text = self.parts.join(&separator);
        vec![style::spread(
            format!("  {text}"),
            String::new(),
            screen.width,
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            width: 100,
            height: 40,
        }
    }

    #[test]
    fn header_keeps_time_on_the_right() {
        let line = Header::new("upload", "2 files")
            .elapsed(Duration::from_millis(1500))
            .render(screen())
            .join("");
        assert!(line.contains("upio upload · 2 files"));
        assert!(line.ends_with("1.5s"));
    }

    #[test]
    fn header_truncates_tail_paths() {
        let line = Header::new("config", "")
            .right_tail("/very/long/path/to/config.toml", Tone::Muted)
            .render(Screen {
                width: 40,
                height: 20,
            })
            .join("");
        assert!(style::visible_width(&line) <= 40);
        assert!(line.contains("config.toml"));
    }

    #[test]
    fn entries_use_the_tree_connectors() {
        let entries = vec![
            Entry::item(
                Marker::new("[√]", Tone::Good),
                "clip.mp4",
                Tone::Muted,
                true,
                vec![Column::new("10.0 MB", 9, Tone::Muted)],
                Some(Detail::new("https://example.test/f/1", Tone::Accent)),
                false,
            )
            .last(false),
            Entry::item(
                Marker::new("[×]", Tone::Bad),
                "bad.mp4",
                Tone::Bad,
                true,
                vec![],
                Some(Detail::new("413", Tone::Bad)),
                false,
            ),
        ];
        let section = Section::new("bunkr", Tone::Good, "2 uploaded", entries);
        let text = section.render(screen()).join("\n");
        assert!(text.contains("◆ bunkr"));
        assert!(text.contains("├─ [√] clip.mp4"));
        assert!(text.contains("└─ [×] bad.mp4"));
        assert!(text.contains("→ https://example.test/f/1"));
    }

    #[test]
    fn sections_indent_under_parent_nodes() {
        let entries = vec![Entry::message(
            Marker::new("[!]", Tone::Warn),
            "disabled uploader",
            Tone::Warn,
        )];
        let section = Section::new("filester", Tone::Warn, "", entries);
        let text = section.render(screen()).join("\n");
        assert!(text.contains("◆ filester"));
        assert!(text.contains("└─ [!] disabled uploader"));
    }

    #[test]
    fn summary_joins_parts_with_dots() {
        let line = Summary::new(vec!["2 uploaded".to_string(), "1 failed".to_string()])
            .render(screen())
            .join("");
        assert!(line.contains("2 uploaded · 1 failed"));
    }
}
