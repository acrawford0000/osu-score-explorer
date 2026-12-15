//! One cancellable import, one shared media index and one final projection.
use crate::{
    lazer,
    library::{self, Library},
    maps::Index,
    sources::{self, GameSource},
};
use rayon::ThreadPool;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Condvar, Mutex},
    time::Instant,
};

const PENDING: &str = "pending_import_v1";

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Paused,
    Cancelling,
    Interrupted,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Pause,
    Resume,
    Cancel,
}

#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub folder: usize,
    pub folders: usize,
    pub stage: String,
    pub processed: usize,
    pub total: usize,
    pub workers: usize,
}

#[derive(Default)]
pub struct Controller {
    status: Mutex<Progress>,
    wake: Condvar,
}

#[derive(Serialize, Deserialize)]
struct Pending {
    sources: Vec<GameSource>,
    force: bool,
}

#[derive(Default)]
pub(crate) struct Stats {
    pub(crate) calculated: usize,
    pub(crate) reused: usize,
    pub(crate) unchanged: usize,
    pub(crate) new_scores: usize,
    pub(crate) skipped: bool,
}
impl Stats {
    pub(crate) fn project(self, path: &Path, started: Instant) -> Result<Library, String> {
        let mut result = library::load(path)?;
        result.calculated = self.calculated;
        result.reused = self.reused;
        result.unchanged = self.unchanged;
        result.new_scores = self.new_scores;
        result.source_unchanged = self.skipped;
        if self.skipped {
            result.reused = result.scores.iter().filter(|s| s.pp.is_some()).count();
            result.unchanged = result.scores.len();
        }
        result.scan_ms = started.elapsed().as_millis();
        Ok(result)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub library: Library,
    pub completed: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

pub struct Summary {
    pub completed: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

pub(crate) struct Session<'a> {
    pub(crate) control: &'a Controller,
    pub(crate) pool: ThreadPool,
    pub(crate) index: Option<Index>,
    pub(crate) media_warning: Option<String>,
}
impl<'a> Session<'a> {
    pub(crate) fn new(control: &'a Controller) -> Result<Self, String> {
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .saturating_sub(2)
            .clamp(1, 6);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .thread_name(|i| format!("score-import-{i}"))
            .build()
            .map_err(|e| format!("could not start import workers ({e})"))?;
        Ok(Self {
            control,
            pool,
            index: None,
            media_warning: None,
        })
    }
}
impl Session<'_> {
    // Build once even when lazer is the only selected client. The queued
    // calculator reads beatmap_files, not the replay index's map_locations.
    pub(crate) fn ensure_index(
        &mut self,
        c: &mut rusqlite::Connection,
        path: &Path,
        root: &Path,
        songs: &Path,
        since: i64,
        force: bool,
    ) -> Result<(), String> {
        if let Some(index) = &mut self.index {
            index.changed = crate::maps::changes_since(c, since)?;
        } else {
            self.control.checkpoint("Checking media libraries", 0, 0)?;
            self.media_warning = crate::replays::refresh_lazer(path).err();
            self.index = Some(crate::maps::refresh_shared(
                c, root, songs, since, force, self,
            )?);
        }
        Ok(())
    }
}

impl Controller {
    pub fn status(&self) -> Result<Progress, String> {
        self.status
            .lock()
            .map(|p| p.clone())
            .map_err(|e| e.to_string())
    }
    pub fn restore(&self, c: &rusqlite::Connection) -> Result<(), String> {
        if let Some(raw) = sources::value(c, PENDING) {
            // A damaged checkpoint must never prevent access to the library.
            let Ok(saved) = serde_json::from_str::<Pending>(&raw) else {
                return Ok(());
            };
            if !saved.sources.is_empty() {
                let mut state = self.status.lock().map_err(|e| e.to_string())?;
                state.phase = Phase::Interrupted;
                state.folders = saved.sources.len();
            }
        }
        Ok(())
    }
    pub fn discard_interrupted(&self, c: &rusqlite::Connection) -> Result<(), String> {
        let mut state = self.status.lock().map_err(|e| e.to_string())?;
        if state.phase != Phase::Interrupted {
            return Err("the interrupted import is no longer pending".into());
        }
        c.execute("DELETE FROM metadata WHERE key=?1", [PENDING])
            .map_err(|e| e.to_string())?;
        *state = Progress::default();
        Ok(())
    }
    pub fn control(&self, action: Action) -> Result<(), String> {
        let mut state = self.status.lock().map_err(|e| e.to_string())?;
        state.phase = match (state.phase, action) {
            (Phase::Running, Action::Pause) => Phase::Paused,
            (Phase::Paused, Action::Resume) => Phase::Running,
            (Phase::Running | Phase::Paused, Action::Cancel) => Phase::Cancelling,
            _ => return Err("this import no longer supports that action".into()),
        };
        self.wake.notify_all();
        Ok(())
    }
    pub(crate) fn checkpoint(
        &self,
        stage: &str,
        processed: usize,
        total: usize,
    ) -> Result<(), String> {
        let mut p = self.status.lock().map_err(|e| e.to_string())?;
        if p.phase == Phase::Idle {
            return Ok(());
        }
        if p.stage != stage {
            p.stage = stage.into();
        }
        p.processed = processed;
        p.total = total;
        while p.phase == Phase::Paused {
            p = self.wake.wait(p).map_err(|e| e.to_string())?;
        }
        if p.phase == Phase::Cancelling {
            return Err("import cancelled".into());
        }
        Ok(())
    }
    /// Resume uncommitted folders after a restart, or start a new selection.
    pub fn run(
        &self,
        path: &Path,
        requested: Option<Vec<GameSource>>,
        force: bool,
    ) -> Result<Outcome, String> {
        let (library, summary) =
            self.run_with(path, requested, force, |stats, started, warning| {
                let mut library = stats.project(path, started)?;
                if let Some(warning) = warning
                    && !library.warnings.contains(&warning)
                {
                    library.warnings.push(warning);
                }
                Ok(library)
            })?;
        Ok(Outcome {
            library,
            completed: summary.completed,
            errors: summary.errors,
            cancelled: summary.cancelled,
        })
    }

