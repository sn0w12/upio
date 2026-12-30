use std::path::Path;

use upio::UploadExtra;

pub fn upload_detail(urls: &[String], extras: &[UploadExtra]) -> String {
    let mut parts = urls.to_vec();
    parts.extend(
        extras
            .iter()
            .map(|extra| format!("{}: {}", extra.label, extra.value)),
    );
    parts.join(" · ")
}

pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_detail_lists_canonical_and_extras() {
        let urls = vec!["https://example.test/u/1".to_string()];
        let extras = vec![
            upio::UploadExtra::url("1080p", "https://example.test/1080.mp4"),
            upio::UploadExtra::url("direct", "https://example.test/api/file/1"),
            upio::UploadExtra::text("filename", "clip.mp4"),
        ];
        assert_eq!(
            upload_detail(&urls, &extras),
            "https://example.test/u/1 · 1080p: https://example.test/1080.mp4 · direct: https://example.test/api/file/1 · filename: clip.mp4"
        );
    }
}
