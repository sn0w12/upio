//! `upio` unified file upload library.
//!
//! A single-crate dependency for consuming all uploader functionality.
//! Enable only the uploaders you need via feature flags.
//!
//! # Quick start
//!
//! ```ignore
//! use upio::{BunkrUploader, UploaderEndpointConfig, pipeline};
//!
//! let uploader = BunkrUploader::with_token("token");
//! let config = UploaderEndpointConfig { folder_id: Some("...".into()), ..Default::default() };
//! let result = pipeline::upload_file(&files[0], &uploader, &config).await;
//! ```

pub mod docs;
pub mod pipeline;
pub mod registry;

pub use upio_core::*;

macro_rules! declare_uploaders {
    ($($feature:literal => $krate:ident :: $service:ident),* $(,)?) => {
        $(
            #[cfg(feature = $feature)]
            pub use $krate::*;
        )*

        impl registry::UploaderId {
            /// Every compiled-in uploader in a stable order.
            pub const ALL: &'static [Self] = &[
                $(
                    #[cfg(feature = $feature)]
                    registry::UploaderId::new(&$krate::$service),
                )*
            ];
        }
    };
}

declare_uploaders!(
    "bunkr" => uploader_bunkr::BUNKR_SERVICE,
    "gofile" => uploader_gofile::GOFILE_SERVICE,
    "fileditch" => uploader_fileditch::FILEDITCH_SERVICE,
    "filester" => uploader_filester::FILESTER_SERVICE,
    "goonbox" => uploader_goonbox::GOONBOX_SERVICE,
    "pixeldrain" => uploader_pixeldrain::PIXELDRAIN_SERVICE,
);
