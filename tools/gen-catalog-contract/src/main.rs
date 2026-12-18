use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use catalog_model::openapi;
use catalog_model::transport::{
    ARCHIVE_FORMAT, ARCHIVE_MEDIA_TYPE, MANIFEST_PATH, TRANSPORT_VERSION, TRANSPORT_VERSION_HEADER,
};
use serde_json::json;

fn run() -> Result<(), String> {
    let path = env::args()
        .nth(1)
        .unwrap_or_else(|| "generated/catalog.openapi.json".to_string());
    let path = PathBuf::from(path);

    let contract = openapi()
        .to_pretty_json()
        .map_err(|e| format!("failed to serialize catalog contract: {e}"))?;
    let transport = serde_json::to_string_pretty(&json!({
        "version": TRANSPORT_VERSION,
        "archiveFormat": ARCHIVE_FORMAT,
        "manifestPath": MANIFEST_PATH,
        "mediaType": ARCHIVE_MEDIA_TYPE,
        "versionHeader": TRANSPORT_VERSION_HEADER,
    }))
    .map_err(|e| format!("failed to serialize catalog transport: {e}"))?;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("failed to create output directory: {e}"))?;

    fs::write(&path, contract).map_err(|e| {
        format!(
            "failed to write catalog contract to {}: {e}",
            path.display()
        )
    })?;
    let transport_path = parent.join("catalog.transport.json");
    fs::write(&transport_path, format!("{transport}\n")).map_err(|e| {
        format!(
            "failed to write catalog transport to {}: {e}",
            transport_path.display()
        )
    })?;

    eprintln!("catalog contract written to {}", path.display());
    eprintln!("catalog transport written to {}", transport_path.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
