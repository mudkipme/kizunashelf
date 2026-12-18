use super::analytics::{analytics, cleanup_queues, stats, year_in_review};
use super::assets::{
    cancel_asset_job, create_asset_job, download_entity_assets, get_asset_job, ingest_entity_asset,
    list_asset_jobs, plan_asset_downloads, serve_asset, upload_entity_asset,
};
use super::entities::{entities, entity_dates, entity_detail};
use super::entity_edit_review::review_entity_edit;
use super::episodes::{fetch_episodes, import_episodes, toggle_episode};
use super::error::ApiErrorLogged;
use super::external::{
    apply_external_candidate, external_provider_catalog, external_search, quick_add_entity,
    review_external_candidate,
};
use super::handlers::{
    activity, calendar, capabilities, config, duplicate_entity_type, health, home, languages,
    raw_settings_config, refresh, resolve_type_presets, save_raw_settings_config,
    save_settings_config, settings_config, type_presets, upcoming, vault_changes,
};
use super::import::{
    cancel_import_job, commit_import_job, create_import_job, export_import_plan, get_import_job,
    list_import_jobs, list_import_sources, pause_import_job, restore_import_plan,
    resume_import_job,
};
use super::lists::{
    add_list_item, create_list, delete_list, get_list, get_lists, remove_list_item, update_list,
};
use super::log::log_activity;
use super::mutations::{create_entity, delete_entity, update_entity};
use super::path_suggestions::path_suggestions;
use super::ratings::set_entity_rating;
use super::smart_lists::{
    create_smart_list, create_suggested_smart_lists, delete_smart_list, get_smart_list,
    preview_smart_list, set_smart_list_home, smart_list_results, smart_list_suggestions,
    update_smart_list,
};
use super::state::{ApiOptions, AppState};
use super::tags::tags;
use super::tasks::toggle_task;
use crate::calendar::{ActivityResponse, EntityDatesResponse, UpcomingResponse};
use crate::contract::ImportPlanSnapshot;
use crate::contract::{
    AnalyticsResponse, AssetDownloadJob, AssetDownloadJobListResponse, AssetDownloadPlan,
    AssetDownloadResponse, AssetIngestResponse, AssetUploadResponse, CalendarResponse,
    CapabilitiesResponse, CleanupQueuesResponse, ConfigResponse, CreateSuggestedSmartListsResponse,
    DeleteEntityResponse, DeleteListResponse, DuplicateEntityTypeResponse, EntityDetailResponse,
    EntityEditReviewResponse, EntityListResponse, EntityMutationResponse, EpisodeSyncResponse,
    ErrorResponse, ExternalProviderCatalogResponse, ExternalReviewResponse, ExternalSearchResponse,
    HealthResponse, HomeResponse, ImportJob, ImportJobListResponse, ImportSourceCatalogResponse,
    LanguagesResponse, ListDetail, ListsResponse, LogActivityResponse, PathSuggestionsResponse,
    QuickAddResponse, RawConfigResponse, ResolveTypePresetsResponse, SetEntityRatingResponse,
    SettingsConfigResponse, SmartListDetail, SmartListSuggestionsResponse, StatsResponse,
    TagsResponse, TypePresetsResponse, VaultChangesResponse, YearInReviewResponse,
};
use crate::secrets::SecretStore;
use crate::types::AppConfig;
use crate::vfs::Vfs;
use aide::axum::routing::{delete_with, get_with, post_with};
use aide::axum::ApiRouter;
use aide::openapi::{Info, OpenApi};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::{Json, Router};
use std::sync::Arc;
use std::time::Instant;
use tower_http::services::{ServeDir, ServeFile};
use tracing::Instrument;

/// Base64 of the engine's 25 MB asset cap, with headroom for the JSON envelope.
const UPLOAD_BODY_LIMIT: usize = 40 * 1024 * 1024;
/// Whole-library CSV imports (Goodreads/IMDb/Yamtrack) can be tens of MB.
const IMPORT_BODY_LIMIT: usize = 64 * 1024 * 1024;

