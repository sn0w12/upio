use std::time::{Duration, Instant};

use crate::component::Component;
use crate::format;
use crate::style::{self, Screen, Tone};
use crate::tree::{Column, Detail, Entry, Header, Marker, Rule, Section, Summary};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Waiting,
    Running,
    Ok,
    Skipped,
    Planned,
    Failed,
    Notice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Resolving,
    Running,
    Done,
    Failed,
    Notice,
}

#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub detail: String,
    pub message: String,
    pub outcome: Outcome,
    pub bytes: u64,
    pub transferred: u64,
    pub total: u64,
    pub started: Option<Instant>,
    pub duration: Option<Duration>,
}

impl Item {
    pub fn waiting(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
            message: String::new(),
            outcome: Outcome::Waiting,
            bytes: 0,
            transferred: 0,
            total: 0,
            started: None,
            duration: None,
        }
    }

    pub fn notice(message: impl Into<String>) -> Self {
        Self {
            name: String::new(),
            detail: String::new(),
            message: message.into(),
            outcome: Outcome::Notice,
            bytes: 0,
            transferred: 0,
            total: 0,
            started: None,
            duration: None,
        }
    }

    pub fn skipped(name: impl Into<String>, detail: impl Into<String>, bytes: u64) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
            message: String::new(),
            outcome: Outcome::Skipped,
            bytes,
            transferred: bytes,
            total: bytes,
            started: None,
            duration: None,
        }
    }

    pub fn planned(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
            message: String::new(),
            outcome: Outcome::Planned,
            bytes: 0,
            transferred: 0,
            total: 0,
            started: None,
            duration: None,
        }
    }

    pub fn done(&mut self, bytes: u64) {
        self.outcome = Outcome::Ok;
        self.bytes = bytes;
        self.transferred = bytes;
        self.total = bytes;
        self.duration = self.started.map(|started| started.elapsed());
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.outcome = Outcome::Failed;
        self.message = message.into();
        self.duration = self.started.map(|started| started.elapsed());
    }

    fn elapsed(&self) -> Option<Duration> {
        self.duration
            .or_else(|| self.started.map(|started| started.elapsed()))
    }
}

#[derive(Clone)]
pub struct Group {
    pub title: String,
    pub phase: Phase,
    pub items: Vec<Item>,
    pub started: Instant,
    pub duration: Option<Duration>,
}

impl Group {
    pub fn running(title: impl Into<String>, files: &[String]) -> Self {
        Self {
            title: title.into(),
            phase: Phase::Running,
            items: files
                .iter()
                .cloned()
                .map(|file| Item::waiting(file, ""))
                .collect(),
            started: Instant::now(),
            duration: None,
        }
    }

    pub fn resolving(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            phase: Phase::Resolving,
            items: Vec::new(),
            started: Instant::now(),
            duration: None,
        }
    }

    pub fn notice(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            phase: Phase::Notice,
            items: vec![Item::notice(message)],
            started: Instant::now(),
            duration: None,
        }
    }

    pub fn failed(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            phase: Phase::Failed,
            items: vec![Item::notice(message)],
            started: Instant::now(),
            duration: None,
        }
    }

    pub fn finish(&mut self) {
        self.duration = Some(self.started.elapsed());
        self.phase = if self
            .items
            .iter()
            .any(|item| item.outcome == Outcome::Failed)
        {
            Phase::Failed
        } else if self.phase == Phase::Notice {
            Phase::Notice
        } else {
            Phase::Done
        };
    }
}

#[derive(Clone)]
pub struct UploadView {
    pub uploaders: Vec<Group>,
}

#[derive(Clone)]
pub struct DownloadView {
    pub batches: Vec<Group>,
}

pub struct UploadReport<'a> {
    results: &'a [Group],
    live: bool,
}

impl<'a> UploadReport<'a> {
    pub fn new(results: &'a [Group]) -> Self {
        Self {
            results,
            live: false,
        }
    }

    pub fn live(results: &'a [Group]) -> Self {
        Self {
            results,
            live: true,
        }
    }
}

impl Component for UploadReport<'_> {
    fn render(&self, screen: Screen) -> Vec<String> {
        upload_lines(self.results, screen, self.live)
    }
}

