//! Only a registered Windows installer build may stage or install an update.
//! The webview never supplies an installer path, URL, signature, or command line.
use super::Store;
use serde::Serialize;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::{RwLock, RwLockReadGuard, Semaphore};

const RELEASES: &str = "https://github.com/acrawford0000/osu-score-explorer/releases";
const BUSY: &str =
    "Finish or pause active imports, downloads, calculations and exports before updating.";
const INVALID: &str = "The update could not be verified. Download it again or use GitHub Releases.";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Release {
    version: String,
    notes: String,
    ready: bool,
}

#[derive(Serialize)]
pub(super) struct Startup {
    installed: bool,
    release: Option<Release>,
    warning: Option<String>,
}

struct Candidate {
    update: Update,
    ready: bool,
}

impl Candidate {
    fn summary(&self) -> Release {
        Release {
            version: self.update.version.clone(),
            notes: self
                .update
                .body
                .as_deref()
                .unwrap_or_default()
                .chars()
                .take(4000)
                .collect(),
            ready: self.ready,
        }
    }
}

pub(super) struct Updates {
    root: PathBuf,
    candidate: Mutex<Option<Candidate>>,
    transfer: Semaphore,
    cancel: tokio::sync::watch::Sender<()>,
    scheduled: AtomicBool,
    installing: AtomicBool,
    activity: RwLock<()>,
    instance: Option<fs::File>,
}

impl Updates {
    pub(super) fn new(root: PathBuf) -> std::io::Result<Self> {
        // Passive NSIS can close other instances. Hold a shared lease for this
        // process so installation is only permitted with a single instance.
        let instance = if installed() {
            fs::create_dir_all(&root)?;
            let lease = fs::File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(root.join("instances.lock"))?;
            lease.try_lock_shared()?;
            Some(lease)
        } else {
            None
        };
        Ok(Self {
            instance,
            root,
            candidate: Mutex::default(),
            transfer: Semaphore::new(1),
            cancel: tokio::sync::watch::Sender::new(()),
            scheduled: AtomicBool::new(false),
            installing: AtomicBool::new(false),
            activity: RwLock::new(()),
        })
    }

    // A nonblocking reader spans each write command, including its worker await.
    // A writer excludes new work between the final idle check and process exit.
    pub(super) fn work(&self) -> Result<RwLockReadGuard<'_, ()>, String> {
        self.activity
            .try_read()
            .map_err(|_| "An update is being installed.".into())
    }

    fn candidate(&self) -> Result<std::sync::MutexGuard<'_, Option<Candidate>>, String> {
        self.candidate
            .lock()
            .map_err(|_| "Restart Score Explorer to retry the update.".into())
    }

    fn clear(&self) -> Result<(), String> {
        for name in ["latest.json", "update.exe"] {
            if let Err(error) = fs::remove_file(self.root.join(name))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                return Err(format!("Could not remove the previous download ({error})."));
            }
        }
        Ok(())
    }

    fn restore(&self, app: &AppHandle) -> Result<Option<Candidate>, String> {
        let file = self.root.join("latest.json");
        if !file.exists() {
            self.clear()?;
            return Ok(None);
        }
        let raw =
            serde_json::from_slice(&fs::read(file).map_err(|_| INVALID)?).map_err(|_| INVALID)?;
        let Some(update) = app
            .updater()
            .map_err(|_| INVALID)?
            .restore_update(raw)
            .map_err(|_| INVALID)?
        else {
            self.clear()?;
            return Ok(None);
        };
        validate(&update)?;
        update.verify(&self.read()?).map_err(|_| INVALID)?;
        Ok(Some(Candidate {
            update,
            ready: true,
        }))
    }

    fn read(&self) -> Result<Vec<u8>, String> {
        fs::read(self.root.join("update.exe")).map_err(|_| INVALID.into())
    }

    fn stage(&self, update: &Update, bytes: &[u8]) -> Result<(), String> {
        // Commit metadata last. A partial download is never offered after a crash.
        self.clear()?;
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&self.root)?;
            fs::write(self.root.join("update.exe"), bytes)?;
            fs::write(
                self.root.join("latest.json"),
                serde_json::to_vec(&update.raw_json)?,
            )
        };
        write().map_err(|error| format!("Could not save the update ({error})."))
    }
}

#[cfg(target_os = "windows")]
fn installed() -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    if !matches!(bundle_type(), Some(BundleType::Nsis)) {
        return false;
    }
    let Ok(path) = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Score Explorer")
        .and_then(|key| key.get_string("InstallLocation"))
    else {
        return false;
    };
    let expected = std::path::Path::new(path.trim_matches('"')).join("score-explorer.exe");
    matches!((std::env::current_exe().and_then(fs::canonicalize), expected.canonicalize()),
        (Ok(actual), Ok(expected)) if actual == expected)
}