/// Builds the router with an injected vault filesystem and inline app config —
/// the iOS entry point. The vault config and entities are read through `vault_fs`
/// and the app config comes from `app_config` instead of a file on disk.
pub fn router_with_vault(
    options: ApiOptions,
    vault_fs: Arc<dyn Vfs>,
    app_config: AppConfig,
    secret_store: Arc<dyn SecretStore>,
) -> Router {
    build_router(AppState::with_vault(
        options,
        vault_fs,
        app_config,
        secret_store,
    ))
}

/// Builds the router for the native runtimes (desktop / self-hosted web) with an
/// inline app config — so no app config file is required — and an injected secret
/// store. The vault filesystem is a [`NativeVfs`](crate::vfs::NativeVfs) rooted
/// at `app_config.vault_root`. Desktop passes a keyring-backed store and switches
/// vaults by rebuilding the router; web passes a
/// [`NativeSecretStore`](crate::secrets::NativeSecretStore) (env credentials + a
/// token-cache file).
pub fn router_native(
    options: ApiOptions,
    app_config: AppConfig,
    secret_store: Arc<dyn SecretStore>,
) -> Router {
    build_router(AppState::with_native_vault(
        options,
        app_config,
        secret_store,
    ))
}

fn build_router(state: AppState) -> Router {
    let web_dist_path = state.options.web_dist_path.clone();

    let mut api = openapi_base();
    let app = api_router()
        .with_state(state)
        .finish_api(&mut api)
        // `any`, not `get`: an unknown path under a non-GET method must still
        // answer the API's own JSON 404 instead of Axum's bare 405 with
        // `Allow: GET`, which reads like a real method mismatch to clients.
        .route("/api/{*path}", any(api_not_found))
        // Applied before the static-file fallback below, so it traces the API
        // routes only: a missing web asset is the browser's business, not a
        // server fault worth a log line.
        .layer(middleware::from_fn(trace_requests));

    if let Some(web_dist_path) = web_dist_path {
        app.fallback_service(
            ServeDir::new(&web_dist_path)
                .fallback(ServeFile::new(web_dist_path.join("index.html"))),
        )
    } else {
        app
    }
}

pub fn openapi() -> OpenApi {
    let mut api = openapi_base();
    let _ = api_router().finish_api(&mut api);
    api
}

fn openapi_base() -> OpenApi {
    OpenApi {
        info: Info {
            title: "KizunaShelf API".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            ..Info::default()
        },
        ..OpenApi::default()
    }
}

macro_rules! op {
    ($id:literal => $ok:ty [$($err:literal),*]) => {
        |op| {
            op.id($id)
                .response::<200, Json<$ok>>()
                $(.response::<$err, Json<ErrorResponse>>())*
        }
    };
}

macro_rules! method_router {
    (get($h:expr, $($op:tt)+) $($rest:tt)*) => {
        method_router!(@chain get_with($h, op!($($op)+)), $($rest)*)
    };
    (post($h:expr, $($op:tt)+) $($rest:tt)*) => {
        method_router!(@chain post_with($h, op!($($op)+)), $($rest)*)
    };
    (delete($h:expr, $($op:tt)+) $($rest:tt)*) => {
        method_router!(@chain delete_with($h, op!($($op)+)), $($rest)*)
    };
    (@chain $acc:expr, post($h:expr, $($op:tt)+) $($rest:tt)*) => {
        method_router!(@chain $acc.post_with($h, op!($($op)+)), $($rest)*)
    };
    (@chain $acc:expr, put($h:expr, $($op:tt)+) $($rest:tt)*) => {
        method_router!(@chain $acc.put_with($h, op!($($op)+)), $($rest)*)
    };
    (@chain $acc:expr, delete($h:expr, $($op:tt)+) $($rest:tt)*) => {
        method_router!(@chain $acc.delete_with($h, op!($($op)+)), $($rest)*)
    };
    (@chain $acc:expr, limit($limit:expr)) => {
        $acc.layer(axum::extract::DefaultBodyLimit::max($limit))
    };
    (@chain $acc:expr,) => {
        $acc
    };
}

