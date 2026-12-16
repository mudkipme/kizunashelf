//! `kizunashelf-desktop mcp`: the library as an MCP server over stdin/stdout.
//!
//! An MCP client launches the app's own executable with this argument, so there
//! is nothing extra to install and no port or token to configure. It runs before
//! (and instead of) Tauri: no window, no event loop, no display needed. It may run
//! next to the app itself; both work on the same files, guarded by revisions.

use crate::secret_store::KeyringSecretStore;
use crate::{build_router, cache_ttl, vaults, Access, INDEX_CACHE_DIR, VAULTS_FILE};
use anyhow::{bail, Context, Result};
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

const SUBCOMMAND: &str = "mcp";
const USAGE: &str = "usage: kizunashelf-desktop mcp [--vault <absolute path>] [--allow-writes]";
/// `identifier` in `tauri.conf.json`, which names the app's data and cache
/// directories. Tauri only resolves those for a running app.
const APP_IDENTIFIER: &str = "me.mudkip.kizunashelf-desktop";

#[derive(Debug, Default, PartialEq)]
struct Options {
    /// Defaults to the vault open in the app.
    vault: Option<PathBuf>,
    allow_writes: bool,
}

/// Runs the server when the process was launched for it, returning its exit code
/// once the client disconnects. `None` means this is an ordinary app launch.
pub fn run_if_requested() -> Option<ExitCode> {
    let mut args = env::args_os().skip(1);
    if args.next()? != SUBCOMMAND {
        return None;
    }
    // Stdout belongs to the protocol, and clients tend to show stderr as errors.
    crate::init_tracing("warn");
    Some(match Options::parse(args).and_then(serve) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("KizunaShelf: {error:#}");
            ExitCode::FAILURE
        }
    })
}

impl Options {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self> {
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--allow-writes") => options.allow_writes = true,
                Some("--vault") => {
                    let path = PathBuf::from(args.next().context(USAGE)?);
                    // Clients start servers from arbitrary directories, and an
                    // AppImage changes directory before the app runs.
                    if !path.is_absolute() {
                        bail!("--vault needs an absolute path, got {}", path.display());
                    }
                    options.vault = Some(path);
                }
                _ => bail!("unknown argument {}\n{USAGE}", arg.to_string_lossy()),
            }
        }
        Ok(options)
    }
}

fn serve(options: Options) -> Result<()> {
    let data_dir = dirs::data_dir()
        .context("could not find the app data directory")?
        .join(APP_IDENTIFIER);
    let index_cache_dir = dirs::cache_dir()
        .context("could not find the cache directory")?
        .join(APP_IDENTIFIER)
        .join(INDEX_CACHE_DIR);
    let vault = resolve_vault(options.vault, &data_dir.join(VAULTS_FILE))?;
    let api = build_router(
        vault
            .to_str()
            .context("the vault path is not valid UTF-8")?,
        cache_ttl(),
        Arc::new(KeyringSecretStore::new()),
        index_cache_dir,
        Access {
            settings: false,
            content: options.allow_writes,
        },
    );
    tauri::async_runtime::block_on(kizunashelf::mcp::serve_stdio(api, options.allow_writes))
}

fn resolve_vault(explicit: Option<PathBuf>, vaults_path: &Path) -> Result<PathBuf> {
    let vault = explicit
        .or_else(|| vaults::load(vaults_path).active.map(PathBuf::from))
        .context("no vault is open in the app; open one there or pass --vault <absolute path>")?;
    if !vault.is_dir() {
        bail!("the vault folder {} is not available", vault.display());
    }
    Ok(vault)
}

/// How an MCP client on this machine starts this copy of the app.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLauncher {
    path: String,
    /// The path stops working when the app quits, so it must not be configured.
    temporary: bool,
}

pub fn launcher() -> Result<McpLauncher> {
    let path = launch_path(
        env::current_exe()?,
        env::var_os("APPIMAGE").map(PathBuf::from),
        env::var_os("APPDIR").map(PathBuf::from),
    );
    Ok(McpLauncher {
        temporary: is_translocated(&path),
        path: path
            .into_os_string()
            .into_string()
            .ok()
            .context("the app's path is not valid UTF-8")?,
    })
}

/// The file to launch for the running executable. Inside an AppImage that is the
/// AppImage itself, since its contents sit on a mount that lasts one launch. Both
/// variables are inherited by child processes, so they count only when the
/// executable really is inside `appdir` — not when, say, an AppImage terminal
/// started an installed copy of the app.
fn launch_path(exe: PathBuf, appimage: Option<PathBuf>, appdir: Option<PathBuf>) -> PathBuf {
    let inside = appdir
        .and_then(|dir| dir.canonicalize().ok())
        .zip(exe.canonicalize().ok())
        .is_some_and(|(dir, exe)| exe.starts_with(dir));
    appimage.filter(|_| inside).unwrap_or(exe)
}

/// macOS runs a downloaded app from a random read-only mount until it has been
/// moved to another folder, such as Applications.
fn is_translocated(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str() == "AppTranslocation")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options> {
        Options::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn writes_need_an_explicit_flag() {
        assert_eq!(parse(&[]).unwrap(), Options::default());
        let vault = env::temp_dir();
        let options = parse(&["--vault", vault.to_str().unwrap(), "--allow-writes"]).unwrap();
        assert!(options.allow_writes);
        assert_eq!(options.vault, Some(vault));
    }

    #[test]
    fn rejects_arguments_it_would_otherwise_misread() {
        for args in [
            &["--allow-write"][..],
            &["--vault"],
            &["--vault", "relative/vault"],
            &["--vault", "~/vault"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn uses_the_open_vault_unless_one_is_named() {
        let dir = env::temp_dir().join(format!("kizunashelf-mcp-{}", std::process::id()));
        let (open, other) = (dir.join("open"), dir.join("other"));
        std::fs::create_dir_all(&open).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let store = dir.join(VAULTS_FILE);
        assert!(resolve_vault(None, &store).is_err());

        let mut data = vaults::VaultStoreData::default();
        data.add("Open".to_string(), open.to_string_lossy().into_owned());
        vaults::save(&store, &data).unwrap();
        assert_eq!(resolve_vault(None, &store).unwrap(), open);
        assert_eq!(resolve_vault(Some(other.clone()), &store).unwrap(), other);
        assert!(resolve_vault(Some(dir.join("missing")), &store).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_identifier_matches_the_tauri_config() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], APP_IDENTIFIER);
    }

    #[test]
    fn launches_the_appimage_only_from_inside_it() {
        let exe = env::current_exe().unwrap();
        let appimage = PathBuf::from("/apps/KizunaShelf.AppImage");
        let launch = |appdir: Option<&Path>| {
            launch_path(
                exe.clone(),
                Some(appimage.clone()),
                appdir.map(Path::to_path_buf),
            )
        };
        assert_eq!(launch(exe.parent()), appimage);
        assert_eq!(launch(Some(Path::new("/tmp/.mount_other"))), exe);
        assert_eq!(launch(None), exe);
        assert_eq!(launch_path(exe.clone(), None, None), exe);
    }

    #[test]
    fn recognizes_a_translocated_app() {
        let binary = "KizunaShelf.app/Contents/MacOS/kizunashelf-desktop";
        let translocated = format!("/private/var/folders/x/T/AppTranslocation/1A2B/d/{binary}");
        assert!(is_translocated(Path::new(&translocated)));
        assert!(!is_translocated(&Path::new("/Applications").join(binary)));
    }
}
