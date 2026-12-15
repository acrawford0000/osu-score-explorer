//! Open and reveal files previously exported and verified by Explorer.

use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::SystemTime,
};

#[cfg(any(test, feature = "desktop"))]
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
#[cfg(feature = "desktop")]
use tauri::{AppHandle, Manager, State};
#[cfg(feature = "desktop")]
use tauri_plugin_dialog::DialogExt;

#[cfg(any(test, feature = "desktop"))]
const SETTINGS_KEY: &str = "replay_launchers_v1";
const RECENT_EXPORTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Client {
    Stable,
    Lazer,
}

impl Client {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "osu!stable",
            Self::Lazer => "osu!lazer",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    #[default]
    Default,
    Stable,
    Lazer,
}

impl Destination {
    fn client(self) -> Option<Client> {
        match self {
            Self::Default => None,
            Self::Stable => Some(Client::Stable),
            Self::Lazer => Some(Client::Lazer),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Launchers {
    stable: Option<PathBuf>,
    lazer: Option<PathBuf>,
    preferred: Destination,
}

impl Launchers {
    pub fn preferred(&self) -> Destination {
        self.preferred
    }

    pub fn launcher(&self, client: Client) -> Option<&Path> {
        match client {
            Client::Stable => self.stable.as_deref(),
            Client::Lazer => self.lazer.as_deref(),
        }
    }

    pub fn set_launcher(&mut self, client: Client, path: Option<PathBuf>) {
        if path.is_none() && self.preferred.client() == Some(client) {
            self.preferred = Destination::Default;
        }
        match client {
            Client::Stable => self.stable = path,
            Client::Lazer => self.lazer = path,
        }
    }

    pub fn prefer(&mut self, destination: Destination) -> Result<(), String> {
        if let Some(client) = destination.client()
            && self.launcher(client).is_none()
        {
            return Err(format!("Choose the {} launcher first.", client.label()));
        }
        self.preferred = destination;
        Ok(())
    }
}

#[cfg(any(test, feature = "desktop"))]
fn read_settings(db: &Connection) -> Result<Launchers, String> {
    let saved: Option<String> = db
        .query_row(
            "SELECT data FROM metadata WHERE key=?1",
            [SETTINGS_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|err| format!("Could not read replay settings: {err}"))?;
    saved.map_or_else(
        || Ok(Launchers::default()),
        |data| {
            serde_json::from_str(&data)
                .map_err(|err| format!("Could not read replay launchers: {err}"))
        },
    )
}

#[cfg(any(test, feature = "desktop"))]
fn edit_settings(
    db: &mut Connection,
    edit: impl FnOnce(&mut Launchers) -> Result<(), String>,
) -> Result<Launchers, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|err| format!("Could not start saving replay settings: {err}"))?;
    let mut settings = read_settings(&tx)?;
    edit(&mut settings)?;
    let json = serde_json::to_string(&settings)
        .map_err(|err| format!("Could not encode replay settings: {err}"))?;
    tx.execute(
        "INSERT OR REPLACE INTO metadata(key,data) VALUES(?1,?2)",
        params![SETTINGS_KEY, json],
    )
    .map_err(|err| format!("Could not save replay settings: {err}"))?;
    tx.commit()
        .map_err(|err| format!("Could not finish saving replay settings: {err}"))?;
    Ok(settings)
}

#[cfg(feature = "desktop")]
fn settings_db(app: &AppHandle) -> Result<Connection, String> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|err| format!("Could not find Explorer's settings: {err}"))?;
    crate::library::db(&path.join("library.sqlite"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExportedFile {
    canonical_path: PathBuf,
    bytes: u64,
    modified: SystemTime,
}

impl ExportedFile {
    fn read(path: &Path) -> Result<Self, String> {
        let canonical_path = path
            .canonicalize()
            .map_err(|err| format!("Could not locate the exported replay: {err}"))?;
        let metadata = fs::metadata(&canonical_path)
            .map_err(|err| format!("Could not verify the exported replay: {err}"))?;
        if !has_extension(&canonical_path, "osr") || !metadata.is_file() {
            return Err("The exported replay must be an .osr file.".into());
        }
        Ok(Self {
            canonical_path,
            bytes: metadata.len(),
            modified: metadata
                .modified()
                .map_err(|err| format!("Could not verify the replay's write time: {err}"))?,
        })
    }
}

#[derive(Clone, Default)]
pub struct ReplayActions {
    exports: Arc<Mutex<VecDeque<(PathBuf, ExportedFile)>>>,
}

impl ReplayActions {
    /// Register a replay only after the verified export was written successfully.
    pub fn record_export(&self, path: &Path) {
        let Ok(export) = ExportedFile::read(path) else {
            return;
        };
        if let Ok(mut entries) = self.exports.lock() {
            entries.retain(|(key, _)| key != path);
            if entries.len() >= RECENT_EXPORTS {
                entries.pop_front();
            }
            entries.push_back((path.to_path_buf(), export));
        }
    }

    /// Revalidate a file recorded after export and return a shell-compatible path.
    pub fn exported_path(&self, path: &Path) -> Result<PathBuf, String> {
        self.verified_export(path).map(shell_path)
    }

    /// Resolve an explicit game's launcher after revalidating the exported replay.
    /// Returns false if the caller should use the system file association.
    pub fn open_with(
        &self,
        settings: &Launchers,
        destination: Destination,
        path: &Path,
    ) -> Result<bool, String> {
        let Some(client) = destination.client() else {
            return Ok(false);
        };
        launch_explicit(settings, client, &self.exported_path(path)?)?;
        Ok(true)
    }

    /// Open a verified replay through the Windows file-type association.
    #[cfg(windows)]
    pub fn open_associated(&self, path: &Path) -> Result<(), String> {
        native_shell::open_document(&self.exported_path(path)?)
    }

    /// Reveal a verified replay in Windows File Explorer.
    #[cfg(windows)]
    pub fn reveal_export(&self, path: &Path) -> Result<(), String> {
        let replay = self.exported_path(path)?;
        native_shell::reveal(&replay).or_else(|error| {
            let parent = replay.parent().ok_or(error)?;
            native_shell::open_document(parent)
        })
    }

    fn verified_export(&self, path: &Path) -> Result<PathBuf, String> {
        // Reject paths outside the export registry before performing filesystem lookup.
        let saved = self
            .exports
            .lock()
            .map_err(|_| "Could not read recent replay exports.".to_owned())?
            .iter()
            .find(|(key, _)| key == path)
            .map(|(_, export)| export.clone())
            .ok_or("Export this replay again to open it from Explorer.")?;
        let current = ExportedFile::read(path)?;
        if current != saved {
            return Err("The replay file changed after export. Export it again to open it.".into());
        }
        Ok(saved.canonical_path)
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
}

pub fn verified_launcher(path: &Path) -> Result<PathBuf, String> {
    // Keep the absolute path chosen by the native dialog. Unix launcher symlinks
    // are common, and using their path preserves the app's invocation name.
    if !path.is_absolute() {
        return Err("Choose the full path to an installed osu! launcher.".into());
    }
    let metadata =
        fs::metadata(path).map_err(|err| format!("Could not find the selected launcher: {err}"))?;
    #[cfg(windows)]
    if metadata.is_file()
        && has_extension(path, "exe")
        && has_extension(&path.canonicalize().map_err(|err| err.to_string())?, "exe")
    {
        return Ok(path.to_path_buf());
    }
    #[cfg(target_os = "macos")]
    if metadata.is_dir() && has_extension(path, "app") {
        return Ok(path.to_path_buf());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 {
            return Ok(path.to_path_buf());
        }
    }
    Err("Choose an executable osu! launcher or a supported application bundle.".into())
}

fn launch_command(launcher: &Path, replay: &Path) -> Command {
    #[cfg(target_os = "macos")]
    if has_extension(launcher, "app") {
        let mut command = Command::new("/usr/bin/open");
        command.arg("-a").arg(launcher).arg(replay);
        return command;
    }
    let mut command = Command::new(launcher);
    command.arg(replay);
    #[cfg(windows)]
    if let Some(install) = launcher.parent() {
        // Stable installations can use their working directory for game data.
        command.current_dir(install);
    }
    command
}

fn shell_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str() {
        // Canonical paths from the export are extended Win32 paths. Windows
        // file associations and older game clients expect conventional DOS/UNC.
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(dos) = text.strip_prefix(r"\\?\")
            && dos.as_bytes().get(1) == Some(&b':')
        {
            return PathBuf::from(dos);
        }
    }
    path
}

#[cfg(windows)]
mod native_shell {
    use std::{os::windows::ffi::OsStrExt, path::Path, ptr};
    use windows_sys::Win32::{
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };

    struct Apartment;
    impl Apartment {
        fn enter() -> Result<Self, String> {
            // SAFETY: the reserved pointer is null. Each successful call owns
            // one initialization of this thread and is balanced in Drop.
            let result = unsafe {
                CoInitializeEx(
                    ptr::null(),
                    (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
                )
            };
            if result < 0 {
                return Err(format!(
                    "Could not initialize the Windows shell ({result:#x})."
                ));
            }
            Ok(Self)
        }
    }
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: this thread successfully initialized COM in enter().
            unsafe {
                CoUninitialize();
            }
        }
    }

    pub(super) fn open_document(path: &Path) -> Result<(), String> {
        let _apartment = Apartment::enter()?;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: the file path is NUL-terminated and kept alive for the call.
        // The optional arguments are null so Windows uses the registered verb.
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                ptr::null(),
                path.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err(format!(
                "Windows could not open the file ({})",
                result as isize
            ));
        }
        Ok(())
    }

    pub(super) fn reveal(path: &Path) -> Result<(), String> {
        let _apartment = Apartment::enter()?;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: the path is an absolute, NUL-terminated UTF-16 file path.
        let item = unsafe { ILCreateFromPathW(path.as_ptr()) };
        if item.is_null() {
            return Err("Windows could not locate the exported replay.".into());
        }
        // SAFETY: the item is valid until the matching ILFree below. Passing
        // zero children asks Windows to select the file named by the full PIDL.
        let result = unsafe {
            let result = SHOpenFolderAndSelectItems(item, 0, ptr::null(), 0);
            ILFree(item);
            result
        };
        if result < 0 {
            return Err(format!(
                "Windows could not show the exported replay ({result:#x})."
            ));
        }
        Ok(())
    }
}

#[cfg(feature = "desktop")]
fn launch_replay(
    settings: &Launchers,
    destination: Option<Destination>,
    replay: &Path,
) -> Result<(), String> {
    let Some(client) = destination.unwrap_or(settings.preferred).client() else {
        return tauri_plugin_opener::open_path(replay, None::<&str>).map_err(|err| {
            format!(
                "Could not open this replay with the system default. Set an .osr association or choose an osu! launcher in Library & settings. ({err})"
            )
        });
    };
    launch_explicit(settings, client, replay)
}

fn launch_explicit(settings: &Launchers, client: Client, replay: &Path) -> Result<(), String> {
    let launcher = settings.launcher(client).ok_or_else(|| {
        format!(
            "Choose an {} launcher in Library & settings first.",
            client.label()
        )
    })?;
    let launcher = verified_launcher(launcher).map_err(|err| {
        format!(
            "{err} Choose the {} launcher again in Library & settings.",
            client.label()
        )
    })?;
    let mut command = launch_command(&launcher, replay);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "macos")]
    if has_extension(&launcher, "app") {
        let status = command
            .status()
            .map_err(|err| format!("Could not open {}: {err}", client.label()))?;
        return if status.success() {
            Ok(())
        } else {
            Err(format!(
                "macOS could not open this replay with {} ({status}).",
                client.label()
            ))
        };
    }
    let child = command
        .spawn()
        .map_err(|err| format!("Could not open {}: {err}", client.label()))?;
    #[cfg(unix)]
    std::thread::spawn(move || {
        // Reap the launcher when it exits without waiting for it in the app.
        let mut child = child;
        let _ = child.wait();
    });
    #[cfg(not(unix))]
    {
        // Windows closes the process handle on drop without terminating it.
        drop(child);
    }
    Ok(())
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) async fn reveal_replay(
    path: String,
    actions: State<'_, ReplayActions>,
) -> Result<(), String> {
    let actions = actions.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let replay = shell_path(actions.verified_export(Path::new(&path))?);
        tauri_plugin_opener::reveal_item_in_dir(&replay).map_err(|err| {
            format!("The replay was saved, but its folder could not be opened: {err}")
        })
    })
    .await
    .map_err(|err| format!("Could not show the replay in its folder: {err}"))?
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) async fn open_replay(
    app: AppHandle,
    path: String,
    destination: Option<Destination>,
    actions: State<'_, ReplayActions>,
) -> Result<(), String> {
    let actions = actions.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let replay = shell_path(actions.verified_export(Path::new(&path))?);
        launch_replay(&read_settings(&settings_db(&app)?)?, destination, &replay)
    })
    .await
    .map_err(|err| format!("Could not open the replay: {err}"))?
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) async fn get_replay_launchers(app: AppHandle) -> Result<Launchers, String> {
    tauri::async_runtime::spawn_blocking(move || read_settings(&settings_db(&app)?))
        .await
        .map_err(|err| format!("Could not load replay settings: {err}"))?
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) async fn choose_replay_launcher(
    app: AppHandle,
    window: tauri::WebviewWindow,
    client: Client,
) -> Result<Launchers, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picker = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(format!("Choose the {} launcher", client.label()));
        #[cfg(windows)]
        let picker = picker.add_filter("Windows applications", &["exe"]);
        let Some(selection) = picker.blocking_pick_file() else {
            return read_settings(&settings_db(&app)?);
        };
        let path = selection
            .into_path()
            .map_err(|err| format!("Choose a local launcher: {err}"))?;
        let launcher = verified_launcher(&path)?;
        edit_settings(&mut settings_db(&app)?, |settings| {
            settings.set_launcher(client, Some(launcher));
            Ok(())
        })
    })
    .await
    .map_err(|err| format!("Could not choose an osu! launcher: {err}"))?
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) async fn clear_replay_launcher(
    app: AppHandle,
    client: Client,
) -> Result<Launchers, String> {
    tauri::async_runtime::spawn_blocking(move || {
        edit_settings(&mut settings_db(&app)?, |settings| {
            settings.set_launcher(client, None);
            Ok(())
        })
    })
    .await
    .map_err(|err| format!("Could not clear the launcher: {err}"))?
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub(crate) async fn set_replay_preference(
    app: AppHandle,
    destination: Destination,
) -> Result<Launchers, String> {
    tauri::async_runtime::spawn_blocking(move || {
        edit_settings(&mut settings_db(&app)?, |settings| {
            settings.prefer(destination)
        })
    })
    .await
    .map_err(|err| format!("Could not save the replay launcher preference: {err}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("sx-replay-{}-{stamp}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_unchanged_session_exports_can_be_opened() {
        let dir = TempFolder::new();
        let replay = dir.0.join("Space & ü - replay.osr");
        let other = dir.0.join("Other.osr");
        fs::write(&replay, b"valid export fixture").unwrap();
        fs::write(&other, b"separate osr file").unwrap();
        let actions = ReplayActions::default();
        actions.record_export(&replay);
        assert_eq!(
            actions.verified_export(&replay).unwrap(),
            replay.canonicalize().unwrap()
        );
        assert!(
            actions
                .verified_export(&other)
                .unwrap_err()
                .contains("Export this replay again")
        );
        fs::write(&replay, b"replacement with a different length").unwrap();
        assert!(
            actions
                .verified_export(&replay)
                .unwrap_err()
                .contains("changed after export")
        );
        fs::remove_file(&replay).unwrap();
        assert!(
            actions
                .verified_export(&replay)
                .unwrap_err()
                .contains("Could not locate")
        );
    }

    #[test]
    fn explicit_launch_passes_the_replay_as_one_plain_argument() {
        let program = PathBuf::from(if cfg!(windows) {
            "C:\\Game install\\osu!.exe"
        } else {
            "/Games/Game install/osu!.AppImage"
        });
        let replay = PathBuf::from(if cfg!(windows) {
            "C:\\Replays & games\\ø, & safe.osr"
        } else {
            "/Replays & games/ø, & safe.osr"
        });
        let command = launch_command(&program, &replay);
        assert_eq!(command.get_program(), program.as_os_str());
        assert_eq!(command.get_args().collect::<Vec<_>>(), [replay.as_os_str()]);
    }

    #[cfg(windows)]
    #[test]
    fn game_associations_receive_standard_dos_and_unc_paths() {
        assert_eq!(
            shell_path(PathBuf::from(r"\\?\C:\Replays\test.osr")),
            PathBuf::from(r"C:\Replays\test.osr")
        );
        assert_eq!(
            shell_path(PathBuf::from(r"\\?\UNC\server\share\test.osr")),
            PathBuf::from(r"\\server\share\test.osr")
        );
    }

    #[test]
    fn clearing_the_preferred_client_preserves_the_other_launcher() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE metadata(key TEXT PRIMARY KEY,data TEXT NOT NULL)")
            .unwrap();
        let stable = PathBuf::from("selected-stable.exe");
        let lazer = PathBuf::from("selected-lazer.exe");
        assert_eq!(read_settings(&db).unwrap().preferred, Destination::Default);
        assert!(edit_settings(&mut db, |value| value.prefer(Destination::Stable)).is_err());
        edit_settings(&mut db, |value| {
            value.set_launcher(Client::Stable, Some(stable));
            value.set_launcher(Client::Lazer, Some(lazer.clone()));
            value.prefer(Destination::Stable)
        })
        .unwrap();
        assert_eq!(read_settings(&db).unwrap().preferred, Destination::Stable);
        edit_settings(&mut db, |value| {
            value.set_launcher(Client::Stable, None);
            Ok(())
        })
        .unwrap();
        let settings = read_settings(&db).unwrap();
        assert_eq!(settings.preferred, Destination::Default);
        assert!(settings.launcher(Client::Stable).is_none());
        assert_eq!(settings.launcher(Client::Lazer), Some(lazer.as_path()));
    }
}