macro_rules! api_routes {
    ($($path:literal => $($method:ident($($args:tt)*))+;)*) => {{
        ApiRouter::new()
            $(.api_route($path, method_router!($($method($($args)*))+)))*
    }};
}

fn api_router() -> ApiRouter<AppState> {
    aide::generate::infer_responses(false);
    api_routes! {
        "/api/health" => get(health, "getHealth" => HealthResponse [500]);
        "/api/refresh" => post(refresh, "refreshLibrary" => HealthResponse [500]);
        "/api/capabilities" => get(capabilities, "getCapabilities" => CapabilitiesResponse [500]);
        "/api/vault/changes" => get(vault_changes, "getVaultChanges" => VaultChangesResponse []);
        "/api/config" => get(config, "getConfig" => ConfigResponse [500]);
        "/api/settings/config" =>
            get(settings_config, "getSettingsConfig" => SettingsConfigResponse [500])
            put(save_settings_config, "saveSettingsConfig" => SettingsConfigResponse [403, 500]);
        "/api/settings/config/raw" =>
            get(raw_settings_config, "getRawSettingsConfig" => RawConfigResponse [500])
            put(save_raw_settings_config, "saveRawSettingsConfig" => RawConfigResponse [400, 403, 500]);
        "/api/settings/path-suggestions" => get(path_suggestions, "getPathSuggestions" => PathSuggestionsResponse [403, 500]);
        "/api/type-presets" => get(type_presets, "getTypePresets" => TypePresetsResponse []);
        "/api/type-presets/resolve" => post(resolve_type_presets, "resolveTypePresets" => ResolveTypePresetsResponse []);
        "/api/settings/entity-types/duplicate" => post(duplicate_entity_type, "duplicateEntityType" => DuplicateEntityTypeResponse [400]);
        "/api/languages" => get(languages, "getLanguages" => LanguagesResponse []);
        "/api/home" => get(home, "getHome" => HomeResponse [500]);
        "/api/stats" => get(stats, "getStats" => StatsResponse [500]);
        "/api/analytics" => get(analytics, "getAnalytics" => AnalyticsResponse [500]);
        "/api/year-in-review" => get(year_in_review, "getYearInReview" => YearInReviewResponse [500]);
        "/api/cleanup-queues" => get(cleanup_queues, "getCleanupQueues" => CleanupQueuesResponse [500]);
        "/api/calendar" => get(calendar, "getCalendar" => CalendarResponse [500]);
        "/api/activity" => get(activity, "getActivity" => ActivityResponse [500]);
        "/api/upcoming" => get(upcoming, "getUpcoming" => UpcomingResponse [500]);
        "/api/external/providers" => get(external_provider_catalog, "getExternalProviderCatalog" => ExternalProviderCatalogResponse []);
        "/api/external/search" => get(external_search, "searchExternalSources" => ExternalSearchResponse [400, 500]);
        "/api/external/quick-add" => post(quick_add_entity, "quickAddExternalEntity" => QuickAddResponse [400, 403, 409, 500]);
        "/api/entities" =>
            get(entities, "getEntities" => EntityListResponse [400, 500])
            post(create_entity, "createEntity" => EntityMutationResponse [400, 403, 409, 500]);
        "/api/entities/{id}/dates" => get(entity_dates, "getEntityDates" => EntityDatesResponse [404, 500]);
        "/api/entities/{id}" =>
            get(entity_detail, "getEntity" => EntityDetailResponse [404, 500])
            post(update_entity, "updateEntity" => EntityMutationResponse [400, 403, 404, 409, 500])
            delete(delete_entity, "deleteEntity" => DeleteEntityResponse [403, 404, 409, 500]);
        "/api/entities/{id}/rating" => post(set_entity_rating, "setEntityRating" => SetEntityRatingResponse [400, 403, 404, 409, 500]);
        "/api/entities/{id}/edit/review" => post(review_entity_edit, "reviewEntityEdit" => EntityEditReviewResponse [400, 404, 409, 500]);
        "/api/entities/{id}/external/review" => post(review_external_candidate, "reviewExternalCandidate" => ExternalReviewResponse [400, 404, 500]);
        "/api/entities/{id}/external/apply" => post(apply_external_candidate, "applyExternalCandidate" => EntityMutationResponse [400, 403, 404, 409, 500]);
        "/api/entities/{id}/episodes/watch" => post(toggle_episode, "toggleEpisode" => EntityDetailResponse [400, 403, 404, 409, 500]);
        "/api/entities/{id}/tasks/toggle" => post(toggle_task, "toggleTask" => EntityDetailResponse [400, 403, 404, 409, 500]);
        "/api/entities/{id}/episodes/fetch" => post(fetch_episodes, "fetchEpisodes" => EpisodeSyncResponse [400, 404, 500]);
        "/api/entities/{id}/episodes/import" => post(import_episodes, "importEpisodes" => EntityDetailResponse [400, 403, 404, 409, 500]);
        "/api/entities/{id}/log" => post(log_activity, "logActivity" => LogActivityResponse [400, 403, 404, 409, 500]);
        "/api/entities/{id}/assets/download" => post(download_entity_assets, "downloadEntityAssets" => AssetDownloadResponse [400, 403, 404, 409, 500]);
        "/api/asset-jobs" =>
            get(list_asset_jobs, "listAssetJobs" => AssetDownloadJobListResponse [500])
            post(create_asset_job, "createAssetJob" => AssetDownloadJob [400, 403, 500]);
        "/api/asset-jobs/{id}" => get(get_asset_job, "getAssetJob" => AssetDownloadJob [404, 500]);
        "/api/asset-jobs/{id}/cancel" => post(cancel_asset_job, "cancelAssetJob" => AssetDownloadJob [404, 500]);
        "/api/import/sources" => get(list_import_sources, "listImportSources" => ImportSourceCatalogResponse [500]);
        // CSV exports can exceed the default 2 MB body limit.
        "/api/import-jobs" =>
            get(list_import_jobs, "listImportJobs" => ImportJobListResponse [500])
            post(create_import_job, "createImportJob" => ImportJob [400, 403, 409, 500])
            limit(IMPORT_BODY_LIMIT);
        "/api/import-jobs/{id}" => get(get_import_job, "getImportJob" => ImportJob [404, 500]);
        "/api/import-jobs/{id}/snapshot" => get(export_import_plan, "exportImportPlan" => ImportPlanSnapshot [403, 404, 409, 500]);
        "/api/import-jobs/restore-plan" =>
            post(restore_import_plan, "restoreImportPlan" => ImportJob [400, 403, 409, 500])
            limit(IMPORT_BODY_LIMIT);
        "/api/import-jobs/{id}/commit" => post(commit_import_job, "commitImportJob" => ImportJob [400, 403, 404, 409, 500]);
        "/api/import-jobs/{id}/pause" => post(pause_import_job, "pauseImportJob" => ImportJob [400, 403, 404, 409, 500]);
        "/api/import-jobs/{id}/resume" => post(resume_import_job, "resumeImportJob" => ImportJob [400, 403, 404, 409, 500]);
        "/api/import-jobs/{id}/cancel" => post(cancel_import_job, "cancelImportJob" => ImportJob [404, 500]);
        "/api/asset-downloads/plan" => get(plan_asset_downloads, "planAssetDownloads" => AssetDownloadPlan [400, 403, 500]);
        "/api/entities/{id}/assets/ingest" => post(ingest_entity_asset, "ingestEntityAsset" => AssetIngestResponse [400, 403, 404, 500]);
        // Base64 inflates the payload; the default 2 MB limit would cap uploads far below 25 MB.
        "/api/entities/{id}/assets/upload" =>
            post(upload_entity_asset, "uploadEntityAsset" => AssetUploadResponse [400, 403, 404, 409, 500])
            limit(UPLOAD_BODY_LIMIT);
        "/api/tags" => get(tags, "getTags" => TagsResponse [500]);
        "/api/lists" =>
            get(get_lists, "getLists" => ListsResponse [500])
            post(create_list, "createList" => ListDetail [400, 403, 409, 500]);
        "/api/lists/{id}" =>
            get(get_list, "getList" => ListDetail [400, 404, 500])
            post(update_list, "updateList" => ListDetail [400, 403, 404, 409, 500])
            delete(delete_list, "deleteList" => DeleteListResponse [400, 403, 404, 500]);
        "/api/lists/{id}/items" => post(add_list_item, "addListItem" => ListDetail [400, 403, 404, 500]);
        "/api/lists/{id}/items/{entityId}" => delete(remove_list_item, "removeListItem" => ListDetail [400, 403, 404, 500]);
        "/api/smart-lists" => post(create_smart_list, "createSmartList" => SmartListDetail [400, 403, 409, 500]);
        "/api/smart-list-suggestions" =>
            get(smart_list_suggestions, "getSmartListSuggestions" => SmartListSuggestionsResponse [500])
            post(create_suggested_smart_lists, "createSuggestedSmartLists" => CreateSuggestedSmartListsResponse [400, 403, 409, 500]);
        "/api/smart-lists/{id}/home" => post(set_smart_list_home, "setSmartListHome" => SmartListDetail [400, 403, 404, 409, 500]);
        "/api/smart-lists/preview" => post(preview_smart_list, "previewSmartList" => EntityListResponse [400, 500]);
        "/api/smart-lists/{id}" =>
            get(get_smart_list, "getSmartList" => SmartListDetail [400, 404, 500])
            post(update_smart_list, "updateSmartList" => SmartListDetail [400, 403, 404, 409, 500])
            delete(delete_smart_list, "deleteSmartList" => DeleteListResponse [400, 403, 404, 500]);
        "/api/smart-lists/{id}/results" => get(smart_list_results, "getSmartListResults" => EntityListResponse [400, 404, 500]);
    }
    .route("/api/assets/{*path}", get(serve_asset))
}
/// The one place a request is traced, for all three runtimes. It opens the span
/// every other event in the request is nested under (so an `ApiError` failure
/// says which request produced it), times the round trip, and logs the failures
/// [`ApiError`] never sees.
///
/// That last part matters: every failure the app *decides* on logs its own
/// message on the way out, but a request axum rejects before a handler runs — a
/// query that didn't deserialize, a method the route doesn't take — builds no
/// `ApiError` at all, and would otherwise vanish without a trace. Those are
/// contract mismatches between a client and this router, which is exactly the
/// sort of thing that should not fail silently.
///
/// Access logging sits at `DEBUG`: a catalog rendering a page of covers produces
/// a burst of asset requests that would drown the events worth reading at `INFO`.
async fn trace_requests(request: Request, next: Next) -> Response {
    let span = tracing::info_span!(
        "request",
        method = %request.method(),
        path = %request.uri().path(),
    );
    async move {
        let started = Instant::now();
        let response = next.run(request).await;
        let status = response.status();
        let elapsed_ms = started.elapsed().as_millis();

        let handled = response.extensions().get::<ApiErrorLogged>().is_some();
        if !handled && (status.is_client_error() || status.is_server_error()) {
            if status == StatusCode::NOT_FOUND {
                tracing::debug!(elapsed_ms, "no route matched");
            } else {
                tracing::warn!(
                    status = status.as_u16(),
                    elapsed_ms,
                    "request rejected before reaching a handler",
                );
            }
        } else {
            tracing::debug!(status = status.as_u16(), elapsed_ms, "handled");
        }
        response
    }
    .instrument(span)
    .await
}

async fn api_not_found() -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse {
            error: "API route not found".to_string(),
        }),
    )
}
