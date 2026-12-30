use std::path::Path;

use anyhow::{bail, Result};

use super::load_config;
use crate::cli::UploadArgs;
use crate::input::collect_files;
use crate::upload::upload_to_uploaders;
use upio_ui::{Component, UploadReport};

/// Run the `upload` command: collect files, load settings, and upload.
pub async fn run(args: UploadArgs, config_path: Option<&Path>) -> Result<()> {
    let files = collect_files(&args.paths, &args.glob)?;
    if files.is_empty() {
        bail!("No files to upload");
    }

    let config = load_config(config_path)?;

    let results = upload_to_uploaders(&files, &config, &args).await?;
    UploadReport::new(&results).print();
    Ok(())
}
