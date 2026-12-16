use axum::http::{header, Method, Response, StatusCode};
use axum::Router;
use kizunashelf::api::{provider_credential_keys, router_native, tunnel, ApiOptions};
use kizunashelf::secrets::SecretStore;
use kizunashelf::types::AppConfig;
use std::env;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindowBuilder};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;
use tracing_subscriber::EnvFilter;

mod mcp;
mod secret_store;
mod vaults;

use secret_store::KeyringSecretStore;
use vaults::VaultStoreData;

/// Custom URI scheme used by the webview to load locally stored vault assets
/// (downloaded covers). It forwards to the in-process API `/api/assets` route so
/// binary image data is served directly rather than through the JSON command
/// bridge. Must match `DESKTOP_ASSET_SCHEME` in `apps/web/src/lib/asset-src.ts`,
/// which builds the URLs the webview requests against this scheme.
const ASSET_SCHEME: &str = "kizasset";

/// The vault list, in the app data directory.
const VAULTS_FILE: &str = "vaults.json";
/// The disposable persistent index cache, in the app cache directory.
const INDEX_CACHE_DIR: &str = "KizunaIndexCache";

/// Desktop runtime state. The API router is rebuilt whenever the active vault
/// changes (multi-vault switching), so it lives behind a mutex; it is `None`
/// when no vault is selected yet. Provider credentials + the OAuth token cache
/// are stored in the OS keychain via `secret_store`, shared across vaults.
struct DesktopState {
    api: Mutex<Option<Router>>,
    unsaved_changes: Mutex<bool>,
    vaults_path: PathBuf,
    cache_ttl: Duration,
    secret_store: Arc<dyn SecretStore>,
    /// Persistent index-cache directory (the OS cache dir, resolved at setup).
    /// Shared across vaults; per-vault entries are keyed inside it.
    index_cache_dir: PathBuf,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopApiResponse {
    status: u16,
    body: String,
    content_type: Option<String>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultInfo {
    name: String,
    path: String,
    active: bool,
}

/// Provider credentials as a `secret-key → value` map (e.g. `igdb_client_id`).
/// The key set is owned by the core provider registry, not duplicated here, so
/// adding a provider needs no change to this file or the credentials UI.
type Credentials = std::collections::BTreeMap<String, String>;

#[tauri::command]
async fn api_request(
    state: State<'_, DesktopState>,
    method: String,
    url: String,
    body: Option<String>,
) -> Result<DesktopApiResponse, String> {
    // Clone the current router out of the mutex so the lock isn't held across
    // the await; respond 503 when no vault is open (the UI shows the chooser).
    let router = state.api.lock().unwrap().clone();
    let Some(router) = router else {
        return Ok(DesktopApiResponse {
            status: 503,
            body: "{\"error\":\"No vault is open\"}".to_string(),
            content_type: Some("application/json".to_string()),
        });
    };
    let method = method
        .parse::<Method>()
        .map_err(|error| format!("Invalid method {method}: {error}"))?;
    let response = tunnel::run_json(router, method, &url, body.unwrap_or_default())
        .await
        .map_err(|error| error.to_string())?;
    let body = String::from_utf8(response.body)
        .map_err(|error| format!("API returned non-UTF-8 response: {error}"))?;

    Ok(DesktopApiResponse {
        status: response.status.as_u16(),
        body,
        content_type: response.content_type,
    })
}

// MARK: Vault management commands

#[tauri::command]
fn list_vaults(state: State<DesktopState>) -> Vec<VaultInfo> {
    vault_infos(&vaults::load(&state.vaults_path))
}

#[tauri::command]
async fn open_vault_manager(app: AppHandle) -> Result<(), String> {
    show_window(&app, "vault-manager")
}

#[tauri::command]
fn set_unsaved_changes(state: State<DesktopState>, dirty: bool) {
    *state.unsaved_changes.lock().unwrap() = dirty;
}

#[tauri::command]
async fn add_vault(
    app: AppHandle,
    state: State<'_, DesktopState>,
    path: String,
    discard_changes: bool,
) -> Result<Vec<VaultInfo>, String> {
    let name = vaults::name_for(&path);
    apply(&app, &state, discard_changes, true, |data| {
        data.add(name, path)
    })
}

#[tauri::command]
async fn create_vault(
    app: AppHandle,
    state: State<'_, DesktopState>,
    parent: String,
    name: String,
    discard_changes: bool,
) -> Result<Vec<VaultInfo>, String> {
    check_unsaved_changes(&state, discard_changes)?;
    let path = vaults::create_vault(&parent, &name).map_err(|error| error.to_string())?;
    let display = name.trim().to_string();
    apply(&app, &state, discard_changes, true, |data| {
        data.add(display, path)
    })
}

#[tauri::command]
async fn switch_vault(
    app: AppHandle,
    state: State<'_, DesktopState>,
    path: String,
    discard_changes: bool,
) -> Result<Vec<VaultInfo>, String> {
    apply(&app, &state, discard_changes, true, |data| {
        data.set_active(&path)
    })
}

#[tauri::command]
async fn remove_vault(
    app: AppHandle,
    state: State<'_, DesktopState>,
    path: String,
    discard_changes: bool,
) -> Result<Vec<VaultInfo>, String> {
    apply(&app, &state, discard_changes, false, |data| {
        data.remove(&path)
    })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum EntityFileAction {
    Reveal,
    Open,
    CopyPath,
}

#[tauri::command]
fn entity_file_action(
    app: AppHandle,
    state: State<DesktopState>,
    path: String,
    action: EntityFileAction,
) -> Result<(), String> {
    let root = vaults::load(&state.vaults_path)
        .active
        .ok_or_else(|| "No vault is open".to_string())?;
    let relative =
        kizunashelf::vfs::normalize_relative(&path).map_err(|error| error.to_string())?;
    let path = PathBuf::from(root).join(relative);

    match action {
        EntityFileAction::Reveal => app
            .opener()
            .reveal_item_in_dir(path)
            .map_err(|error| error.to_string()),
        EntityFileAction::Open => app
            .opener()
            .open_path(path.to_string_lossy(), None::<&str>)
            .map_err(|error| error.to_string()),
        EntityFileAction::CopyPath => app
            .clipboard()
            .write_text(path.to_string_lossy())
            .map_err(|error| error.to_string()),
    }
}

// MARK: Credentials commands (stored in the OS keychain)

#[tauri::command]
fn get_credentials(state: State<DesktopState>) -> Credentials {
    let store = &state.secret_store;
    provider_credential_keys()
        .into_iter()
        .map(|key| (key.to_string(), store.get(key).unwrap_or_default()))
        .collect()
}

#[tauri::command]
fn set_credentials(state: State<DesktopState>, credentials: Credentials) -> Result<(), String> {
    let store = &state.secret_store;
    // Only write keys the core registry actually declares, so a stale or crafted
    // payload can't stash arbitrary entries in the keychain.
    for key in provider_credential_keys() {
        if let Some(value) = credentials.get(key) {
            store
                .set(key, value.trim())
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

// MARK: AI assistant (MCP) commands

#[tauri::command]
fn mcp_launcher() -> Result<mcp::McpLauncher, String> {
    mcp::launcher().map_err(|error| error.to_string())
}

/// The webview's own clipboard API is not available on every platform.
#[tauri::command]
fn copy_text(app: AppHandle, text: String) -> Result<(), String> {
    app.clipboard()
        .write_text(text)
        .map_err(|error| error.to_string())
}

// MARK: Helpers

fn apply(
    app: &AppHandle,
    state: &DesktopState,
    discard_changes: bool,
    open_main: bool,
    mutate: impl FnOnce(&mut VaultStoreData),
) -> Result<Vec<VaultInfo>, String> {
    let mut data = vaults::load(&state.vaults_path);
    let previous = data.active.clone();
    mutate(&mut data);
    let changed = previous != data.active;
    if changed {
        check_unsaved_changes(state, discard_changes)?;
    }
    vaults::save(&state.vaults_path, &data).map_err(|error| error.to_string())?;
    if changed {
        rebuild_active(state, &data);
        *state.unsaved_changes.lock().unwrap() = false;
    }
    let infos = vault_infos(&data);
    app.emit("vaults-changed", &infos)
        .map_err(|error| error.to_string())?;
    if data.active.is_none() {
        show_window(app, "vault-manager")?;
        if let Some(window) = app.get_webview_window("main") {
            window.destroy().map_err(|error| error.to_string())?;
        }
    } else if open_main {
        show_window(app, "main")?;
        if let Some(window) = app.get_webview_window("vault-manager") {
            window.close().map_err(|error| error.to_string())?;
        }
    }
    Ok(infos)
}

fn check_unsaved_changes(state: &DesktopState, discard_changes: bool) -> Result<(), String> {
    if !discard_changes && *state.unsaved_changes.lock().unwrap() {
        return Err("vault_has_unsaved_changes".to_string());
    }
    Ok(())
}

fn show_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = match app.get_webview_window(label) {
        Some(window) => window,
        None => {
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == label)
                .ok_or_else(|| format!("Missing window configuration: {label}"))?;
            WebviewWindowBuilder::from_config(app, config)
                .and_then(|builder| builder.build())
                .map_err(|error| error.to_string())?
        }
    };
    window.unminimize().map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

fn rebuild_active(state: &DesktopState, data: &VaultStoreData) {
    let router = data.active.as_ref().map(|path| {
        build_router(
            path,
            state.cache_ttl,
            Arc::clone(&state.secret_store),
            state.index_cache_dir.clone(),
            Access::FULL,
        )
    });
    *state.api.lock().unwrap() = router;
}

fn vault_infos(data: &VaultStoreData) -> Vec<VaultInfo> {
    data.vaults
        .iter()
        .map(|entry| VaultInfo {
            name: entry.name.clone(),
            path: entry.path.clone(),
            active: data.active.as_deref() == Some(entry.path.as_str()),
        })
        .collect()
}

/// What a router built over a vault may change.
struct Access {
    settings: bool,
    content: bool,
}

impl Access {
    const FULL: Self = Self {
        settings: true,
        content: true,
    };
}

fn build_router(
    vault_root: &str,
    cache_ttl: Duration,
    secret_store: Arc<dyn SecretStore>,
    index_cache_dir: PathBuf,
    access: Access,
) -> Router {
    router_native(
        ApiOptions {
            // Desktop has no app config file; the app config is inline and the
            // frontend is served by Tauri (not this in-process router).
            cache_ttl,
            web_dist_path: None,
            settings_writable: access.settings,
            content_writable: access.content,
            // Persistent index cache (outside the vault, in the OS cache dir) to
            // speed up cold starts on large vaults. A disposable cache; per-vault
            // entries are keyed by vault identity inside the dir, so one dir is
            // shared across vaults.
            import_state_dir: None,
            index_cache_dir: Some(index_cache_dir),
            index_cache_identity: None,
            // The desktop frontend uses the reqwest-based download path; it never
            // hands the core a host file path, so this host-only surface stays off.
            host_asset_ingest: false,
        },
        AppConfig {
            vault_root: vault_root.to_string(),
            content_writable: Some(access.content),
        },
        secret_store,
    )
}

/// Serves a local vault asset by forwarding to the active router's
/// `/api/assets/{path}` route.
async fn forward_asset_request(
    app: AppHandle,
    request: tauri::http::Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let router = app.state::<DesktopState>().api.lock().unwrap().clone();
    let Some(api) = router else {
        return asset_error_response();
    };
    let uri = format!("/api/assets{}", request.uri().path());
    match tunnel::run_asset(api, &uri).await {
        Ok(response) => {
            let content_type = response
                .content_type
                .unwrap_or_else(|| "application/octet-stream".to_string());
            Response::builder()
                .status(response.status)
                .header(header::CONTENT_TYPE, content_type)
                .body(response.body)
                .unwrap_or_else(|_| asset_error_response())
        }
        Err(_) => asset_error_response(),
    }
}

fn asset_error_response() -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::INTERNAL_SERVER_ERROR)
        .body(Vec::new())
        .expect("static asset error response is valid")
}

fn cache_ttl() -> Duration {
    env::var("KIZUNASHELF_CACHE_TTL_MS")
        .ok()
        .and_then(|ttl| ttl.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or_else(|| Duration::from_millis(10_000))
}

/// Runs the desktop app, or the stdio MCP server when launched as `… mcp`.
pub fn run() -> ExitCode {
    if let Some(code) = mcp::run_if_requested() {
        return code;
    }
    init_tracing("info");
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                // Geometry only, and deliberately not the whole default set.
                //
                // Visibility is decided by the active vault, never restored.
                //
                // `DECORATIONS` is left out because the frame is a config
                // decision — `titleBarStyle: Overlay` on macOS — and a value
                // captured by an older build should not be able to override it.
                .with_state_flags(
                    StateFlags::SIZE
                        | StateFlags::POSITION
                        | StateFlags::MAXIMIZED
                        | StateFlags::FULLSCREEN,
                )
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol(ASSET_SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                responder.respond(forward_asset_request(app, request).await);
            });
        })
        .setup(|app| {
            let vaults_path = app.path().app_data_dir()?.join(VAULTS_FILE);
            // The OS cache dir (XDG_CACHE_HOME / ~/.cache on Linux, ~/Library/Caches
            // on macOS, %LOCALAPPDATA% on Windows), resolved the same way as the app
            // data dir above. Holds the disposable persistent index cache.
            let index_cache_dir = app.path().app_cache_dir()?.join(INDEX_CACHE_DIR);
            let cache_ttl = cache_ttl();
            let secret_store: Arc<dyn SecretStore> = Arc::new(KeyringSecretStore::new());

            let data = vaults::load(&vaults_path);
            let initial_window = if data.active.is_some() {
                "main"
            } else {
                "vault-manager"
            };
            let api = data.active.as_ref().map(|path| {
                build_router(
                    path,
                    cache_ttl,
                    Arc::clone(&secret_store),
                    index_cache_dir.clone(),
                    Access::FULL,
                )
            });
            app.manage(DesktopState {
                api: Mutex::new(api),
                unsaved_changes: Mutex::new(false),
                vaults_path,
                cache_ttl,
                secret_store,
                index_cache_dir,
            });
            show_window(app.handle(), initial_window).map_err(std::io::Error::other)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                *window
                    .state::<DesktopState>()
                    .unsaved_changes
                    .lock()
                    .unwrap() = false;
            }
        })
        .invoke_handler(tauri::generate_handler![
            api_request,
            list_vaults,
            open_vault_manager,
            set_unsaved_changes,
            add_vault,
            create_vault,
            switch_vault,
            remove_vault,
            entity_file_action,
            get_credentials,
            set_credentials,
            mcp_launcher,
            copy_text
        ])
        .run(tauri::generate_context!())
        .expect("failed to run KizunaShelf desktop app");
    ExitCode::SUCCESS
}

/// Sends the core's `tracing` events to stderr, filtered by the standard
/// `RUST_LOG` (`default_filter` when unset). Colored only in a terminal: an MCP
/// client collects stderr into a log file. `try_init` rather than `init` so a
/// second call — or a host that already installed a subscriber — is a no-op
/// instead of a panic on startup.
fn init_tracing(default_filter: &str) {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_filter)),
        )
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .try_init();
}
