use crate::download::{BoxedDownloader, ParsedUrl};
use crate::filesize::FileSize;
use crate::types::{BoxedUploader, UploadExtraKind, UploaderCapabilities, UploaderEndpointConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndpointField {
    Token,
    Username,
    Password,
    LinkPassword,
    FolderId,
    Server,
}

impl EndpointField {
    pub const ALL: &'static [EndpointField] = &[
        Self::Token,
        Self::Username,
        Self::Password,
        Self::LinkPassword,
        Self::FolderId,
        Self::Server,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Token => "token",
            Self::Username => "username",
            Self::Password => "password",
            Self::LinkPassword => "link_password",
            Self::FolderId => "folder_id",
            Self::Server => "server",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|field| field.key() == key)
    }

    pub const fn is_secret(self) -> bool {
        matches!(self, Self::Token | Self::Password | Self::LinkPassword)
    }

    pub fn get(self, config: &UploaderEndpointConfig) -> Option<&str> {
        match self {
            Self::Token => config.token.as_deref(),
            Self::Username => config.username.as_deref(),
            Self::Password => config.password.as_deref(),
            Self::LinkPassword => config.link_password.as_deref(),
            Self::FolderId => config.folder_id.as_deref(),
            Self::Server => config.server.as_deref(),
        }
    }

    pub fn set(self, config: &mut UploaderEndpointConfig, value: Option<String>) {
        match self {
            Self::Token => config.token = value,
            Self::Username => config.username = value,
            Self::Password => config.password = value,
            Self::LinkPassword => config.link_password = value,
            Self::FolderId => config.folder_id = value,
            Self::Server => config.server = value,
        }
    }

    pub fn is_set(self, config: &UploaderEndpointConfig) -> bool {
        self.get(config)
            .is_some_and(|value| !value.trim().is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRole {
    UploadRequired,
    UploadOptional,
    Download,
    Folder,
    Setting,
}

impl FieldRole {
    pub const fn is_credential(self) -> bool {
        matches!(
            self,
            Self::UploadRequired | Self::UploadOptional | Self::Download
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ServiceField {
    pub field: EndpointField,
    pub label: &'static str,
    pub placeholder: &'static str,
    pub help: &'static str,
    pub role: FieldRole,
}

impl ServiceField {
    pub const fn upload_required(
        field: EndpointField,
        label: &'static str,
        placeholder: &'static str,
        help: &'static str,
    ) -> Self {
        Self {
            field,
            label,
            placeholder,
            help,
            role: FieldRole::UploadRequired,
        }
    }

    pub const fn upload_optional(
        field: EndpointField,
        label: &'static str,
        placeholder: &'static str,
        help: &'static str,
    ) -> Self {
        Self {
            field,
            label,
            placeholder,
            help,
            role: FieldRole::UploadOptional,
        }
    }

    pub const fn download(
        field: EndpointField,
        label: &'static str,
        placeholder: &'static str,
        help: &'static str,
    ) -> Self {
        Self {
            field,
            label,
            placeholder,
            help,
            role: FieldRole::Download,
        }
    }

    pub const fn folder(
        field: EndpointField,
        label: &'static str,
        placeholder: &'static str,
        help: &'static str,
    ) -> Self {
        Self {
            field,
            label,
            placeholder,
            help,
            role: FieldRole::Folder,
        }
    }

    pub const fn setting(
        field: EndpointField,
        label: &'static str,
        placeholder: &'static str,
        help: &'static str,
    ) -> Self {
        Self {
            field,
            label,
            placeholder,
            help,
            role: FieldRole::Setting,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ServiceSchema {
    pub name: &'static str,
    pub fields: &'static [ServiceField],
}

/// An extra output label a service may return alongside its canonical upload URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceExtra {
    pub label: &'static str,
    pub kind: UploadExtraKind,
    pub description: &'static str,
}

impl ServiceExtra {
    pub const fn url(label: &'static str, description: &'static str) -> Self {
        Self {
            label,
            kind: UploadExtraKind::Url,
            description,
        }
    }

    pub const fn text(label: &'static str, description: &'static str) -> Self {
        Self {
            label,
            kind: UploadExtraKind::Text,
            description,
        }
    }
}

/// The download half of a service: URL classification plus a constructor.
///
/// Downloads are optional per service. A service without this descriptor is
/// upload-only, and its URLs never resolve to it.
#[derive(Clone, Copy)]
pub struct DownloadDef {
    /// Classify a URL as belonging to this service. Pure: no network and no
    /// credentials, so dispatch can happen before a downloader is built.
    pub parse: fn(&str) -> Option<ParsedUrl>,
    pub build: fn(&UploaderEndpointConfig) -> Result<BoxedDownloader, BuildError>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthRequirement {
    None,
    Optional,
    Required,
}

/// Static facts about one service, plus its constructors.
///
/// Each uploader crate declares exactly one of these, so the catalog never
/// repeats a service's name, limits, fields, or credential rules. The
/// `download` half is optional: `None` means the service is upload-only.
#[derive(Clone, Copy)]
pub struct ServiceDef {
    pub name: &'static str,
    pub display_name: &'static str,
    pub crate_name: &'static str,
    pub fields: &'static [ServiceField],
    pub extras: &'static [ServiceExtra],
    pub capabilities: UploaderCapabilities,
    pub max_file_size: FileSize,
    pub build: fn(&UploaderEndpointConfig) -> Result<BoxedUploader, BuildError>,
    pub download: Option<DownloadDef>,
}

impl ServiceDef {
    pub const fn schema(&self) -> ServiceSchema {
        ServiceSchema {
            name: self.name,
            fields: self.fields,
        }
    }

    pub fn supports_folders(&self) -> bool {
        self.fields
            .iter()
            .any(|field| field.role == FieldRole::Folder)
    }

    pub fn auth_requirement(&self) -> AuthRequirement {
        if self
            .fields
            .iter()
            .any(|field| field.role == FieldRole::UploadRequired)
        {
            AuthRequirement::Required
        } else if self
            .fields
            .iter()
            .any(|field| field.role == FieldRole::UploadOptional)
        {
            AuthRequirement::Optional
        } else {
            AuthRequirement::None
        }
    }

    pub fn missing_upload_credential(
        &self,
        config: &UploaderEndpointConfig,
    ) -> Option<&'static ServiceField> {
        self.fields
            .iter()
            .filter(|field| field.role == FieldRole::UploadRequired)
            .find(|field| !field.field.is_set(config))
    }
}

#[derive(Debug)]
pub enum BuildError {
    MissingCredential(String),
    Init(String),
    Unsupported(String),
}

impl BuildError {
    pub fn missing_token(name: &str) -> Self {
        Self::MissingCredential(format!(
            "no token for '{}' (set config or UPIO_{}_TOKEN)",
            name,
            name.to_uppercase()
        ))
    }
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::MissingCredential(message) => f.write_str(message),
            BuildError::Init(msg) => write!(f, "failed to init uploader: {}", msg),
            BuildError::Unsupported(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for BuildError {}
