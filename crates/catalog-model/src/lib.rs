#![deny(clippy::exhaustive_structs)]

pub mod catalog;
pub mod transport;

use crate::catalog::{ArchivePath, EmoteCatalogManifest, EmoteCode, EmoteEntry, EmoteFormat};
use serde_json::{Value, json};
use utoipa::OpenApi;
use utoipa::openapi::OpenApi as OpenApiSpec;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "catalog-contract",
        version = env!("CARGO_PKG_VERSION"),
        description = "Manifest of the emote catalog archive. The manifest is stored at the archive root and all paths resolve from the archive root. The archive container format and HTTP transport are endpoint details."
    ),
    components(schemas(ArchivePath, EmoteCatalogManifest, EmoteEntry, EmoteCode, EmoteFormat))
)]
#[non_exhaustive]
pub struct ApiDoc;

#[cfg(test)]
#[path = "openapi.test.rs"]
mod openapi_tests;

pub fn openapi() -> OpenApiSpec {
    let mut value =
        serde_json::to_value(ApiDoc::openapi()).expect("catalog OpenAPI must serialize");
    attach_constraints(&mut value);
    serde_json::from_value(value).expect("catalog OpenAPI constraints must deserialize")
}

fn attach_constraints(spec: &mut Value) {
    let schemas = &mut spec["components"]["schemas"];
    schemas["EmoteEntry"]["additionalProperties"] = json!(false);
    schemas["EmoteCatalogManifest"]["additionalProperties"] = json!(false);
    schemas["EmoteCatalogManifest"]["properties"]["emotes"]["maxItems"] =
        json!(transport::MAX_EMOTE_COUNT);
}