    /// Run the same import without projecting every score into a second library.
    /// The native browser reloads its compact catalog once after receiving this summary.
    pub fn run_summary(
        &self,
        path: &Path,
        requested: Option<Vec<GameSource>>,
        force: bool,
    ) -> Result<Summary, String> {
        let (warning, mut summary) =
            self.run_with(path, requested, force, |_, _, warning| Ok(warning))?;
        summary.errors.extend(warning);
        Ok(summary)
    }

    fn run_with<T>(
        &self,
        path: &Path,
        requested: Option<Vec<GameSource>>,
        force: bool,
        project: impl FnOnce(Stats, Instant, Option<String>) -> Result<T, String>,
    ) -> Result<(T, Summary), String> {
        let c = library::db(path)?;
        let mut pending = if let Some(sources) = requested {
            Pending { sources, force }
        } else {
            serde_json::from_str(&sources::value(&c, PENDING).ok_or("no interrupted import")?)
                .map_err(|e| e.to_string())?
        };
        if pending.sources.is_empty() {
            return Err("choose at least one configured folder".into());
        }
        let started = Instant::now();
        let mut session = Session::new(self)?;
        let folders = pending.sources.len();
        let configured = sources::list(&c)?;
        if pending.sources.iter().any(|s| {
            !configured
                .iter()
                .any(|orig| orig.root == s.root && orig.kind == s.kind && orig.songs == s.songs)
        }) {
            return Err(
                "source settings changed. Start a new scan of the configured folders".into(),
            );
        }
        {
            let mut state = self.status.lock().map_err(|e| e.to_string())?;
            if !matches!(state.phase, Phase::Idle | Phase::Interrupted) {
                return Err("another scan is already running".into());
            }
            *state = Progress {
                phase: Phase::Running,
                folders,
                workers: session.pool.current_num_threads(),
                ..Progress::default()
            };
        }
        let result = (|| {
            let mut completed = 0;
            let mut errors = Vec::new();
            let mut stats = Stats {
                skipped: true,
                ..Stats::default()
            };
            let mut cancelled = false;
            while let Some(source) = pending.sources.first() {
                c.execute(
                    "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
                    rusqlite::params![
                        PENDING,
                        serde_json::to_string(&pending).map_err(|e| e.to_string())?
                    ],
                )
                .map_err(|e| e.to_string())?;
                self.status.lock().map_err(|e| e.to_string())?.folder =
                    folders - pending.sources.len() + 1;
                if self.checkpoint("Reading source", 0, 0).is_err() {
                    cancelled = true;
                    break;
                }
                let root = Path::new(&source.root);
                let part = match source.kind.as_str() {
                    "stable" => library::scan_into(
                        path,
                        root,
                        source.songs.as_deref().map(Path::new),
                        pending.force,
                        &mut session,
                    ),
                    "lazer" => lazer::scan_into(path, root, pending.force, &mut session),
                    _ => Err("unknown game client".into()),
                };
                match part {
                    Ok(s) => {
                        completed += 1;
                        stats.skipped &= s.skipped;
                        stats.unchanged += s.unchanged;
                        stats.calculated += s.calculated;
                        stats.new_scores += s.new_scores;
                        stats.reused += s.reused;
                    }
                    Err(_) if self.status()?.phase == Phase::Cancelling => {
                        cancelled = true;
                        break;
                    }
                    Err(error) => {
                        errors.push(format!("{} ({}) — {error}", source.kind, source.root))
                    }
                }
                pending.sources.remove(0);
            }
            let media_warning = session.media_warning.take();
            drop(session);
            if self.checkpoint("Loading scores", 0, 0).is_err() {
                cancelled = true;
            }
            let data = project(stats, started, media_warning)?;
            c.execute("DELETE FROM metadata WHERE key=?1", [PENDING])
                .map_err(|e| e.to_string())?;
            Ok((
                data,
                Summary {
                    completed,
                    errors,
                    cancelled,
                },
            ))
        })();
        *self.status.lock().map_err(|e| e.to_string())? = Progress::default();
        if result.is_err() {
            self.restore(&c)?;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc, thread, time::Duration};

    #[test]
    fn pause_blocks_at_a_checkpoint_and_cancel_also_wakes_the_waiter() {
        for action in [Action::Resume, Action::Cancel] {
            let controller = Controller::default();
            controller.status.lock().unwrap().phase = Phase::Running;
            controller.control(Action::Pause).unwrap();
            let (tx, rx) = mpsc::channel();
            thread::scope(|scope| {
                scope.spawn(|| {
                    tx.send(controller.checkpoint("Reading scores", 3, 10))
                        .unwrap()
                });
                assert!(rx.recv_timeout(Duration::from_millis(20)).is_err());
                let cancelled = matches!(action, Action::Cancel);
                controller.control(action).unwrap();
                assert_eq!(
                    rx.recv_timeout(Duration::from_secs(3)).unwrap().is_err(),
                    cancelled
                );
            });
            let snapshot = controller.status().unwrap();
            assert_eq!((snapshot.processed, snapshot.total), (3, 10));
        }
    }

    #[test]
    fn recover_a_batch_reusing_committed_indexes_and_reject_replaced_sources() {
        let dir = std::env::temp_dir().join(format!("sx-recover-import-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("app.sqlite");
        let c = library::db(&cache).unwrap();
        let roots = [dir.join("one"), dir.join("two")];
        let mut sources = Vec::new();
        for root in &roots {
            fs::create_dir_all(root.join("Songs")).unwrap();
            osu_db::ScoreList {
                version: 20171101,
                beatmaps: Vec::new(),
            }
            .save(root.join("scores.db"))
            .unwrap();
            sources.push(GameSource {
                kind: "stable".into(),
                root: root.to_string_lossy().into(),
                songs: None,
            });
        }
        let file = roots[0].join("Songs/map.osu");
        fs::write(&file, "osu file format v14").unwrap();
        sources::save(&c, sources.clone()).unwrap();
        let ctl = Controller::default();
        let first = ctl.run(&cache, Some(sources.clone()), false).unwrap();
        assert!(first.errors.is_empty(), "{:?}", first.errors);
        assert_eq!(first.completed, 2);
        let first_generation = sources::value(&c, "map_index_generation").unwrap();
        assert!(
            ctl.run(&cache, Some(sources.clone()), false)
                .unwrap()
                .library
                .source_unchanged
        );
        assert_eq!(
            sources::value(&c, "map_index_generation").unwrap(),
            first_generation
        );
        fs::write(file, "osu file format v14 // revised").unwrap();
        ctl.run(&cache, Some(vec![sources[0].clone()]), false)
            .unwrap();
        let new_generation = sources::value(&c, "map_index_generation").unwrap();
        assert_ne!(new_generation, first_generation);
        let saved = serde_json::to_string(&Pending {
            sources: vec![sources[1].clone()],
            force: false,
        })
        .unwrap();
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            [PENDING, &saved],
        )
        .unwrap();
        let recovered = Controller::default();
        recovered.restore(&c).unwrap();
        assert_eq!(recovered.status().unwrap().phase, Phase::Interrupted);
        let resumed = recovered.run(&cache, None, false).unwrap();
        assert!(resumed.errors.is_empty(), "{:?}", resumed.errors);
        assert_eq!(resumed.completed, 1);
        assert!(!resumed.library.source_unchanged);
        assert_eq!(
            sources::value(
                &c,
                &format!(
                    "stable_map_generation:{}",
                    sources::key("stable", &roots[1])
                )
            )
            .unwrap(),
            new_generation
        );
        assert!(sources::value(&c, PENDING).is_none());
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            [PENDING, &saved],
        )
        .unwrap();
        sources::save(&c, vec![sources[0].clone()]).unwrap();
        assert!(recovered.run(&cache, None, false).is_err());
        recovered.restore(&c).unwrap();
        recovered.discard_interrupted(&c).unwrap();
        assert!(sources::value(&c, PENDING).is_none());
        assert_eq!(recovered.status().unwrap().phase, Phase::Idle);
        assert!(recovered.discard_interrupted(&c).is_err());
        drop(c);
        fs::remove_dir_all(dir).unwrap();
    }
}
