use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;
use upio_core::error::UploadError;
use upio_core::extras::{FILE_ID, SLUG, THUMBNAIL};
use upio_core::filesize::FileSize;
use upio_core::http::{map_reqwest_error, parse_json_response, tracked_file_part};
use upio_core::service::{
    BuildError, DownloadDef, EndpointField, ServiceDef, ServiceExtra, ServiceField,
};
use upio_core::types::{
    BoxedUploader, UploadResult, Uploader, UploaderCapabilities, UploaderEndpointConfig,
};

#[cfg(feature = "download")]
mod download;

#[cfg(feature = "download")]
pub use download::FilesterDownloader;

#[derive(Deserialize)]
struct FilesterResponse {
    success: bool,
    message: String,
    slug: String,
    url: Option<String>,
    file_id: Option<i64>,
    thumbnail_url: Option<String>,
}

fn absolute_url(value: String) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.starts_with("http://") || value.starts_with("https://") {
        return Some(value.to_string());
    }
    if value.starts_with('/') {
        return Some(format!("https://filester.me{value}"));
    }
    Some(format!("https://filester.me/{value}"))
}

fn parse_upload_response(
    raw_response: Value,
    status_code: u16,
) -> Result<UploadResult, UploadError> {
    let parsed: FilesterResponse =
        serde_json::from_value(raw_response.clone()).map_err(|error| UploadError {
            message: format!("invalid Filester response: {error}"),
            status_code: Some(status_code),
        })?;

    if !parsed.success {
        return Err(UploadError {
            message: format!(
                "Filester returned unsuccessful response: {}",
                parsed.message
            ),
            status_code: Some(status_code),
        });
    }

    let slug = parsed.slug.trim().to_string();
    let canonical = parsed
        .url
        .filter(|url| !url.trim().is_empty())
        .or_else(|| (!slug.is_empty()).then(|| format!("https://filester.me/d/{slug}")))
        .ok_or_else(|| UploadError {
            message: "filester response did not include a file URL".to_string(),
            status_code: Some(status_code),
        })?;

    let mut result = UploadResult::new(canonical).with_raw_response(raw_response);
    if let Some(thumbnail) = parsed.thumbnail_url.and_then(absolute_url) {
        result = result.with_link(THUMBNAIL, thumbnail);
    }
    if !slug.is_empty() {
        result = result.with_text(SLUG, slug);
    }
    if let Some(file_id) = parsed.file_id {
        result = result.with_text(FILE_ID, file_id.to_string());
    }
    Ok(result)
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct FilesterFolderListResponse {
    success: bool,
    data: Option<Vec<FilesterFolder>>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct FilesterFolder {
    id: String,
    name: String,
    public: bool,
    file_count: i32,
    created_at: String,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct FilesterFolderCreateResponse {
    success: bool,
    message: String,
    data: Option<FilesterFolderCreateData>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct FilesterFolderCreateData {
    identifier: String,
}

/// Filester.me uploader.
///
/// Construction is synchronous; a token is optional. Use [`FilesterUploader::new`]
/// for anonymous uploads or [`FilesterUploader::with_token`] when you need
/// authenticated features such as folder management. A token can also be
/// supplied per-call via [`UploaderEndpointConfig::token`].
pub struct FilesterUploader {
    client: Client,
    api_key: Option<String>,
}

impl FilesterUploader {
    pub const NAME: &str = "filester";
    pub const CAPABILITIES: UploaderCapabilities = UploaderCapabilities::any();
    pub const MAX_FILE_SIZE: FileSize = FileSize::from_gb(10);

    /// Create an uploader without a token. Supply one via
    /// [`FilesterUploader::with_token`] or the upload config.
    pub fn new() -> Self {
        Self {
            client: Client::new(),
            api_key: None,
        }
    }

    pub fn with_token(token: &str) -> Self {
        Self {
            client: Client::new(),
            api_key: Some(token.to_string()),
        }
    }

    async fn find_folder(
        &self,
        api_key: &str,
        folder_name: &str,
    ) -> Result<Option<String>, UploadError> {
        let resp = self
            .client
            .get("https://u1.filester.me/api/v1/folders")
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", api_key),
            )
            .send()
            .await
            .map_err(map_reqwest_error)?;

        let status_code = resp.status().as_u16();
        let folder_resp: FilesterFolderListResponse =
            resp.json().await.map_err(|e| UploadError {
                message: e.to_string(),
                status_code: Some(status_code),
            })?;

        if !folder_resp.success {
            return Err(UploadError {
                message: "Filester returned unsuccessful response when listing folders".to_string(),
                status_code: Some(status_code),
            });
        }

        for f in folder_resp.data.unwrap_or_default() {
            if f.name.eq_ignore_ascii_case(folder_name) {
                return Ok(Some(f.id));
            }
        }

        Ok(None)
    }

    async fn create_folder(&self, api_key: &str, folder_name: &str) -> Result<String, UploadError> {
        let resp = self
            .client
            .post("https://u1.filester.me/api/v1/folder")
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", api_key),
            )
            .json(&serde_json::json!({ "name": folder_name, "public": 1 }))
            .send()
            .await
            .map_err(map_reqwest_error)?;

        let status_code = resp.status().as_u16();
        let parsed: FilesterFolderCreateResponse = resp.json().await.map_err(|e| UploadError {
            message: e.to_string(),
            status_code: Some(status_code),
        })?;

        if !parsed.success {
            return Err(UploadError {
                message: format!(
                    "failed to create folder '{}': {}",
                    folder_name, parsed.message
                ),
                status_code: Some(status_code),
            });
        }

        parsed
            .data
            .and_then(|d| {
                if d.identifier.trim().is_empty() {
                    None
                } else {
                    Some(d.identifier)
                }
            })
            .ok_or_else(|| UploadError {
                message: format!(
                    "filester response did not include an identifier for folder '{}'",
                    folder_name
                ),
                status_code: Some(status_code),
            })
    }
}

impl Default for FilesterUploader {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Uploader for FilesterUploader {
    async fn upload_file_with_progress(
        &self,
        file_path: &str,
        config: &UploaderEndpointConfig,
        progress: Option<upio_core::http::UploadProgress>,
    ) -> Result<UploadResult, UploadError> {
        let part = tracked_file_part(file_path, progress.as_ref()).await?;
        let form = reqwest::multipart::Form::new().part("file", part);
        let mut req = self
            .client
            .post("https://u1.filester.me/api/v1/upload")
            .multipart(form);

        if let Some(folder_id) = &config.folder_id {
            req = req.header("X-Folder-ID", folder_id);
        }
        let api_key = config.token.as_ref().or(self.api_key.as_ref());
        if let Some(key) = api_key {
            req = req.header(reqwest::header::AUTHORIZATION, format!("Bearer {}", key));
        }

        let response = req.send().await.map_err(map_reqwest_error)?;
        let (status_code, raw_response) = parse_json_response(response).await?;
        parse_upload_response(raw_response, status_code)
    }

    async fn get_or_create_folder(
        &self,
        folder_name: &str,
        config: &UploaderEndpointConfig,
    ) -> Result<Option<String>, UploadError> {
        let key = config
            .token
            .as_ref()
            .or(self.api_key.as_ref())
            .ok_or_else(|| UploadError {
                message: "no filester API key set".to_string(),
                status_code: None,
            })?;

        if let Some(id) = self.find_folder(key, folder_name).await? {
            return Ok(Some(id));
        }

        self.create_folder(key, folder_name).await.map(Some)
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
const DOWNLOAD: Option<DownloadDef> = Some(download::FILESTER_DOWNLOAD);
#[cfg(not(feature = "download"))]
const DOWNLOAD: Option<DownloadDef> = None;

const FIELDS: &[ServiceField] = &[
    ServiceField::upload_optional(
        EndpointField::Token,
        "Account token",
        "Optional account token",
        "Optional. Used for authenticated API access.",
    ),
    ServiceField::download(
        EndpointField::LinkPassword,
        "Download link password",
        "Folder password",
        "Unlocks password-protected folders. A ?password= on a link takes precedence.",
    ),
    ServiceField::folder(
        EndpointField::FolderId,
        "Folder ID",
        "Optional folder id",
        "Default folder for uploads. Commands can target another folder with --folder-id or --folder-name.",
    ),
];

const EXTRAS: &[ServiceExtra] = &[
    ServiceExtra::url(THUMBNAIL, "Thumbnail image for the uploaded file"),
    ServiceExtra::text(SLUG, "Share slug for the uploaded file"),
    ServiceExtra::text(FILE_ID, "Numeric identifier of the uploaded file"),
];

pub static FILESTER_SERVICE: ServiceDef = ServiceDef {
    name: FilesterUploader::NAME,
    display_name: "Filester.me",
    crate_name: env!("CARGO_PKG_NAME"),
    fields: FIELDS,
    extras: EXTRAS,
    capabilities: FilesterUploader::CAPABILITIES,
    max_file_size: FilesterUploader::MAX_FILE_SIZE,
    build,
    download: DOWNLOAD,
};

fn build(config: &UploaderEndpointConfig) -> Result<BoxedUploader, BuildError> {
    Ok(Box::new(match config.token.as_deref() {
        Some(token) => FilesterUploader::with_token(token),
        None => FilesterUploader::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use upio_core::types::UploadExtra;

    #[test]
    fn upload_response_uses_returned_url_and_thumbnail() {
        let json = serde_json::json!({
            "success": true,
            "message": "File uploaded successfully",
            "slug": "aBcDeFg",
            "url": "https://filester.me/d/aBcDeFg",
            "file_id": 12345,
            "thumbnail_url": "/t/thumb-uuid"
        });
        let result = parse_upload_response(json, 200).unwrap();
        assert_eq!(result.urls, vec!["https://filester.me/d/aBcDeFg"]);
        assert_eq!(
            result.extras,
            vec![
                UploadExtra::url(THUMBNAIL, "https://filester.me/t/thumb-uuid"),
                UploadExtra::text(SLUG, "aBcDeFg"),
                UploadExtra::text(FILE_ID, "12345"),
            ]
        );
    }

    #[test]
    fn upload_response_falls_back_to_slug_when_url_is_missing() {
        let json = serde_json::json!({
            "success": true,
            "message": "File uploaded successfully",
            "slug": "aBcDeFg"
        });
        let result = parse_upload_response(json, 200).unwrap();
        assert_eq!(result.urls, vec!["https://filester.me/d/aBcDeFg"]);
        assert_eq!(result.extras, vec![UploadExtra::text(SLUG, "aBcDeFg")]);
    }
}