pub struct DownloadReport<'a> {
    batches: &'a [Group],
    live: bool,
}

impl<'a> DownloadReport<'a> {
    pub fn new(batches: &'a [Group]) -> Self {
        Self {
            batches,
            live: false,
        }
    }

    pub fn live(batches: &'a [Group]) -> Self {
        Self {
            batches,
            live: true,
        }
    }
}

impl Component for DownloadReport<'_> {
    fn render(&self, screen: Screen) -> Vec<String> {
        download_lines(self.batches, screen, self.live)
    }
}

pub struct MirrorReport<'a> {
    downloads: &'a [Group],
    uploads: &'a [Group],
}

impl<'a> MirrorReport<'a> {
    pub fn new(downloads: &'a [Group], uploads: &'a [Group]) -> Self {
        Self { downloads, uploads }
    }
}

impl Component for MirrorReport<'_> {
    fn render(&self, screen: Screen) -> Vec<String> {
        mirror_lines(self.downloads, self.uploads, screen)
    }
}

pub fn upload_lines(results: &[Group], screen: Screen, live: bool) -> Vec<String> {
    let elapsed = results
        .iter()
        .map(|result| result.started)
        .min()
        .map(|started| started.elapsed())
        .unwrap_or_default();
    let files = unique_files(results);

    let mut lines = Vec::new();
    let files_label = format!("{} {}", files, plural(files, "file", "files"));
    let meta = if results.len() > 1 {
        format!(
            "{files_label} · {} {}",
            results.len(),
            plural(results.len(), "service", "services")
        )
    } else {
        files_label
    };
    lines.extend(Header::new("upload", meta).elapsed(elapsed).render(screen));
    lines.push(String::new());

    let mut budget = budget(screen, live);
    for result in results {
        if budget == 0 {
            break;
        }
        upload_section(&mut lines, result, &result.title, live, screen, &mut budget);
    }

    if !results.is_empty() {
        lines.extend(Rule.render(screen));
    }
    lines.extend(Summary::new(upload_counts(results, live)).render(screen));
    lines
}

pub fn download_lines(batches: &[Group], screen: Screen, live: bool) -> Vec<String> {
    let elapsed = batches
        .iter()
        .map(|batch| batch.started)
        .min()
        .map(|started| started.elapsed())
        .unwrap_or_default();
    let files = batches
        .iter()
        .flat_map(|batch| &batch.items)
        .filter(|item| !item.name.is_empty())
        .count();

    let mut lines = Vec::new();
    let files_label = format!("{} {}", files, plural(files, "file", "files"));
    let meta = if batches.len() > 1 {
        format!(
            "{files_label} · {} {}",
            batches.len(),
            plural(batches.len(), "share", "shares")
        )
    } else {
        files_label
    };
    lines.extend(
        Header::new("download", meta)
            .elapsed(elapsed)
            .render(screen),
    );
    lines.push(String::new());

    let mut budget = budget(screen, live);
    for batch in batches {
        if budget == 0 {
            break;
        }
        download_section(&mut lines, batch, &batch.title, live, screen, &mut budget);
    }

    if !batches.is_empty() {
        lines.extend(Rule.render(screen));
    }
    lines.extend(Summary::new(download_counts(batches, live)).render(screen));
    lines
}

pub fn mirror_lines(downloads: &[Group], uploads: &[Group], screen: Screen) -> Vec<String> {
    let elapsed = downloads
        .iter()
        .map(|batch| batch.started)
        .min()
        .map(|started| started.elapsed())
        .unwrap_or_default();
    let files = downloads
        .iter()
        .flat_map(|batch| &batch.items)
        .filter(|item| !item.name.is_empty())
        .count();
    let files_label = format!("{} {}", files, plural(files, "file", "files"));
    let mut meta = files_label;
    if downloads.len() > 1 {
        meta.push_str(&format!(
            " · {} {}",
            downloads.len(),
            plural(downloads.len(), "share", "shares")
        ));
    }
    if !uploads.is_empty() {
        meta.push_str(&format!(
            " · {} {}",
            uploads.len(),
            plural(uploads.len(), "service", "services")
        ));
    }

    let mut lines = Header::new("mirror", meta).elapsed(elapsed).render(screen);
    lines.push(String::new());
    let mut budget = usize::MAX;

    for download in downloads {
        let title = format!("download · {}", download.title);
        download_section(&mut lines, download, &title, false, screen, &mut budget);
    }

    if !uploads.is_empty() {
        lines.push(format!("  {}", style::paint("↓", Tone::Branch)));
        lines.push(String::new());
        for upload in uploads {
            if budget == 0 {
                break;
            }
            let title = format!("upload · {}", upload.title);
            upload_section(&mut lines, upload, &title, false, screen, &mut budget);
        }
    }

    lines.extend(Rule.render(screen));
    lines.extend(Summary::new(mirror_counts(downloads, uploads)).render(screen));
    lines
}

