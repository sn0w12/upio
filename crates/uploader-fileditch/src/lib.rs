use async_trait::async_trait;
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use upio_core::error::UploadError;
use upio_core::extras::{EMBED, FILENAME, SIZE};
use upio_core::filesize::FileSize;
use upio_core::http::counted_file_stream;
use upio_core::http::{file_name_from_path, map_io_error, map_reqwest_error, parse_json_response};
use upio_core::service::{
    BuildError, DownloadDef, EndpointField, ServiceDef, ServiceExtra, ServiceField,
};
use upio_core::types::{
    BoxedUploader, UploadResult, Uploader, UploaderCapabilities, UploaderEndpointConfig,
};

#[cfg(feature = "download")]
mod download;

#[cfg(feature = "download")]
pub use download::FileditchDownloader;

#[derive(Deserialize)]
struct FileditchResponse {
    success: bool,
    url: String,
    filename: Option<String>,
    size: Option<u64>,
}

#[derive(Deserialize)]
struct FileditchErrorResponse {
    error: String,
}

fn parse_upload_response(
    raw_response: Value,
    status_code: u16,
) -> Result<UploadResult, UploadError> {
    if let Ok(err) = serde_json::from_value::<FileditchErrorResponse>(raw_response.clone()) {
        return Err(UploadError {
            message: err.error,
            status_code: Some(status_code),
        });
    }

    let parsed: FileditchResponse =
        serde_json::from_value(raw_response.clone()).map_err(|e| UploadError {
            message: format!("invalid fileditch response: {}", e),
            status_code: Some(status_code),
        })?;

    if !parsed.success {
        return Err(UploadError {
            message: "fileditch returned unsuccessful response".to_string(),
            status_code: Some(status_code),
        });
    }

    if parsed.url.trim().is_empty() {
        return Err(UploadError {
            message: "fileditch upload succeeded but no file URL was returned".to_string(),
            status_code: Some(status_code),
        });
    }

    let mut result = UploadResult::new(parsed.url.clone()).with_raw_response(raw_response);
    if let Some(embed) = embed_url(&parsed.url) {
        result = result.with_link(EMBED, embed);
    }
    if let Some(filename) = parsed.filename.filter(|name| !name.trim().is_empty()) {
        result = result.with_text(FILENAME, filename);
    }
    if let Some(size) = parsed.size {
        result = result.with_text(SIZE, size.to_string());
    }
    Ok(result)
}

fn embed_url(url: &str) -> Option<String> {
    let mut parsed = reqwest::Url::parse(url).ok()?;
    if !parsed.path().to_ascii_lowercase().ends_with(".mp4") {
        return None;
    }
    parsed.set_scheme("https").ok()?;
    parsed.set_host(Some("embedditch.st")).ok()?;
    parsed.set_port(None).ok()?;
    Some(parsed.to_string())
}

/// Fileditch.com uploader.
///
/// Construction is synchronous; a login token is optional. Use
/// [`FileditchUploader::new`] for anonymous uploads or
/// [`FileditchUploader::with_token`] to list uploads in an account. A token can
/// also be supplied per-call via [`UploaderEndpointConfig::token`].
pub struct FileditchUploader {
    client: Client,
    token: Option<String>,
}

impl FileditchUploader {
    pub const NAME: &str = "fileditch";
    pub const CAPABILITIES: UploaderCapabilities = UploaderCapabilities::any();
    pub const MAX_FILE_SIZE: FileSize = FileSize::from_gb(25);

    /// Create an uploader without a token. Supply one via
    /// [`FileditchUploader::with_token`] or the upload config.
    pub fn new() -> Self {
        Self {
            client: Client::new(),
            token: None,
        }
    }

    /// Create an uploader that authenticates with a login token.
    pub fn with_token(token: &str) -> Self {
        Self {
            client: Client::new(),
            token: Some(token.to_string()),
        }
    }
}

