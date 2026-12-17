use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use catalog_model::transport::ARCHIVE_MEDIA_TYPE;
use composition::catalog::CatalogState;

pub fn catalog_archive_response(catalog: &CatalogState, if_none_match: Option<&str>) -> Response {
    match catalog {
        CatalogState::Unconfigured => {
            let mut response = (
                StatusCode::SERVICE_UNAVAILABLE,
                Body::from("catalog is not configured"),
            )
                .into_response();
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            );
            response
        }
        CatalogState::Ready(archive) if archive.is_not_modified(if_none_match) => {
            let mut response = StatusCode::NOT_MODIFIED.into_response();
            insert_etag(&mut response, archive.etag());
            response
        }
        CatalogState::Ready(archive) => {
            let mut response = (
                StatusCode::OK,
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(ARCHIVE_MEDIA_TYPE),
                    ),
                    (
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("public, max-age=0, must-revalidate"),
                    ),
                ],
                Body::from(archive.bytes().to_vec()),
            )
                .into_response();
            insert_etag(&mut response, archive.etag());
            response
        }
    }
}

fn insert_etag(response: &mut Response, etag: &str) {
    if let Ok(value) = HeaderValue::from_str(etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
}
