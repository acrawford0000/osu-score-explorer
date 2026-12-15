pub mod api_settings;
pub mod audio;
pub mod calculators;
pub mod downloads;
pub mod lazer;
pub mod library;
pub mod links;
pub mod maps;
pub mod online_replays;
pub mod osu_api;
pub mod player_profiles;
pub mod players;
pub mod recovery;
#[cfg(feature = "desktop")]
mod replay_actions;
pub mod replays;
pub mod scan;
pub mod sources;

#[cfg(feature = "desktop")]
mod desktop {
    mod updates;
    use crate::library::{self, Library};
    use std::{
        path::PathBuf,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
    };
    use tauri::{Manager, State, ipc::Response};

    // Deliver UTF-8 bytes to the WebView so it can transfer ownership to
    // the query worker without first building a second JS object graph.
    // Serialization belongs in the same blocking task as database reads.
    fn library_bytes(value: &impl serde::Serialize) -> Result<Response, String> {
        serde_json::to_vec(value)
            .map(Response::new)
            .map_err(|err| format!("Could not serialize the score library: {err}"))
    }

    struct Store {
        updates: updates::Updates,
        path: PathBuf,
        importing: Arc<AtomicBool>,
        scans: Arc<crate::scan::Controller>,
        replay_lock: Arc<Mutex<()>>,
        api_settings_lock: Arc<Mutex<()>>,
        online_replays: Arc<crate::online_replays::Service>,
        downloads: Arc<crate::downloads::Controller>,
        calculators: Arc<crate::calculators::Controller>,
    }
    struct ImportGuard(Arc<AtomicBool>);
    impl Drop for ImportGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }

    #[tauri::command]
    async fn list_player_account_links(
        state: State<'_, Store>,
    ) -> Result<Vec<crate::players::Account>, String> {
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::players::manual_links(&library::db(&path)?)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn remove_player_account_link(
        id: u64,
        state: State<'_, Store>,
    ) -> Result<Response, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::players::remove(&library::db(&path)?, id)?;
            library_bytes(&library::load(&path)?)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn refresh_player_identity(
        id: u64,
        state: State<'_, Store>,
    ) -> Result<crate::player_profiles::Identity, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || crate::player_profiles::refresh(&path, id))
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn save_player_account(
        account: crate::players::Account,
        state: State<'_, Store>,
    ) -> Result<Response, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let c = library::db(&path)?;
            crate::players::save(&c, account)?;
            library_bytes(&library::load(&path)?)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    fn prioritize_calculations(ids: Vec<String>, state: State<'_, Store>) {
        state.calculators.prioritize(ids);
    }
    #[tauri::command]
    async fn control_calculations(
        action: crate::calculators::Action,
        state: State<'_, Store>,
    ) -> Result<(), String> {
        let _work = state.updates.work()?;
        if state.importing.load(Ordering::Acquire) {
            return Err("Wait for the import to finish before changing calculations.".into());
        }
        let ctl = state.calculators.clone();
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || ctl.control(path, action))
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    fn scan_progress(state: State<'_, Store>) -> Result<crate::scan::Progress, String> {
        state.scans.status()
    }
    #[tauri::command]
    fn control_import(action: crate::scan::Action, state: State<'_, Store>) -> Result<(), String> {
        state.scans.control(action)
    }
    #[tauri::command]
    async fn discard_interrupted_import(state: State<'_, Store>) -> Result<(), String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        let ctl = state.scans.clone();
        tauri::async_runtime::spawn_blocking(move || ctl.discard_interrupted(&library::db(&path)?))
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn scan_library(
        sources: Option<Vec<crate::sources::GameSource>>,
        force: bool,
        state: State<'_, Store>,
    ) -> Result<Response, String> {
        let _work = state.updates.work()?;
        state
            .importing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "An import is already running".to_string())?;
        let guard = ImportGuard(state.importing.clone());
        let path = state.path.clone();
        let ctl = state.scans.clone();
        let calculators = state.calculators.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = guard;
            // Let in-flight map work finish before the import uses the CPU.
            // The queue checks its saved hold again when it starts back up.
            calculators.stop_and_wait();
            let outcome = ctl.run(&path, sources, force);
            if outcome.is_ok() {
                calculators.discard_published_updates();
            }
            if outcome
                .as_ref()
                .is_ok_and(|o| o.library.calculator == "lazer")
                || (outcome.is_err()
                    && library::db(&path)
                        .ok()
                        .and_then(|c| crate::sources::value(&c, "calculator"))
                        .as_deref()
                        == Some("lazer"))
            {
                calculators.start(path);
            }
            library_bytes(&outcome?)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    fn startup_retry_list() -> bool {
        std::env::args_os().any(|arg| arg == "--retry-list")
    }
    #[tauri::command]
    fn calculation_status(state: State<'_, Store>) -> crate::calculators::Status {
        state.calculators.status()
    }
    #[tauri::command]
    fn start_calculations(state: State<'_, Store>) {
        let Ok(_work) = state.updates.work() else {
            return;
        };
        if !state.importing.load(Ordering::Acquire) {
            state.calculators.start(state.path.clone());
        }
    }
    #[tauri::command]
    async fn select_calculator(
        calculator: String,
        state: State<'_, Store>,
    ) -> Result<Response, String> {
        let _work = state.updates.work()?;
        if state.importing.load(Ordering::Acquire) {
            return Err("Wait for the import to finish before switching calculator.".into());
        }
        if calculator != "lazer" && calculator != "rosu" {
            return Err("Unknown calculator".into());
        }
        let path = state.path.clone();
        let selected = calculator.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            let c = library::db(&path)?;
            c.execute(
                "INSERT OR REPLACE INTO metadata VALUES('calculator',?1)",
                [selected],
            )
            .map_err(|e| e.to_string())?;
            library_bytes(&library::load(&path)?)
        })
        .await
        .map_err(|e| e.to_string())?;
        if calculator == "lazer" {
            state.calculators.start(state.path.clone());
        } else {
            state.calculators.stop();
        }
        result
    }
    #[tauri::command]
    fn download_status(state: State<'_, Store>) -> crate::downloads::Status {
        state.downloads.status()
    }
    #[tauri::command]
    fn pause_downloads(state: State<'_, Store>) {
        state.downloads.pause();
    }
    #[tauri::command]
    async fn start_downloads(
        mut options: crate::downloads::Options,
        state: State<'_, Store>,
    ) -> Result<(), String> {
        let _work = state.updates.work()?;
        let service = state.online_replays.clone();
        let credentials = tauri::async_runtime::spawn_blocking(move || service.credentials())
            .await
            .map_err(|e| e.to_string())??;
        options.client_id = credentials
            .as_ref()
            .map(|c| c.client_id.clone())
            .unwrap_or_default();
        options.client_secret = credentials.map(|c| c.client_secret).unwrap_or_default();
        if options
            .new_destination()
            .map(std::path::Path::new)
            .is_some_and(|path| !path.is_absolute() || !path.is_dir())
        {
            return Err("Choose an existing Songs folder first".into());
        }
        state
            .importing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "Pause the download queue or wait for the current import to finish")?;
        let guard = ImportGuard(state.importing.clone());
        state
            .downloads
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "The download queue is already running")?;
        state.downloads.pause.store(false, Ordering::Release);
        let ctl = state.downloads.clone();
        let path = state.path.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::downloads::run(&path, options, ctl.clone())
            }))
            .unwrap_or_else(|_| Err("The download worker stopped. Resume to retry.".into()));
            crate::downloads::finish(&ctl, result);
        });
        Ok(())
    }
    #[tauri::command]
    async fn audio_track(
        id: String,
        app: tauri::AppHandle,
        state: State<'_, Store>,
    ) -> Result<Option<String>, String> {
        let path = state.path.clone();
        let file = tauri::async_runtime::spawn_blocking(move || crate::audio::track(&path, &id))
            .await
            .map_err(|e| e.to_string())??;
        if let Some(file) = file {
            app.asset_protocol_scope()
                .allow_file(&file)
                .map_err(|e| e.to_string())?;
            Ok(Some(file.to_string_lossy().to_string()))
        } else {
            Ok(None)
        }
    }
    #[tauri::command]
    async fn export_scores_csv(
        state: State<'_, Store>,
        app: tauri::AppHandle,
        csv: String,
    ) -> Result<bool, String> {
        let _work = state.updates.work()?;
        use tauri_plugin_dialog::DialogExt;

        tauri::async_runtime::spawn_blocking(move || {
            let Some(file) = app
                .dialog()
                .file()
                .add_filter("CSV spreadsheet", &["csv"])
                .set_file_name(format!(
                    "osu-scores-{}.csv",
                    chrono::Utc::now().date_naive()
                ))
                .blocking_save_file()
            else {
                return Ok(false);
            };
            let path = file
                .into_path()
                .map_err(|err| format!("cannot use this destination ({err})"))?;
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
            {
                return Err("choose a file with a .csv extension".into());
            }
            std::fs::write(&path, csv)
                .map_err(|err| format!("cannot save {} ({err})", path.display()))?;
            Ok(true)
        })
        .await
        .map_err(|err| format!("CSV export interrupted ({err})"))?
    }

    #[tauri::command]
    async fn save_sources(
        sources: Vec<crate::sources::GameSource>,
        state: State<'_, Store>,
    ) -> Result<Vec<crate::sources::GameSource>, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::sources::save_edits(&library::db(&path)?, sources)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn open_score_page(score_id: String, mode: u8, legacy: bool) -> Result<(), String> {
        tauri::async_runtime::spawn_blocking(move || {
            crate::links::open_score(&score_id, mode, legacy)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn open_osu_api_settings() -> Result<(), String> {
        tauri::async_runtime::spawn_blocking(crate::api_settings::open_registration)
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn connect_online_replays(
        credentials: crate::online_replays::Credentials,
        state: State<'_, Store>,
    ) -> Result<crate::api_settings::State, String> {
        let _work = state.updates.work()?;
        let service = state.online_replays.clone();
        let path = state.path.clone();
        let lock = state.api_settings_lock.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = lock.lock().map_err(|e| e.to_string())?;
            crate::api_settings::connect(&path, &service, credentials)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn disconnect_online_replays(
        state: State<'_, Store>,
    ) -> Result<crate::api_settings::State, String> {
        let _work = state.updates.work()?;
        let service = state.online_replays.clone();
        let path = state.path.clone();
        let lock = state.api_settings_lock.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = lock.lock().map_err(|e| e.to_string())?;
            crate::api_settings::disconnect(&path, &service)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn restore_api_connection(
        state: State<'_, Store>,
    ) -> Result<crate::api_settings::State, String> {
        let _work = state.updates.work()?;
        let service = state.online_replays.clone();
        let path = state.path.clone();
        let lock = state.api_settings_lock.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = lock.lock().map_err(|e| e.to_string())?;
            crate::api_settings::restore(&path, &service)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn forget_api_connection(
        state: State<'_, Store>,
    ) -> Result<crate::api_settings::State, String> {
        let _work = state.updates.work()?;
        let service = state.online_replays.clone();
        let path = state.path.clone();
        let lock = state.api_settings_lock.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = lock.lock().map_err(|e| e.to_string())?;
            crate::api_settings::forget(&path, &service)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn check_online_replay(
        id: String,
        state: State<'_, Store>,
    ) -> Result<crate::online_replays::Status, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        let service = state.online_replays.clone();
        tauri::async_runtime::spawn_blocking(move || service.check(&path, &id))
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn replay_availability(
        ids: Vec<String>,
        state: State<'_, Store>,
    ) -> Result<crate::replays::Availability, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        let lock = state.replay_lock.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = lock.lock().map_err(|e| e.to_string())?;
            let warning = crate::replays::refresh_lazer(&path).err();
            crate::replays::availability(&path, &ids, warning)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn export_replay(
        id: String,
        directory: String,
        online: Option<bool>,
        actions: State<'_, crate::replay_actions::ReplayActions>,
        state: State<'_, Store>,
    ) -> Result<String, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        let service = state.online_replays.clone();
        let actions = actions.inner().clone();
        tauri::async_runtime::spawn_blocking(move || {
            if online.unwrap_or(false) {
                service.export(&path, &id, &PathBuf::from(directory))
            } else {
                crate::replays::export(&path, &id, &PathBuf::from(directory))
            }
            .map(|p| {
                actions.record_export(&p);
                p.to_string_lossy().to_string()
            })
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn load_library(state: State<'_, Store>) -> Result<Response, String> {
        let _work = state.updates.work()?;
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || library_bytes(&library::load(&path)?))
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn import_stable(
        root: String,
        songs: Option<String>,
        force: Option<bool>,
        state: State<'_, Store>,
    ) -> Result<Library, String> {
        let _work = state.updates.work()?;
        state
            .importing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "An import is already running".to_string())?;
        let guard = ImportGuard(state.importing.clone());
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = guard;
            library::import_scan(
                &path,
                &PathBuf::from(root),
                songs.map(PathBuf::from).as_deref(),
                force.unwrap_or(false),
            )
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn artwork(id: String, state: State<'_, Store>) -> Result<Option<String>, String> {
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || library::artwork(&path, &id))
            .await
            .map_err(|e| e.to_string())?
    }
    #[tauri::command]
    async fn import_lazer(
        root: String,
        force: Option<bool>,
        state: State<'_, Store>,
    ) -> Result<Library, String> {
        let _work = state.updates.work()?;
        state
            .importing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "An import is already running".to_string())?;
        let guard = ImportGuard(state.importing.clone());
        let path = state.path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = guard;
            crate::lazer::import(&path, &PathBuf::from(root), force.unwrap_or(false))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    pub fn run() {
        tauri::Builder::default()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .on_window_event(updates::window_event)
            .plugin(tauri_plugin_dialog::init())
            .manage(crate::replay_actions::ReplayActions::default())
            .setup(|app| {
                let directory = app.path().app_local_data_dir()?;
                std::fs::create_dir_all(&directory)?;
                let c = library::db(&directory.join("library.sqlite"))?;
                c.execute(
                    "INSERT OR IGNORE INTO metadata VALUES('calculator','lazer')",
                    [],
                )?;
                let scans = Arc::new(crate::scan::Controller::default());
                scans.restore(&c)?;
                drop(c);
                let downloads = Arc::new(crate::downloads::Controller::default());
                downloads.restore(&directory.join("library.sqlite"));
                app.manage(Store {
                    updates: updates::Updates::new(directory.join("updates"))?,
                    path: directory.join("library.sqlite"),
                    importing: Arc::new(AtomicBool::new(false)),
                    scans,
                    replay_lock: Arc::new(Mutex::new(())),
                    api_settings_lock: Arc::new(Mutex::new(())),
                    online_replays: Arc::new(crate::online_replays::Service::default()),
                    downloads,
                    calculators: Arc::new(crate::calculators::Controller::default()),
                });
                Ok(())
            })
            .invoke_handler(tauri::generate_handler![
                updates::update_startup,
                updates::check_update,
                updates::download_update,
                updates::cancel_update_download,
                updates::discard_update,
                updates::schedule_update,
                updates::restart_and_update,
                updates::open_releases,
                load_library,
                scan_library,
                discard_interrupted_import,
                scan_progress,
                control_import,
                control_calculations,
                prioritize_calculations,
                startup_retry_list,
                crate::replay_actions::reveal_replay,
                crate::replay_actions::open_replay,
                crate::replay_actions::get_replay_launchers,
                crate::replay_actions::choose_replay_launcher,
                crate::replay_actions::clear_replay_launcher,
                crate::replay_actions::set_replay_preference,
                list_player_account_links,
                remove_player_account_link,
                import_stable,
                import_lazer,
                artwork,
                replay_availability,
                open_osu_api_settings,
                open_score_page,
                connect_online_replays,
                disconnect_online_replays,
                restore_api_connection,
                forget_api_connection,
                check_online_replay,
                export_replay,
                save_sources,
                export_scores_csv,
                audio_track,
                start_downloads,
                download_status,
                pause_downloads,
                calculation_status,
                start_calculations,
                select_calculator,
                save_player_account,
                refresh_player_identity
            ])
            .run(tauri::generate_context!())
            .expect("Could not start Score Explorer");
    }
}
#[cfg(feature = "desktop")]
pub use desktop::run;