fn upload_section(
    lines: &mut Vec<String>,
    result: &Group,
    title: &str,
    live: bool,
    screen: Screen,
    budget: &mut usize,
) {
    let entries = result
        .items
        .iter()
        .map(|item| entry_for(item, Kind::Upload, live, screen))
        .collect();
    let section = Section::new(
        title,
        phase_tone(result.phase),
        upload_meta(result, live),
        entries,
    );
    lines.extend(section.render_with_budget(screen, budget));
}

fn download_section(
    lines: &mut Vec<String>,
    batch: &Group,
    title: &str,
    live: bool,
    screen: Screen,
    budget: &mut usize,
) {
    let entries = batch
        .items
        .iter()
        .map(|item| entry_for(item, Kind::Download, live, screen))
        .collect();
    let section = Section::new(
        title,
        phase_tone(batch.phase),
        download_meta(batch, live),
        entries,
    );
    lines.extend(section.render_with_budget(screen, budget));
}

#[derive(Clone, Copy)]
enum Kind {
    Upload,
    Download,
}

fn entry_for(item: &Item, kind: Kind, live: bool, screen: Screen) -> Entry {
    let (glyph, marker_tone) = marker(item);
    if item.name.is_empty() {
        return Entry::message(
            Marker::new(glyph, marker_tone),
            item.message.clone(),
            marker_tone,
        );
    }

    let name_tone = match item.outcome {
        Outcome::Waiting | Outcome::Skipped | Outcome::Planned | Outcome::Ok => Tone::Muted,
        Outcome::Running => Tone::Strong,
        Outcome::Failed => Tone::Bad,
        Outcome::Notice => Tone::Warn,
    };
    let name = match item.outcome {
        Outcome::Skipped => format!("{}  skipped", item.name),
        Outcome::Planned => format!("{}  planned", item.name),
        _ => item.name.clone(),
    };
    let detail = match item.outcome {
        Outcome::Failed => Some(Detail::new(item.message.clone(), Tone::Bad)),
        Outcome::Notice => None,
        _ if item.detail.is_empty() => None,
        _ => Some(Detail::new(
            item.detail.clone(),
            match kind {
                Kind::Upload => Tone::Accent,
                Kind::Download => Tone::Muted,
            },
        )),
    };

    Entry::item(
        Marker::new(glyph, marker_tone),
        name,
        name_tone,
        matches!(kind, Kind::Upload),
        item_columns(item, live, screen),
        detail,
        live,
    )
}

fn item_columns(item: &Item, live: bool, screen: Screen) -> Vec<Column> {
    let wide = screen.width >= 88;
    let medium = screen.width >= 58;
    let narrow = screen.width >= 44;

    let streaming = live
        && matches!(
            item.outcome,
            Outcome::Running | Outcome::Waiting | Outcome::Ok
        );

    if streaming {
        let fraction = if item.total > 0 {
            item.transferred as f64 / item.total as f64
        } else if item.outcome == Outcome::Ok {
            1.0
        } else {
            0.0
        };
        let mut columns = Vec::new();
        if wide {
            columns.push(Column::new(
                style::bar(fraction, 14, Tone::Good),
                14,
                Tone::Plain,
            ));
        }
        if medium {
            columns.push(Column::new(percent(item), 4, Tone::Warn));
        }
        if narrow {
            columns.push(Column::new(bytes_live(item), 16, Tone::Plain));
        }
        if wide {
            columns.push(Column::new(
                item.elapsed().map(format::duration).unwrap_or_default(),
                7,
                Tone::Muted,
            ));
        }
        return columns;
    }

    let mut columns = Vec::new();
    if narrow {
        columns.push(Column::new(bytes_final(item), 9, Tone::Muted));
    }
    if medium {
        columns.push(Column::new(
            item.elapsed().map(format::duration).unwrap_or_default(),
            7,
            Tone::Muted,
        ));
    }
    if wide {
        columns.push(Column::new(rate(item).unwrap_or_default(), 10, Tone::Muted));
    }
    columns
}

