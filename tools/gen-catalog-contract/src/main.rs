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
    let mut args = env::args().skip(1);
    let first = args.next();
    let (check, path) = if first.as_deref() == Some("--check") {
        (true, args.next())
    } else {
        (false, first)
    };
    let path = PathBuf::from(path.unwrap_or_else(|| "generated/catalog.openapi.json".to_string()));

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
    let transport = format!("{transport}\n");
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let transport_path = parent.join("catalog.transport.json");

    if check {
        let contract_stale = fs::read(&path)
            .map(|actual| actual != contract.as_bytes())
            .unwrap_or(true);
        let transport_stale = fs::read(&transport_path)
            .map(|actual| actual != transport.as_bytes())
            .unwrap_or(true);
        let mut stale = Vec::new();
        if contract_stale {
            stale.push(path.display().to_string());
        }
        if transport_stale {
            stale.push(transport_path.display().to_string());
        }
        if stale.is_empty() {
            eprintln!(
                "catalog contract is up to date: {} and {}",
                path.display(),
                transport_path.display()
            );
            return Ok(());
        }
        return Err(format!("catalog contract is stale: {}", stale.join(", ")));
    }

    fs::create_dir_all(parent).map_err(|e| format!("failed to create output directory: {e}"))?;

    fs::write(&path, contract).map_err(|e| {
        format!(
            "failed to write catalog contract to {}: {e}",
            path.display()
        )
    })?;
    fs::write(&transport_path, transport).map_err(|e| {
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
