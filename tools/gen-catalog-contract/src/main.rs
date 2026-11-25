use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use catalog_model::openapi;

fn main() -> ExitCode {
    let path = env::args()
        .nth(1)
        .unwrap_or_else(|| "generated/catalog.openapi.json".to_string());

    match openapi().to_pretty_json() {
        Ok(json) => {
            let parent = Path::new(&path).parent();
            if let Some(parent) = parent {
                fs::create_dir_all(parent).ok();
            }
            match fs::write(&path, json) {
                Ok(()) => {
                    eprintln!("catalog contract written to {path}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("failed to write catalog contract: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(e) => {
            eprintln!("failed to serialize catalog contract: {e}");
            ExitCode::FAILURE
        }
    }
}
