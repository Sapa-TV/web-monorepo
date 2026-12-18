use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::body::Body;
use axum::body::to_bytes;
use axum::http::{Request, StatusCode, header};
use catalog_model::transport::TRANSPORT_VERSION_HEADER;
use composition::catalog::CatalogArchive;
use tower::ServiceExt;

use crate::test_fixtures::{api_path, test_router, test_state, test_state_with_catalog};

static NEXT_CATALOG_ID: AtomicU64 = AtomicU64::new(0);

struct TempCatalog {
    dir: PathBuf,
}

impl TempCatalog {
    fn new() -> Self {
        let id = NEXT_CATALOG_ID.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("sapa-api-catalog-test-{}-{id}", process::id()));
        fs::create_dir_all(dir.join("emotes")).unwrap();
        fs::write(
            dir.join("manifest.json"),
            br#"{
                "version": "2026-12-17",
                "emotes": [{
                    "code": "Kappa",
                    "path": "emotes/kappa.svg",
                    "format": "svg",
                    "animated": false,
                    "source": "test"
                }]
            }"#,
        )
        .unwrap();
        fs::write(dir.join("emotes/kappa.svg"), b"<svg id=\"kappa\"/>").unwrap();
        Self { dir }
    }
}

impl Drop for TempCatalog {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.dir));
    }
}

#[tokio::test]
async fn catalog_archive_returns_zip_with_etag_without_cookies_or_origin() {
    let temp = TempCatalog::new();
    let archive = CatalogArchive::load_from_dir(&temp.dir).unwrap();
    let expected_etag = archive.etag().to_string();
    let app = test_router(test_state_with_catalog(archive).await);

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(api_path("/catalog/archive"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap(),
        "application/zip"
    );
    assert_eq!(
        response
            .headers()
            .get(header::ETAG)
            .unwrap()
            .to_str()
            .unwrap(),
        expected_etag
    );
    assert_eq!(
        response
            .headers()
            .get(TRANSPORT_VERSION_HEADER)
            .unwrap()
            .to_str()
            .unwrap(),
        "1"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(body.starts_with(b"PK"));
}

#[tokio::test]
async fn catalog_archive_returns_not_modified_for_matching_etag() {
    let temp = TempCatalog::new();
    let archive = CatalogArchive::load_from_dir(&temp.dir).unwrap();
    let etag = archive.etag().to_string();
    let app = test_router(test_state_with_catalog(archive).await);

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(api_path("/catalog/archive"))
                .header(header::IF_NONE_MATCH, &etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        response
            .headers()
            .get(header::ETAG)
            .unwrap()
            .to_str()
            .unwrap(),
        etag
    );
    assert_eq!(
        response
            .headers()
            .get(TRANSPORT_VERSION_HEADER)
            .unwrap()
            .to_str()
            .unwrap(),
        "1"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(body.is_empty());

    for candidate in [
        format!("W/{etag}"),
        format!("\"other\", {etag}"),
        "*".to_string(),
    ] {
        let response = test_router(
            test_state_with_catalog(CatalogArchive::load_from_dir(&temp.dir).unwrap()).await,
        )
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(api_path("/catalog/archive"))
                .header(header::IF_NONE_MATCH, candidate)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    }

    let response = test_router(
        test_state_with_catalog(CatalogArchive::load_from_dir(&temp.dir).unwrap()).await,
    )
    .oneshot(
        Request::builder()
            .method("GET")
            .uri(api_path("/catalog/archive"))
            .header(header::IF_NONE_MATCH, "\"other\"")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn catalog_archive_returns_service_unavailable_when_unconfigured() {
    let app = test_router(test_state().await);

    let response = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(api_path("/catalog/archive"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn catalog_route_is_not_part_of_main_openapi() {
    let spec = serde_json::to_value(crate::openapi()).unwrap();

    assert!(spec["paths"].get("/api/catalog/archive").is_none());
}