#[cfg(not(target_os = "windows"))]
fn installed() -> bool {
    false
}

#[cfg(target_os = "windows")]
fn unmetered() -> bool {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    let Ok(cost) = NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| profile.GetConnectionCost())
    else {
        return false;
    };
    cost.NetworkCostType()
        .is_ok_and(|value| value == NetworkCostType::Unrestricted)
        && !cost.Roaming().unwrap_or(true)
        && !cost.OverDataLimit().unwrap_or(true)
        && !cost.ApproachingDataLimit().unwrap_or(true)
        && !cost.BackgroundDataUsageRestricted().unwrap_or(true)
}

#[cfg(not(target_os = "windows"))]
fn unmetered() -> bool {
    false
}

fn official_setup(version: &str, url: &str) -> bool {
    version.split('.').count() == 3
        && version
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && url
            == format!(
                "{RELEASES}/download/v{version}/osu-score-explorer-{version}-windows-x64-setup.exe"
            )
}

fn validate(update: &Update) -> Result<(), String> {
    if !official_setup(&update.version, update.download_url.as_str()) {
        return Err("Unexpected update location. Check GitHub Releases.".into());
    }
    Ok(())
}

#[tauri::command]
pub(super) async fn update_startup(app: AppHandle) -> Result<Startup, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let installed = installed();
        let mut response = Startup {
            installed,
            release: None,
            warning: None,
        };
        if installed {
            let state = app.state::<Store>();
            let updates = &state.updates;
            let _transfer = updates
                .transfer
                .try_acquire()
                .map_err(|_| "Already checking.")?;
            match updates.restore(&app) {
                Ok(candidate) => {
                    response.release = candidate.as_ref().map(Candidate::summary);
                    *updates.candidate()? = candidate;
                }
                Err(reason) => {
                    response.warning = Some(updates.clear().err().unwrap_or(reason));
                }
            }
        }
        Ok(response)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(super) async fn check_update(
    app: AppHandle,
    state: State<'_, Store>,
) -> Result<Option<Release>, String> {
    let updates = &state.updates;
    let _transfer = updates
        .transfer
        .try_acquire()
        .map_err(|_| "Already checking.")?;
    let updater = app
        .updater_builder()
        .target("windows-x86_64")
        .timeout(Duration::from_secs(25))
        .version_comparator(|current, release| {
            release.version.pre.is_empty() && release.version > current
        })
        .build()
        .map_err(|_| "Could not start the updater.")?;
    let found = updater
        .check()
        .await
        .map_err(|_| "Could not check GitHub Releases. Try again when connected.")?;
    let mut candidate = updates.candidate()?;
    if let Some(update) = found {
        validate(&update)?;
        // Keep a verified pending choice intact until installed or explicitly discarded.
        if !candidate.as_ref().is_some_and(|c| c.ready) {
            *candidate = Some(Candidate {
                update,
                ready: false,
            });
        }
    } else if !candidate.as_ref().is_some_and(|c| c.ready) {
        *candidate = None;
    }
    Ok(candidate.as_ref().map(Candidate::summary))
}