fn percent(item: &Item) -> String {
    if item.total == 0 {
        return String::new();
    }
    let percent = (item.transferred as f64 / item.total as f64 * 100.0).round() as u64;
    format!("{percent}%")
}

fn bytes_live(item: &Item) -> String {
    if item.outcome == Outcome::Ok && item.bytes > 0 {
        return format::bytes(item.bytes);
    }
    if item.total > 0 {
        format!(
            "{}/{}",
            format::bytes(item.transferred),
            format::bytes(item.total)
        )
    } else if item.transferred > 0 {
        format::bytes(item.transferred)
    } else {
        String::new()
    }
}

fn bytes_final(item: &Item) -> String {
    let bytes = if item.bytes > 0 {
        item.bytes
    } else {
        item.total
    };
    if bytes > 0 {
        format::bytes(bytes)
    } else {
        String::new()
    }
}

fn rate(item: &Item) -> Option<String> {
    if item.outcome != Outcome::Ok {
        return None;
    }
    let elapsed = item.elapsed()?;
    if elapsed.as_millis() < 500 || item.bytes == 0 {
        return None;
    }
    let bytes_per_second = (item.bytes as f64 / elapsed.as_secs_f64()).round() as u64;
    Some(format!("{}/s", format::bytes(bytes_per_second)))
}

fn marker(item: &Item) -> (String, Tone) {
    match item.outcome {
        Outcome::Waiting => ("[ ]".to_string(), Tone::Muted),
        Outcome::Running => (
            format!(
                "[{}]",
                style::spinner(
                    item.started
                        .map(|started| started.elapsed())
                        .unwrap_or_default()
                )
            ),
            Tone::Warn,
        ),
        Outcome::Ok => ("[√]".to_string(), Tone::Good),
        Outcome::Skipped => ("[-]".to_string(), Tone::Muted),
        Outcome::Planned => ("[·]".to_string(), Tone::Muted),
        Outcome::Failed => ("[×]".to_string(), Tone::Bad),
        Outcome::Notice => ("[!]".to_string(), Tone::Warn),
    }
}

fn phase_tone(phase: Phase) -> Tone {
    match phase {
        Phase::Resolving | Phase::Running | Phase::Notice => Tone::Warn,
        Phase::Done => Tone::Good,
        Phase::Failed => Tone::Bad,
    }
}

fn upload_meta(result: &Group, live: bool) -> String {
    if result.phase == Phase::Notice {
        return String::new();
    }
    let total = result
        .items
        .iter()
        .filter(|item| item.outcome != Outcome::Notice)
        .count();
    let done = result
        .items
        .iter()
        .filter(|item| matches!(item.outcome, Outcome::Ok | Outcome::Failed))
        .count();
    let failed = result
        .items
        .iter()
        .filter(|item| item.outcome == Outcome::Failed)
        .count();
    let elapsed = result.duration.unwrap_or_else(|| result.started.elapsed());

    if live && result.phase == Phase::Running {
        let mut parts = vec![style::paint(format!("{done} of {total}"), Tone::Plain)];
        if failed > 0 {
            parts.push(style::paint(format!("{failed} failed"), Tone::Bad));
        }
        parts.push(style::paint(format::duration(elapsed), Tone::Muted));
        return join(parts);
    }

    let ok = result
        .items
        .iter()
        .filter(|item| item.outcome == Outcome::Ok)
        .count();
    let mut parts = Vec::new();
    if ok > 0 {
        parts.push(style::paint(format!("{ok} uploaded"), Tone::Good));
    }
    if failed > 0 {
        parts.push(style::paint(format!("{failed} failed"), Tone::Bad));
    }
    if parts.is_empty() {
        parts.push(style::paint("no files", Tone::Muted));
    }
    parts.push(style::paint(format::duration(elapsed), Tone::Muted));
    join(parts)
}

