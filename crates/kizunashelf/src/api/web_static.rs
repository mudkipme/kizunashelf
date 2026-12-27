//! How the network-facing web runtime puts bytes on the wire: serving the built
//! web app with caching headers that match how its files are named, and
//! compressing responses. Native runtimes bundle their own UI and call the
//! router in-process, so they use neither.

use axum::extract::Request;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::Router;
use std::path::Path;
#[cfg(not(target_os = "ios"))]
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};

/// Vite writes a content hash into every file name under `assets/`, so a given
/// URL can never mean different bytes. `private` because the app may sit behind
/// the built-in login, and a shared proxy cache must not answer for it.
const IMMUTABLE: HeaderValue = HeaderValue::from_static("private, max-age=31536000, immutable");

/// Everything else keeps its name across releases — `index.html` above all,
/// which names the hashed files. The browser may keep a copy but has to ask
/// (cheaply, by ETag) before using it, or an upgrade would not show up.
const REVALIDATE: HeaderValue = HeaderValue::from_static("no-cache");

/// Adds the built web app at `dist` behind the API routes: hashed files under
/// `/assets`, and for any other path the matching file or `index.html`, whose
/// client-side router takes it from there.
///
/// `/assets` deliberately has no `index.html` fallback. A tab left open across
/// an upgrade asks for chunks that no longer exist, and a 404 is something the
/// app can recover from; a page of HTML served as a script is not.
pub(super) fn serve_web_dist(app: Router, dist: &Path) -> Router {
    let hashed = Router::new()
        .fallback_service(ServeDir::new(dist.join("assets")))
        .layer(middleware::from_fn(|request: Request, next: Next| {
            cache_as(IMMUTABLE, request, next)
        }));
    let shell = Router::new()
        .fallback_service(ServeDir::new(dist).fallback(ServeFile::new(dist.join("index.html"))))
        .layer(middleware::from_fn(|request: Request, next: Next| {
            cache_as(REVALIDATE, request, next)
        }));
    app.nest_service("/assets", hashed).fallback_service(shell)
}

/// Stamps `policy` on a response that carries or confirms a file. Failures keep
/// no policy: a 404 for a chunk must not be remembered for a year.
async fn cache_as(policy: HeaderValue, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        response.headers_mut().insert(CACHE_CONTROL, policy);
    }
    response
}

/// Compresses responses for clients that accept it. The library payloads and the
/// app bundle are text that shrinks several-fold, which is most of the wait on a
/// phone away from home. Already-compressed images and tiny bodies are skipped
/// by the layer's default predicate.
///
/// Applied by the web binary rather than inside the shared router: the native
/// runtimes read response bodies straight out of memory.
#[cfg(not(target_os = "ios"))]
pub fn compress_web_router(router: Router) -> Router {
    router.layer(CompressionLayer::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{ACCEPT_ENCODING, CONTENT_ENCODING, ETAG, IF_NONE_MATCH};
    use axum::routing::get;
    use tempfile::TempDir;
    use tower::ServiceExt;

    fn dist() -> TempDir {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir(temp.path().join("assets")).unwrap();
        std::fs::write(temp.path().join("index.html"), "<!doctype html>shell").unwrap();
        std::fs::write(temp.path().join("icon.png"), "icon").unwrap();
        std::fs::write(
            temp.path().join("assets/index-abc.js"),
            "let shelf;".repeat(200),
        )
        .unwrap();
        temp
    }

    async fn fetch(app: &Router, path: &str, headers: &[(&str, &str)]) -> Response {
        let mut request = Request::get(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        app.clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    fn policy(response: &Response) -> Option<&HeaderValue> {
        response.headers().get(CACHE_CONTROL)
    }

    #[tokio::test]
    async fn hashed_files_are_immutable_and_missing_ones_are_not_the_shell() {
        let dist = dist();
        let app = serve_web_dist(Router::new(), dist.path());

        let hit = fetch(&app, "/assets/index-abc.js", &[]).await;
        assert_eq!(hit.status(), StatusCode::OK);
        assert_eq!(policy(&hit), Some(&IMMUTABLE));

        let stale = fetch(&app, "/assets/index-old.js", &[]).await;
        assert_eq!(stale.status(), StatusCode::NOT_FOUND);
        assert_eq!(policy(&stale), None);
    }

    #[tokio::test]
    async fn app_routes_get_the_shell_and_revalidate_it() {
        let dist = dist();
        let app = serve_web_dist(
            Router::new().route("/api/health", get(|| async { "ok" })),
            dist.path(),
        );

        for path in ["/", "/library", "/entities/anime%3AFrieren/edit"] {
            let page = fetch(&app, path, &[]).await;
            assert_eq!(page.status(), StatusCode::OK, "{path}");
            assert_eq!(policy(&page), Some(&REVALIDATE), "{path}");
            let body = to_bytes(page.into_body(), 1024).await.unwrap();
            assert_eq!(body, "<!doctype html>shell", "{path}");
        }

        let page = fetch(&app, "/", &[]).await;
        let etag = page.headers().get(ETAG).unwrap().to_str().unwrap();
        let again = fetch(&app, "/", &[(IF_NONE_MATCH.as_str(), etag)]).await;
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(policy(&again), Some(&REVALIDATE));

        // The API sits in front of the static files and keeps its own headers.
        let api = fetch(&app, "/api/health", &[]).await;
        assert_eq!(policy(&api), None);
        assert_eq!(to_bytes(api.into_body(), 16).await.unwrap(), "ok");
    }

    #[tokio::test]
    async fn compresses_text_only_for_clients_that_accept_it() {
        let dist = dist();
        let app = compress_web_router(serve_web_dist(Router::new(), dist.path()));
        let path = "/assets/index-abc.js";

        for encoding in ["br", "gzip"] {
            let response = fetch(&app, path, &[(ACCEPT_ENCODING.as_str(), encoding)]).await;
            assert_eq!(response.headers().get(CONTENT_ENCODING).unwrap(), encoding);
            assert_eq!(policy(&response), Some(&IMMUTABLE));
            let body = to_bytes(response.into_body(), 4096).await.unwrap();
            assert!(body.len() < 200, "{encoding} left {} bytes", body.len());
        }

        let plain = fetch(&app, path, &[]).await;
        assert!(plain.headers().get(CONTENT_ENCODING).is_none());
    }
}
