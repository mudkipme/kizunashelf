//! Optional Model Context Protocol server over the library.
//!
//! It is a host-side adapter, not part of the API: every tool drives the ordinary
//! router in-process (the same [`crate::api::tunnel`] the desktop and iOS shells
//! use), so validation, revision guards, and the write gate all stay where they
//! are. Two hosts expose the same tools:
//!
//! - **Web**: [`mcp_router`] serves `/mcp` over Streamable HTTP. It sits *outside*
//!   the web password login — an MCP client has no browser session — and therefore
//!   always requires its own bearer token.
//! - **Desktop**: [`serve_stdio`] speaks over the process's own stdin and stdout.
//!   Only the program that launched the process can reach it, so there is no token.

mod client;
mod tools;
mod view;

use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::ServiceExt;
use serde_json::json;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};

pub const MCP_PATH: &str = "/mcp";

/// Failed attempts are not throttled, so the token itself has to be unguessable.
const MIN_TOKEN_BYTES: usize = 32;

/// The bearer token that unlocks the endpoint.
#[derive(Clone)]
pub struct McpToken(Arc<str>);

impl McpToken {
    pub fn new(token: &str) -> anyhow::Result<Self> {
        let token = token.trim();
        if token.len() < MIN_TOKEN_BYTES {
            anyhow::bail!(
                "KIZUNASHELF_MCP_TOKEN must be at least {MIN_TOKEN_BYTES} characters; generate one with `openssl rand -hex 32`"
            );
        }
        if !token.bytes().all(|byte| byte.is_ascii_graphic()) {
            anyhow::bail!("KIZUNASHELF_MCP_TOKEN must be printable ASCII without spaces");
        }
        Ok(Self(token.into()))
    }

    fn authorizes(&self, headers: &HeaderMap) -> bool {
        headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .is_some_and(|(_, presented)| {
                constant_time_eq(presented.trim().as_bytes(), self.0.as_bytes())
            })
    }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && std::hint::black_box(
            left.iter()
                .zip(right)
                .fold(0_u8, |difference, (a, b)| difference | (a ^ b)),
        ) == 0
}

/// Serves `api` as MCP tools at [`MCP_PATH`]. `api` must be the router *before*
/// the web password layer. With `writable: false` the write tools are not
/// registered at all; with `true` the router's own write gate still applies.
pub fn mcp_router(api: Router, token: McpToken, writable: bool) -> Router {
    let server = tools::McpServer::new(api, writable);
    // Stateless, plain-JSON responses: no session table to outlive a client, and
    // no long-lived stream to hold up a graceful shutdown. Host validation exists
    // to stop DNS rebinding against *unauthenticated* local servers; here every
    // request needs the token, and the public hostname is the proxy's to know.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts();
    let service = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    Router::new()
        .route_service(MCP_PATH, service)
        .route_layer(middleware::from_fn_with_state(token, require_token))
}

/// Serves `api` as MCP tools over this process's stdin and stdout until the
/// client closes stdin. The caller must keep everything else off stdout.
/// `writable` behaves as in [`mcp_router`].
pub async fn serve_stdio(api: Router, writable: bool) -> anyhow::Result<()> {
    let (input, output) = rmcp::transport::stdio();
    serve_stream(api, writable, input, output).await
}

/// [`serve_stdio`] over any pair of byte streams.
pub async fn serve_stream(
    api: Router,
    writable: bool,
    input: impl AsyncRead + Send + Unpin + 'static,
    output: impl AsyncWrite + Send + Unpin + 'static,
) -> anyhow::Result<()> {
    tools::McpServer::new(api, writable)
        .serve((input, output))
        .await?
        .waiting()
        .await?;
    Ok(())
}

async fn require_token(State(token): State<McpToken>, request: Request, next: Next) -> Response {
    if token.authorizes(request.headers()) {
        return next.run(request).await;
    }
    (
        StatusCode::UNAUTHORIZED,
        [(WWW_AUTHENTICATE, "Bearer")],
        Json(json!({ "error": "A valid MCP bearer token is required" })),
    )
        .into_response()
}