fn download_meta(batch: &Group, live: bool) -> String {
    if batch.phase == Phase::Failed
        && batch
            .items
            .iter()
            .all(|item| item.outcome == Outcome::Notice)
    {
        return String::new();
    }
    if batch.phase == Phase::Resolving {
        return style::paint("resolving…", Tone::Warn);
    }

    let total = batch.items.len();
    let done = batch
        .items
        .iter()
        .filter(|item| {
            matches!(
                item.outcome,
                Outcome::Ok | Outcome::Skipped | Outcome::Failed
            )
        })
        .count();
    let failed = batch
        .items
        .iter()
        .filter(|item| item.outcome == Outcome::Failed)
        .count();
    let elapsed = batch.duration.unwrap_or_else(|| batch.started.elapsed());

    if live {
        let mut parts = vec![style::paint(format!("{done} of {total}"), Tone::Plain)];
        if failed > 0 {
            parts.push(style::paint(format!("{failed} failed"), Tone::Bad));
        }
        parts.push(style::paint(format::duration(elapsed), Tone::Muted));
        return join(parts);
    }

    let bytes: u64 = batch
        .items
        .iter()
        .filter(|item| item.outcome == Outcome::Ok)
        .map(|item| item.bytes)
        .sum();
    let mut parts = Vec::new();
    if bytes > 0 {
        parts.push(style::paint(format::bytes(bytes), Tone::Muted));
    }
    parts.push(style::paint(format::duration(elapsed), Tone::Muted));
    join(parts)
}

fn upload_counts(results: &[Group], live: bool) -> Vec<String> {
    let items = || results.iter().flat_map(|result| &result.items);
    counts(
        Tally {
            done: items().filter(|item| item.outcome == Outcome::Ok).count(),
            running: items()
                .filter(|item| item.outcome == Outcome::Running)
                .count(),
            waiting: items()
                .filter(|item| item.outcome == Outcome::Waiting)
                .count(),
            skipped: items()
                .filter(|item| item.outcome == Outcome::Skipped)
                .count(),
            planned: items()
                .filter(|item| item.outcome == Outcome::Planned)
                .count(),
            failed: items()
                .filter(|item| item.outcome == Outcome::Failed)
                .count(),
        },
        live,
        "uploaded",
    )
}

fn download_counts(batches: &[Group], live: bool) -> Vec<String> {
    let items = || batches.iter().flat_map(|batch| &batch.items);
    counts(
        Tally {
            done: items().filter(|item| item.outcome == Outcome::Ok).count(),
            running: items()
                .filter(|item| item.outcome == Outcome::Running)
                .count(),
            waiting: items()
                .filter(|item| item.outcome == Outcome::Waiting)
                .count(),
            skipped: items()
                .filter(|item| item.outcome == Outcome::Skipped)
                .count(),
            planned: items()
                .filter(|item| item.outcome == Outcome::Planned)
                .count(),
            failed: items()
                .filter(|item| item.outcome == Outcome::Failed)
                .count(),
        },
        live,
        "downloaded",
    )
}

fn mirror_counts(downloads: &[Group], uploads: &[Group]) -> Vec<String> {
    let items = || downloads.iter().flat_map(|batch| &batch.items);
    let downloaded = items().filter(|item| item.outcome == Outcome::Ok).count();
    let uploaded = uploads
        .iter()
        .flat_map(|result| &result.items)
        .filter(|item| item.outcome == Outcome::Ok)
        .count();
    let skipped = items()
        .filter(|item| item.outcome == Outcome::Skipped)
        .count();
    let planned = items()
        .filter(|item| item.outcome == Outcome::Planned)
        .count();
    let failed = items()
        .filter(|item| item.outcome == Outcome::Failed)
        .count()
        + uploads
            .iter()
            .flat_map(|result| &result.items)
            .filter(|item| item.outcome == Outcome::Failed)
            .count();

    let mut parts = vec![paint_count(
        downloaded,
        format!("{downloaded} downloaded"),
        Tone::Good,
    )];
    if uploaded > 0 {
        parts.push(paint_count(
            uploaded,
            format!("{uploaded} uploaded"),
            Tone::Good,
        ));
    }
    if planned > 0 {
        parts.push(paint_count(
            planned,
            format!("{planned} planned"),
            Tone::Warn,
        ));
    }
    if skipped > 0 {
        parts.push(paint_count(
            skipped,
            format!("{skipped} skipped"),
            Tone::Muted,
        ));
    }
    parts.push(paint_count(failed, format!("{failed} failed"), Tone::Bad));
    parts
}

