#![deny(clippy::exhaustive_structs)]

pub mod catalog;

use crate::catalog::{EmoteCatalogResponse, EmoteEntry, EmoteFormat};
use utoipa::OpenApi;
use utoipa::openapi::OpenApi as OpenApiSpec;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "catalog-contract",
        version = env!("CARGO_PKG_VERSION")
    ),
    components(schemas(EmoteCatalogResponse, EmoteEntry, EmoteFormat))
)]
#[non_exhaustive]
pub struct ApiDoc;

#[cfg(test)]
#[path = "openapi.test.rs"]
mod openapi_tests;

pub fn openapi() -> OpenApiSpec {
    ApiDoc::openapi()
}
