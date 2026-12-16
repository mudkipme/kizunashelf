//! Typed calls into the in-process API router.

use crate::api::tunnel;
use crate::contract::{ConfigResponse, EntityDetailResponse, ErrorResponse};
use axum::http::{Method, StatusCode};
use axum::Router;
use serde::de::DeserializeOwned;
use serde::Serialize;

/// A failure worded for the model that made the call, returned as a tool error
/// so it can correct itself.
pub(super) type ToolResult<T> = Result<T, String>;

#[derive(Clone)]
pub(super) struct ApiClient {
    router: Router,
}

impl ApiClient {
    pub(super) fn new(router: Router) -> Self {
        Self { router }
    }

    pub(super) async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, Option<String>)],
    ) -> ToolResult<T> {
        let query = query
            .iter()
            .filter_map(|(key, value)| {
                let value = value.as_deref().filter(|value| !value.is_empty())?;
                Some(format!("{key}={}", urlencoding::encode(value)))
            })
            .collect::<Vec<_>>()
            .join("&");
        let uri = if query.is_empty() {
            path.to_string()
        } else {
            format!("{path}?{query}")
        };
        self.run(Method::GET, &uri, String::new()).await
    }

    pub(super) async fn send<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &B,
    ) -> ToolResult<T> {
        let body = serde_json::to_string(body).map_err(|error| error.to_string())?;
        self.run(method, path, body).await
    }

    pub(super) async fn config(&self) -> ToolResult<ConfigResponse> {
        self.get("/api/config", &[]).await
    }

    pub(super) async fn entity(&self, id: &str) -> ToolResult<EntityDetailResponse> {
        self.get(&entity_path(id, ""), &[]).await
    }

    async fn run<T: DeserializeOwned>(
        &self,
        method: Method,
        uri: &str,
        body: String,
    ) -> ToolResult<T> {
        let response = tunnel::run_json(self.router.clone(), method, uri, body)
            .await
            .map_err(|error| error.to_string())?;
        if response.status.is_success() {
            return serde_json::from_slice(&response.body)
                .map_err(|error| format!("Unexpected API response: {error}"));
        }
        let message = serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|response| response.error)
            .unwrap_or_else(|_| String::from_utf8_lossy(&response.body).into_owned());
        Err(match response.status {
            StatusCode::CONFLICT => {
                format!(
                    "{message} (conflict: nothing was overwritten; read it again before retrying)"
                )
            }
            _ => message,
        })
    }
}

/// `/api/entities/{id}{suffix}` with the id encoded as a single path segment.
pub(super) fn entity_path(id: &str, suffix: &str) -> String {
    format!("/api/entities/{}{suffix}", urlencoding::encode(id))
}