struct Tally {
    done: usize,
    running: usize,
    waiting: usize,
    skipped: usize,
    planned: usize,
    failed: usize,
}

fn counts(tally: Tally, live: bool, verb: &str) -> Vec<String> {
    let mut parts = vec![paint_count(
        tally.done,
        format!("{} {verb}", tally.done),
        Tone::Good,
    )];
    if live {
        if tally.running > 0 {
            parts.push(paint_count(
                tally.running,
                format!("{} running", tally.running),
                Tone::Warn,
            ));
        }
        if tally.waiting > 0 {
            parts.push(paint_count(
                tally.waiting,
                format!("{} waiting", tally.waiting),
                Tone::Muted,
            ));
        }
    }
    if tally.planned > 0 {
        parts.push(paint_count(
            tally.planned,
            format!("{} planned", tally.planned),
            Tone::Warn,
        ));
    }
    if tally.skipped > 0 {
        parts.push(paint_count(
            tally.skipped,
            format!("{} skipped", tally.skipped),
            Tone::Muted,
        ));
    }
    parts.push(paint_count(
        tally.failed,
        format!("{} failed", tally.failed),
        Tone::Bad,
    ));
    parts
}

fn paint_count(count: usize, text: String, tone: Tone) -> String {
    if count == 0 {
        style::paint(text, Tone::Muted)
    } else {
        style::paint(text, tone)
    }
}

fn join(parts: Vec<String>) -> String {
    let separator = format!(" {} ", style::paint("·", Tone::Muted));
    parts.join(&separator)
}

fn budget(screen: Screen, live: bool) -> usize {
    if live {
        screen.height.saturating_sub(10)
    } else {
        usize::MAX
    }
}

