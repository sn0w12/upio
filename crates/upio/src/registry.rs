//! Catalog of the uploaders compiled into this crate.
//!
//! Every service's facts and constructor live in its own uploader crate as a
//! [`ServiceDef`]. This module only lists the enabled services and resolves
//! names to handles; adding an uploader touches one line here.

use std::fmt;
use std::hash::{Hash, Hasher};

use upio_core::filesize::FileSize;
use upio_core::types::{UploaderCapabilities, UploaderEndpointConfig};
use upio_core::{BoxedDownloader, BoxedUploader, DownloadDef, UploadError};

pub use upio_core::{BuildError, ServiceDef, ServiceExtra, ServiceSchema};

/// Configuration schemas for every compiled-in service, in registry order.
pub fn service_schemas() -> Vec<ServiceSchema> {
    UploaderId::ALL.iter().map(|id| id.def().schema()).collect()
}

/// A handle to one compiled-in service.
///
/// Equality and hashing are by descriptor identity, so the same service is
/// always the same handle.
#[derive(Clone, Copy)]
pub struct UploaderId(&'static ServiceDef);

impl UploaderId {
    pub(crate) const fn new(def: &'static ServiceDef) -> Self {
        Self(def)
    }

    pub fn def(self) -> &'static ServiceDef {
        self.0
    }

    /// The service name as used in config files, CLI flags, and env vars.
    pub fn name(self) -> &'static str {
        self.0.name
    }

    pub fn capabilities(self) -> UploaderCapabilities {
        self.0.capabilities
    }

    /// Extra outputs this service may return alongside its canonical URLs.
    pub fn extras(self) -> &'static [ServiceExtra] {
        self.0.extras
    }

    /// The download half of this service, when it has one.
    pub fn download_def(self) -> Option<DownloadDef> {
        self.0.download
    }

    /// Whether this service can resolve its share URLs for downloading.
    pub fn supports_download(self) -> bool {
        self.0.download.is_some()
    }

    /// Resolve a URL to the service that claims it.
    ///
    /// Only services with a download descriptor are considered, so an
    /// upload-only service never intercepts a URL it cannot handle.
    ///
    /// ```
    /// use upio::registry::UploaderId;
    ///
    /// assert_eq!(UploaderId::from_url("https://example.test/file"), None);
    /// ```
    pub fn from_url(url: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|id| {
            id.0.download
                .is_some_and(|download| (download.parse)(url).is_some())
        })
    }

    /// The maximum file size this service accepts, in bytes.
    pub fn max_file_size(self) -> FileSize {
        self.0.max_file_size
    }

    /// Resolve an uploader by its service name.
    ///
    /// ```
    /// use upio::registry::UploaderId;
    ///
    /// let id = UploaderId::from_name("gofile").unwrap();
    /// assert_eq!(id.name(), "gofile");
    /// assert_eq!(UploaderId::from_name("unknown"), None);
    /// ```
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|id| id.name() == name)
    }
}

impl PartialEq for UploaderId {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for UploaderId {}

impl Hash for UploaderId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

impl fmt::Debug for UploaderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.name)
    }
}

/// Build an uploader for the given id from its endpoint config.
///
/// Credential validation is part of each service's descriptor. Construction is
/// synchronous; any network setup is deferred until upload time via `init`.
///
/// # Errors
///
/// Returns [`BuildError::MissingCredential`] when the service requires
/// credentials that are not present in `config`, and [`BuildError::Init`] on
/// construction failure.
///
/// ```
/// use upio::registry::{build_uploader, BuildError, UploaderId};
/// use upio::UploaderEndpointConfig;
///
/// let err = match build_uploader(UploaderId::from_name("bunkr").unwrap(), &UploaderEndpointConfig::default()) {
///     Ok(_) => panic!("bunkr built without a token"),
///     Err(e) => e,
/// };
/// assert!(matches!(err, BuildError::MissingCredential(_)));
/// ```
pub fn build_uploader(
    id: UploaderId,
    config: &UploaderEndpointConfig,
) -> Result<BoxedUploader, BuildError> {
    (id.0.build)(config)
}

/// Build a downloader for the given id from its endpoint config.
///
/// # Errors
///
/// Returns [`BuildError::Unsupported`] when the service has no download half,
/// [`BuildError::MissingCredential`] when its download rules require a
/// credential that is absent, and [`BuildError::Init`] on construction failure.
///
/// ```
/// use upio::registry::{build_downloader, UploaderId};
/// use upio::UploaderEndpointConfig;
///
/// let id = UploaderId::from_name("goonbox").unwrap();
/// let downloader = build_downloader(id, &UploaderEndpointConfig::default()).unwrap();
/// assert_eq!(downloader.name(), "goonbox");
/// ```
pub fn build_downloader(
    id: UploaderId,
    config: &UploaderEndpointConfig,
) -> Result<BoxedDownloader, BuildError> {
    match id.0.download {
        Some(download) => (download.build)(config),
        None => Err(BuildError::Unsupported(format!(
            "{} does not support downloads",
            id.name()
        ))),
    }
}

pub struct PreparedUploader {
    pub uploader: BoxedUploader,
    pub endpoint: UploaderEndpointConfig,
}

#[derive(Debug)]
pub enum PrepareError {
    Build(BuildError),
    Folder(UploadError),
    MissingFolder {
        service: &'static str,
        folder: String,
    },
}

impl fmt::Display for PrepareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Build(error) => error.fmt(f),
            Self::Folder(error) => write!(f, "folder lookup: {error}"),
            Self::MissingFolder { service, folder } => {
                write!(f, "folder '{folder}' not found for '{service}'")
            }
        }
    }
}

impl std::error::Error for PrepareError {}

/// Build an uploader and resolve an optional destination folder.
///
/// `folder_id` overrides any folder already in `endpoint`; `folder_name` is
/// resolved (or created) after the uploader is built. A service that reports
/// no folder support for a requested name is an error, not a silent fallback.
pub async fn prepare_uploader(
    id: UploaderId,
    mut endpoint: UploaderEndpointConfig,
    folder_id: Option<&str>,
    folder_name: Option<&str>,
) -> Result<PreparedUploader, PrepareError> {
    if let Some(folder_id) = folder_id {
        endpoint.folder_id = Some(folder_id.to_string());
    }
    let uploader = build_uploader(id, &endpoint).map_err(PrepareError::Build)?;
    if let Some(folder) = folder_name {
        match uploader.get_or_create_folder(folder, &endpoint).await {
            Ok(Some(folder_id)) => endpoint.folder_id = Some(folder_id),
            Ok(None) => {
                return Err(PrepareError::MissingFolder {
                    service: id.name(),
                    folder: folder.to_string(),
                })
            }
            Err(error) => return Err(PrepareError::Folder(error)),
        }
    }
    Ok(PreparedUploader { uploader, endpoint })
}
