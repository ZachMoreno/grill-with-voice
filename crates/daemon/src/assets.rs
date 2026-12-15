use axum::http::{StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct WebAssets;

pub async fn static_handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let requested = if path.is_empty() { "index.html" } else { path };

    if let Some(asset) = WebAssets::get(requested) {
        let mime = mime_guess::from_path(requested).first_or_octet_stream();
        return (
            [(header::CONTENT_TYPE, mime.as_ref().to_string())],
            asset.data.into_owned(),
        )
            .into_response();
    }

    if let Some(index) = WebAssets::get("index.html") {
        return (
            [(header::CONTENT_TYPE, "text/html; charset=utf-8".to_string())],
            index.data.into_owned(),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Html(
            "<!doctype html><html><body style='font-family:system-ui;padding:2rem;background:#09090b;color:#f4f4f5'>\
            <h1>grill-with-voice daemon is running</h1>\
            <p>The embedded web UI hasn't been built yet. Run:</p>\
            <pre>cd web &amp;&amp; npm install &amp;&amp; npm run build</pre>\
            <p>Or run Vite dev server with <code>cd web &amp;&amp; npm run dev</code>.</p>\
            </body></html>",
        ),
    )
        .into_response()
}
