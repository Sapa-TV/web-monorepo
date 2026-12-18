use axum::body::Body;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use catalog_model::transport::{ARCHIVE_MEDIA_TYPE, TRANSPORT_VERSION, TRANSPORT_VERSION_HEADER};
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
        CatalogState::Ready(archive) if is_not_modified(archive.etag(), if_none_match) => {
            let mut response = StatusCode::NOT_MODIFIED.into_response();
            insert_archive_headers(&mut response, archive.etag());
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
                Body::from(archive.bytes()),
            )
                .into_response();
            insert_archive_headers(&mut response, archive.etag());
            response
        }
    }
}

fn is_not_modified(etag: &str, if_none_match: Option<&str>) -> bool {
    if_none_match.is_some_and(|header| {
        header.split(',').any(|candidate| {
            let candidate = candidate.trim();
            candidate == "*" || candidate == etag || candidate.strip_prefix("W/") == Some(etag)
        })
    })
}

fn insert_archive_headers(response: &mut Response, etag: &str) {
    if let Ok(value) = HeaderValue::from_str(etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
    if let Ok(value) = HeaderValue::from_str(&TRANSPORT_VERSION.to_string()) {
        response
            .headers_mut()
            .insert(HeaderName::from_static(TRANSPORT_VERSION_HEADER), value);
    }
}
