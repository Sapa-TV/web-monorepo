use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use api::openapi;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let first = args.next();
    let (check, path) = if first.as_deref() == Some("--check") {
        (true, args.next())
    } else {
        (false, first)
    };
    let path = path.unwrap_or_else(|| "generated/openapi.json".to_string());

    let json = match openapi().to_pretty_json() {
        Ok(json) => json,
        Err(e) => {
            eprintln!("failed to serialize openapi spec: {e}");
            return ExitCode::FAILURE;
        }
    };

    if check {
        return match fs::read(&path) {
            Ok(actual) if actual == json.as_bytes() => {
                eprintln!("openapi spec is up to date: {path}");
                ExitCode::SUCCESS
            }
            Ok(_) => {
                eprintln!("openapi spec is stale: {path}");
                ExitCode::FAILURE
            }
            Err(e) => {
                eprintln!("failed to read openapi spec {path}: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let parent = Path::new(&path).parent();
    if let Some(parent) = parent {
        fs::create_dir_all(parent).ok();
    }
    match fs::write(&path, json) {
        Ok(()) => {
            eprintln!("openapi spec written to {path}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("failed to write openapi spec: {e}");
            ExitCode::FAILURE
        }
    }
}
