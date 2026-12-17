#![deny(clippy::exhaustive_structs)]

pub mod catalog;
pub mod transport;

use crate::catalog::{ArchivePath, EmoteCatalogManifest, EmoteEntry, EmoteFormat};
use utoipa::OpenApi;
use utoipa::openapi::OpenApi as OpenApiSpec;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "catalog-contract",
        version = env!("CARGO_PKG_VERSION"),
        description = "Manifest of the emote catalog archive. The manifest is stored at the archive root and all paths resolve from the archive root. The archive container format and HTTP transport are endpoint details."
    ),
    components(schemas(ArchivePath, EmoteCatalogManifest, EmoteEntry, EmoteFormat))
)]
#[non_exhaustive]
pub struct ApiDoc;

#[cfg(test)]
#[path = "openapi.test.rs"]
mod openapi_tests;

pub fn openapi() -> OpenApiSpec {
    ApiDoc::openapi()
}