fn unique_files(results: &[Group]) -> usize {
    let mut seen = std::collections::HashSet::new();
    for item in results.iter().flat_map(|result| &result.items) {
        if !item.name.is_empty() {
            seen.insert(item.name.clone());
        }
    }
    seen.len()
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 {
        one
    } else {
        many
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

    fn upload() -> Group {
        let mut result = Group::running("bunkr", &["clip.mp4".into(), "bad.mp4".into()]);
        result.items[0].detail = "https://bunkr.si/f/abc".into();
        result.items[0].outcome = Outcome::Ok;
        result.items[0].bytes = 12_400_000;
        result.items[0].duration = Some(Duration::from_millis(3100));
        result.items[1].outcome = Outcome::Failed;
        result.items[1].message = "413 Request Entity Too Large".into();
        result.items[1].duration = Some(Duration::from_millis(400));
        result.finish();
        result
    }

    #[test]
    fn upload_report_keeps_the_tree_and_counts() {
        let lines = UploadReport::new(&[upload()]).render(screen()).join("\n");
        assert!(lines.contains("upio upload"));
        assert!(lines.contains("◆ bunkr"));
        assert!(lines.contains("[√] clip.mp4"));
        assert!(lines.contains("[×] bad.mp4"));
        assert!(lines.contains("1 uploaded"));
        assert!(lines.contains("1 failed"));
        assert!(lines.contains("413 Request Entity Too Large"));
    }

    #[test]
    fn narrow_screens_drop_the_optional_columns() {
        let narrow = Screen {
            width: 46,
            height: 24,
        };
        let lines = UploadReport::new(&[upload()]).render(narrow);
        for line in &lines {
            assert!(style::visible_width(line) <= narrow.width);
        }
    }

    #[test]
    fn live_rows_keep_their_detail_line() {
        let mut waiting = Group::running("bunkr", &["clip.mp4".into(), "bad.mp4".into()]);
        let live = UploadReport::live(std::slice::from_ref(&waiting)).render(screen());
        assert_eq!(live.iter().filter(|line| line.contains("→ …")).count(), 2);

        waiting.items[0].done(12_400_000);
        waiting.items[0].detail = "https://bunkr.si/f/abc".into();
        waiting.items[1].fail("413 Request Entity Too Large");
        waiting.finish();
        let final_lines = UploadReport::new(std::slice::from_ref(&waiting)).render(screen());
        assert_eq!(live.len(), final_lines.len());
    }

    #[test]
    fn long_links_stay_whole_in_live_and_final_reports() {
        let url =
            "https://fileditchvids.st/alpha/579fb1498977a4854a2a/CF1334043%20%ED%95%9C%EA%B5%AD.mp4";
        let mut result = Group::running("fileditch", &["clip.mp4".into()]);
        result.items[0].done(1);
        result.items[0].detail = url.into();
        result.finish();
        let narrow = Screen {
            width: 60,
            height: 40,
        };

        let final_report = UploadReport::new(std::slice::from_ref(&result))
            .render(narrow)
            .join("\n");
        assert!(final_report.contains(url));

        let live = UploadReport::live(std::slice::from_ref(&result)).render(narrow);
        let detail = live
            .iter()
            .find(|line| line.contains(url))
            .expect("live report keeps the whole link");
        assert!(style::visible_width(detail) > narrow.width);
    }

    #[test]
    fn live_tree_keeps_the_summary_on_screen() {
        let files = (0..12)
            .map(|index| format!("clip-{index}.mp4"))
            .collect::<Vec<_>>();
        let result = Group::running("bunkr", &files);
        let lines = UploadReport::live(&[result]).render(Screen {
            width: 100,
            height: 24,
        });
        assert!(lines.len() <= 23);
        assert!(lines.last().unwrap().contains("failed"));
    }

    #[test]
    fn mirror_report_joins_both_stages() {
        let mut batch = Group::resolving("pixeldrain: /u/abc");
        batch.items = vec![Item {
            outcome: Outcome::Ok,
            bytes: 400_000_000,
            duration: Some(Duration::from_millis(10_200)),
            ..Item::waiting("clip.mp4", "downloads/clip.mp4")
        }];
        batch.finish();

        let lines = MirrorReport::new(std::slice::from_ref(&batch), &[upload()])
            .render(screen())
            .join("\n");
        assert!(lines.contains("upio mirror"));
        assert!(lines.contains("download · pixeldrain: /u/abc"));
        assert!(lines.contains("upload · bunkr"));
        assert!(lines.contains("↓"));
        assert!(lines.contains("1 downloaded"));
        assert!(lines.contains("1 uploaded"));
    }

    #[test]
    fn mirror_report_lists_every_share() {
        let mut first = Group::resolving("pixeldrain: /u/abc");
        first.items = vec![Item {
            outcome: Outcome::Ok,
            bytes: 10,
            ..Item::waiting("first.mp4", "first.mp4")
        }];
        first.finish();
        let mut second = Group::resolving("gofile: /d/def");
        second.items = vec![Item {
            outcome: Outcome::Ok,
            bytes: 20,
            ..Item::waiting("second.mp4", "second.mp4")
        }];
        second.finish();

        let lines = MirrorReport::new(&[first, second], &[upload()])
            .render(screen())
            .join("\n");
        assert!(lines.contains("2 files"));
        assert!(lines.contains("2 shares"));
        assert!(lines.contains("download · pixeldrain: /u/abc"));
        assert!(lines.contains("download · gofile: /d/def"));
    }

    #[test]
    fn download_report_marks_skips_and_totals() {
        let mut batch = Group::resolving("pixeldrain: /u/abc");
        batch.items = vec![
            Item {
                outcome: Outcome::Ok,
                bytes: 400_000_000,
                ..Item::waiting("clip.mp4", "downloads/clip.mp4")
            },
            Item::skipped("big.zip", "downloads/big.zip", 12_000_000),
        ];
        batch.items[0].duration = Some(Duration::from_millis(10_200));
        batch.finish();

        let lines = DownloadReport::new(&[batch]).render(screen()).join("\n");
        assert!(lines.contains("2 files"));
        assert!(lines.contains("[√] clip.mp4"));
        assert!(lines.contains("skipped"));
        assert!(lines.contains("1 downloaded"));
        assert!(lines.contains("1 skipped"));
        assert!(lines.contains("400.0 MB"));
    }
}