impl Default for FileditchUploader {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Uploader for FileditchUploader {
    async fn upload_file_with_progress(
        &self,
        file_path: &str,
        config: &UploaderEndpointConfig,
        progress: Option<upio_core::http::UploadProgress>,
    ) -> Result<UploadResult, UploadError> {
        let file_name = file_name_from_path(file_path);

        let file = tokio::fs::File::open(file_path)
            .await
            .map_err(map_io_error)?;
        let file_size = file.metadata().await.map_err(map_io_error)?;

        if file_size.len() == 0 {
            return Err(UploadError {
                message: "empty files are not accepted".to_string(),
                status_code: Some(400),
            });
        }

        let total = file_size.len();
        let body = reqwest::Body::wrap_stream(counted_file_stream(file, total, progress));

        let mut request = self
            .client
            .post("https://new.fileditch.com/upload.php")
            .query(&[("filename", file_name.as_str())])
            .header(CONTENT_TYPE, "application/octet-stream")
            .header(CONTENT_LENGTH, file_size.len().to_string());

        if let Some(token) = config.token.as_deref().or(self.token.as_deref()) {
            request = request.header(AUTHORIZATION, format!("Bearer {}", token));
        }

        let response = request.body(body).send().await.map_err(map_reqwest_error)?;

        let (status_code, raw_response) = parse_json_response(response).await?;
        parse_upload_response(raw_response, status_code)
    }

    fn name(&self) -> &str {
        Self::NAME
    }

    fn capabilities(&self) -> UploaderCapabilities {
        Self::CAPABILITIES
    }

    fn max_file_size(&self) -> FileSize {
        Self::MAX_FILE_SIZE
    }

    async fn is_ready(&self) -> bool {
        true
    }
}

#[cfg(feature = "download")]
const DOWNLOAD: Option<DownloadDef> = Some(download::FILEDITCH_DOWNLOAD);
#[cfg(not(feature = "download"))]
const DOWNLOAD: Option<DownloadDef> = None;

const FIELDS: &[ServiceField] = &[ServiceField::upload_optional(
    EndpointField::Token,
    "Login token",
    "Optional Fileditch login token",
    "Optional. Uploads made with it are listed in your account.",
)];

const EXTRAS: &[ServiceExtra] = &[
    ServiceExtra::url(EMBED, "Embeddable player URL for .mp4 uploads"),
    ServiceExtra::text(FILENAME, "Stored filename returned by the upload"),
    ServiceExtra::text(SIZE, "File size in bytes"),
];

pub static FILEDITCH_SERVICE: ServiceDef = ServiceDef {
    name: FileditchUploader::NAME,
    display_name: "Fileditch",
    crate_name: env!("CARGO_PKG_NAME"),
    fields: FIELDS,
    extras: EXTRAS,
    capabilities: FileditchUploader::CAPABILITIES,
    max_file_size: FileditchUploader::MAX_FILE_SIZE,
    build,
    download: DOWNLOAD,
};

fn build(config: &UploaderEndpointConfig) -> Result<BoxedUploader, BuildError> {
    Ok(Box::new(match config.token.as_deref() {
        Some(token) => FileditchUploader::with_token(token),
        None => FileditchUploader::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use upio_core::types::UploadExtra;

    #[test]
    fn mp4_uploads_include_an_embed_link() {
        let json = serde_json::json!({
            "success": true,
            "url": "https://fileditchvids.st/alpha27/a3f9c1b2d4e5f6071829/yourfile.mp4",
            "filename": "yourfile.mp4",
            "size": 104857600
        });
        let result = parse_upload_response(json, 200).unwrap();
        assert_eq!(
            result.urls,
            vec!["https://fileditchvids.st/alpha27/a3f9c1b2d4e5f6071829/yourfile.mp4"]
        );
        assert_eq!(
            result.extras,
            vec![
                UploadExtra::url(
                    EMBED,
                    "https://embedditch.st/alpha27/a3f9c1b2d4e5f6071829/yourfile.mp4"
                ),
                UploadExtra::text(FILENAME, "yourfile.mp4"),
                UploadExtra::text(SIZE, "104857600"),
            ]
        );
    }

    #[test]
    fn non_mp4_uploads_have_no_embed_link() {
        let json = serde_json::json!({
            "success": true,
            "url": "https://itsfileditchfiles.st/balpha0/b7e2d1c0a9f8e7d6c5b4/notes.txt",
            "filename": "notes.txt",
            "size": 2048
        });
        let result = parse_upload_response(json, 200).unwrap();
        assert!(result.link(EMBED).is_none());
        assert_eq!(
            result.extras,
            vec![
                UploadExtra::text(FILENAME, "notes.txt"),
                UploadExtra::text(SIZE, "2048"),
            ]
        );
    }
}
