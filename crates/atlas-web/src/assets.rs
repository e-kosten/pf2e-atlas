use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../../web/atlas-ui/dist"]
pub(crate) struct WebAssets;

/// Digest of the same embedded HTML that the service actually serves.
pub fn embedded_index_digest() -> Option<[u8; 32]> {
    Some(WebAssets::get("index.html")?.metadata.sha256_hash())
}

pub(crate) async fn root() -> Response {
    asset_response("index.html")
}

pub(crate) async fn static_asset(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if path.is_empty() {
        return asset_response("index.html");
    }
    if WebAssets::get(path).is_some() {
        return asset_response(path);
    }
    if !path.contains('.') {
        return asset_response("index.html");
    }
    StatusCode::NOT_FOUND.into_response()
}

fn asset_response(path: &str) -> Response {
    let Some(asset) = WebAssets::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type(path))
        .header(header::CACHE_CONTROL, cache_control(path));
    if path == "index.html" {
        response = response.header(header::CONTENT_SECURITY_POLICY, "frame-src 'none'");
    }
    response
        .body(axum::body::Body::from(asset.data.into_owned()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("css") => "text/css; charset=utf-8",
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("map") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain; charset=utf-8",
        Some("webmanifest") => "application/manifest+json; charset=utf-8",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn cache_control(path: &str) -> &'static str {
    if path == "index.html" {
        "no-cache"
    } else if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=300"
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::WebAssets;

    #[test]
    fn frontend_assets_are_compiled_into_debug_and_release_binaries() {
        // A filesystem-backed debug build can serve a newer UI against an older
        // backend after another frontend build, even if its binary was copied.
        let asset = WebAssets::get("index.html").expect("built frontend index");
        assert!(matches!(asset.data, Cow::Borrowed(_)));
    }
}