#[tauri::command]
pub(super) async fn download_update(
    app: AppHandle,
    state: State<'_, Store>,
    automatic: bool,
) -> Result<Option<Release>, String> {
    let updates = &state.updates;
    let _transfer = updates
        .transfer
        .try_acquire()
        .map_err(|_| "An update is already downloading.")?;
    if !installed() {
        return Err("Get the portable archive from GitHub Releases.".into());
    }
    let mut cancelled = updates.cancel.subscribe();
    if automatic && !unmetered() {
        return Ok(None);
    }
    let mut update = updates
        .candidate()?
        .as_ref()
        .filter(|c| !c.ready)
        .ok_or("Check for updates first.")?
        .update
        .clone();
    update.timeout = Some(Duration::from_secs(300));
    let bytes = tokio::select! {
        biased;
        _ = cancelled.changed() => return Err("Download cancelled.".into()),
        result = update.download(|_, _| {}, || {}) =>
            result.map_err(|_| "Download or signature verification failed. Try again or use GitHub Releases.")?,
    };
    let candidate = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Store>();
        state.updates.stage(&update, &bytes)?;
        if cancelled.has_changed().unwrap_or(true) {
            state.updates.clear()?;
            return Err("Download cancelled.".into());
        }
        Ok::<_, String>(Candidate {
            update,
            ready: true,
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    let summary = candidate.summary();
    *updates.candidate()? = Some(candidate);
    Ok(Some(summary))
}

#[tauri::command]
pub(super) fn cancel_update_download(state: State<'_, Store>) {
    state.updates.cancel.send_replace(());
}

#[tauri::command]
pub(super) fn discard_update(state: State<'_, Store>) -> Result<(), String> {
    let updates = &state.updates;
    let _busy = updates
        .transfer
        .try_acquire()
        .map_err(|_| "Wait for the current transfer.")?;
    let _work = updates.work()?;
    updates.scheduled.store(false, Ordering::Release);
    updates.clear()?;
    *updates.candidate()? = None;
    Ok(())
}

#[tauri::command]
pub(super) fn schedule_update(state: State<'_, Store>, scheduled: bool) -> Result<(), String> {
    let updates = &state.updates;
    if scheduled && (!installed() || !updates.candidate()?.as_ref().is_some_and(|c| c.ready)) {
        return Err("Download an update before scheduling it.".into());
    }
    updates.scheduled.store(scheduled, Ordering::Release);
    Ok(())
}

fn install(state: &Store, restart: bool) -> Result<(), String> {
    let updates = &state.updates;
    let _exclusive = updates.activity.try_write().map_err(|_| BUSY)?;
    if state.importing.load(Ordering::Acquire) || state.calculators.is_running() {
        return Err(BUSY.into());
    }
    if !installed() {
        return Err("Run the installer from GitHub Releases.".into());
    }
    let update = updates
        .candidate()?
        .as_ref()
        .filter(|c| c.ready)
        .ok_or("Download an update first.")?
        .update
        .clone();
    let bytes = updates.read()?;
    // Tauri 2.14 re-verifies the bytes and signed version immediately before
    // launching NSIS. Windows exits here on success, without running Drop.
    let lease = updates
        .instance
        .as_ref()
        .ok_or("Restart Score Explorer before installing.")?;
    let busy = "Close other Score Explorer windows before updating.";
    lease.unlock().map_err(|_| busy)?;
    let result = match lease.try_lock() {
        Ok(()) => {
            let result = update.restart_after_install(restart).install(bytes)
                .map_err(|_| "Could not verify or start the installer. Use GitHub Releases or restart Score Explorer to retry.".to_string());
            lease.unlock().map_err(|_| busy)?;
            result
        }
        Err(_) => Err(busy.to_string()),
    };
    lease.try_lock_shared().map_err(|_| busy)?;
    result
}

fn begin_install(app: &AppHandle, restart: bool) {
    let state = app.state::<Store>();
    if state.updates.installing.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Store>();
        if let Err(error) = install(&state, restart) {
            state.updates.scheduled.store(false, Ordering::Release);
            state.updates.installing.store(false, Ordering::Release);
            if let Err(err) = app.emit("update-blocked", error) {
                eprintln!("Could not report the update failure ({err})");
            }
        }
    });
}

#[tauri::command]
pub(super) fn restart_and_update(app: AppHandle) {
    begin_install(&app, true);
}

pub(super) fn window_event(window: &tauri::Window, event: &WindowEvent) {
    if window.label() == "main"
        && let WindowEvent::CloseRequested { api, .. } = event
    {
        let state = window.state::<Store>();
        if state.updates.installing.load(Ordering::Acquire)
            || state.updates.scheduled.load(Ordering::Acquire)
        {
            api.prevent_close();
            begin_install(window.app_handle(), false);
        }
    }
}

#[tauri::command]
pub(super) fn open_releases() -> Result<(), String> {
    tauri_plugin_opener::open_url(format!("{RELEASES}/latest"), None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_stable_installer_urls_are_accepted() {
        let url =
            format!("{RELEASES}/download/v1.2.3/osu-score-explorer-1.2.3-windows-x64-setup.exe");
        assert!(official_setup("1.2.3", &url));
        for other in [
            url.replace("github.com", "example.org"),
            url.replace("setup.exe", "portable.zip"),
            url.replace("v1.2.3", "v1.0.0"),
            url.replace("1.2.3", "1.2.3-beta"),
        ] {
            assert!(!official_setup("1.2.3", &other));
        }
        assert!(!official_setup(
            "1.2.3-beta",
            &url.replace("1.2.3", "1.2.3-beta")
        ));
    }

    #[test]
    fn installer_excludes_writers_until_exit_or_failure() {
        let updates = Updates::new(PathBuf::new()).unwrap();
        let work = updates.work().unwrap();
        assert!(updates.activity.try_write().is_err());
        drop(work);
        let install = updates.activity.try_write().unwrap();
        assert!(updates.work().is_err());
        drop(install);
        assert!(updates.work().is_ok());
    }
}
