//! Versioned 2026 lazer rules, translated to Rust by rosu-pp-gemini.
//! Keep the original rosu-pp score fields and cache independently.
use crate::library::Score;
#[path = "calculators_queue.rs"]
mod queue;
#[cfg(test)]
#[path = "calculators_tests.rs"]
mod tests;
use rusqlite::{Connection, params};
use serde::de::DeserializeSeed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

pub const ENGINE: &str = "lazer-2026-rust-ba174151-policy1";
pub fn schema(c: &Connection) -> Result<(), String> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS calculator_results(score_id TEXT NOT NULL,engine TEXT NOT NULL,input_key TEXT NOT NULL,data TEXT NOT NULL,PRIMARY KEY(score_id,engine));").map_err(|e|e.to_string())
}
pub fn selected(c: &Connection) -> String {
    crate::sources::value(c, "calculator")
        .filter(|v| v == "lazer" || v == "rosu")
        .unwrap_or_else(|| "rosu".into())
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Cached {
    result: Option<ResultData>,
    status: String,
}
fn input(s: &Score, extra: Option<&str>) -> Result<String, String> {
    // Preserve the original JSON array byte-for-byte, without constructing
    // owned Values for each score and all of its custom mod settings.
    let bytes = serde_json::to_vec(&(
        &s.map_hash,
        s.mode,
        s.mods,
        &s.mods_json,
        s.gameplay_lazer,
        s.raw_score,
        s.combo,
        s.n300,
        s.n100,
        s.n50,
        s.n_geki,
        s.n_katu,
        s.misses,
        extra,
    ))
    .map_err(|e| e.to_string())?;
    Ok(format!("{:x}", md5::compute(bytes)))
}

fn native_inputs(c: &Connection) -> Result<HashMap<String, String>, String> {
    let mut q = c
        .prepare("SELECT substr(key,13),data FROM metadata WHERE key LIKE 'lazer-input:%'")
        .map_err(|e| e.to_string())?;
    q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}
fn extra(c: &Connection, s: &Score) -> Option<String> {
    crate::sources::value(c, &format!("lazer-input:{}", s.id))
}
pub(crate) fn apply(s: &mut Score, cached: Option<&Cached>) {
    apply_result::<false>(s, cached);
}
fn apply_result<const BROWSER: bool>(s: &mut Score, cached: Option<&Cached>) {
    if !BROWSER {
        s.calculation_version = ENGINE.into();
    }
    if let Some(result) = cached.and_then(|v| v.result.as_ref()) {
        s.pp = Some(result.pp);
        s.fc_pp = Some(result.fc_pp);
        s.stars = Some(result.stars);
        s.max_combo = Some(result.max_combo);
        s.fc = result.fc;
        s.status = "Ready".into();
    } else {
        s.pp = None;
        s.fc_pp = None;
        s.stars = None;
        s.max_combo = None;
        s.fc = false;
        s.status = cached
            .map(|v| v.status.clone())
            .unwrap_or_else(|| "Lazer calculation pending; exact installed map required".into());
    }
}
/// Stream results in storage order to avoid random disk reads. The in-memory
/// scores are already sorted and unique, so a binary search replaces a second
/// index of every cached PP result and its custom mod inputs.
pub(crate) fn project_in_id_order<const BROWSER: bool>(
    c: &Connection,
    scores: &mut [Score],
) -> Result<(), String> {
    if selected(c) != "lazer" {
        return Ok(());
    }
    debug_assert!(scores.is_sorted_by(|a, b| a.id < b.id));
    let mut q = c
        .prepare(
            "SELECT r.score_id,r.input_key,r.data,m.data
         FROM calculator_results AS r NOT INDEXED
         LEFT JOIN metadata AS m ON m.key = 'lazer-input:' || r.score_id
         WHERE r.engine=?1",
        )
        .map_err(|e| e.to_string())?;
    let mut results = q.query([ENGINE]).map_err(|e| e.to_string())?;
    let mut applied = vec![false; scores.len()];
    while let Some(row) = results.next().map_err(|e| e.to_string())? {
        let id: String = row.get(0).map_err(|e| e.to_string())?;
        let Ok(i) = scores.binary_search_by(|s| s.id.cmp(&id)) else {
            continue;
        };
        let native: Option<String> = row.get(3).map_err(|e| e.to_string())?;
        let current = input(&scores[i], native.as_deref())?;
        if row.get::<_, String>(1).ok().as_ref() == Some(&current)
            && let Some(cached) = row
                .get::<_, String>(2)
                .ok()
                .and_then(|json| serde_json::from_str(&json).ok())
        {
            apply_result::<BROWSER>(&mut scores[i], Some(&cached));
            applied[i] = true;
        }
    }
    for (s, hit) in scores.iter_mut().zip(applied) {
        if !hit {
            apply_result::<BROWSER>(s, None);
        }
    }
    Ok(())
}
pub(crate) fn cache(c: &Connection, s: &Score, map: &mut Map) -> Result<Cached, String> {
    cache_input(c, s, map, extra(c, s).as_deref())
}
fn cache_input(
    c: &Connection,
    s: &Score,
    map: &mut Map,
    extra: Option<&str>,
) -> Result<Cached, String> {
    let key = input(s, extra)?;
    let cached = calculate_cached(s, map, extra);
    c.execute(
        "INSERT OR REPLACE INTO calculator_results VALUES(?1,?2,?3,?4)",
        params![
            s.id,
            ENGINE,
            key,
            serde_json::to_string(&cached).map_err(|e| e.to_string())?
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(cached)
}
fn calculate_cached(s: &Score, map: &mut Map, extra: Option<&str>) -> Cached {
    let value: Option<Value> = extra.and_then(|v| serde_json::from_str(v).ok());
    let computed = map.calculate(
        s,
        value.as_ref().and_then(|v| v.get(3)),
        value.as_ref().and_then(|v| v.get(4)),
    );
    match computed {
        Ok(result) => Cached {
            result: Some(result),
            status: "Ready".into(),
        },
        Err(status) => Cached {
            result: None,
            status,
        },
    }
}

const HOLD_KEY: &str = "lazer_calculation_hold";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Pause,
    Resume,
    Cancel,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Preparing,
    Running,
    Pausing,
    Paused,
    Cancelling,
    Cancelled,
    Finished,
    Failed,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    pub phase: Phase,
    pub processed: usize,
    pub total: usize,
    pub calculated: usize,
    pub unavailable: usize,
    pub workers: usize,
    pub difficulty_calculations: usize,
    pub message: String,
    pub updates: Vec<Score>,
}

// Keep queued payloads separate from the small IPC status snapshot.
#[derive(Default)]
struct Progress {
    status: Status,
    updates: VecDeque<Score>,
    priority: Arc<[String]>,
    priority_revision: u64,
    restart: bool,
}

#[derive(Default)]
pub struct Controller {
    // Used only to stop admitting work. Status and handoff are under the mutex.
    interrupted: AtomicBool,
    state: Mutex<Progress>,
    settings: Mutex<()>,
    idle: std::sync::Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Controller {
    #[cfg(feature = "desktop")]
    pub(crate) fn is_running(&self) -> bool {
        lock(&self.state).status.running
    }

    pub fn status(&self) -> Status {
        let mut state = lock(&self.state);
        let count = state.updates.len().min(1000);
        let mut result = state.status.clone();
        result.updates = state.updates.drain(..count).collect();
        if state.updates.is_empty() {
            state.updates = VecDeque::new();
        }
        result
    }

    /// Give pending calculations for the opened score and visible page priority.
    pub fn prioritize(&self, mut ids: Vec<String>) {
        ids.truncate(128);
        let mut state = lock(&self.state);
        if state.priority.as_ref() != ids {
            state.priority = ids.into();
            state.priority_revision = state.priority_revision.wrapping_add(1);
        }
    }

    /// A full library reload replaces the prior snapshot, including every
    /// already committed PP result. Never replay old PP over refreshed inputs.
    #[cfg(feature = "desktop")]
    pub(crate) fn discard_published_updates(&self) {
        lock(&self.state).updates = VecDeque::new();
    }

    /// Stop the current run when switching engines without changing the saved hold.
    pub fn stop(&self) {
        let mut state = lock(&self.state);
        self.interrupted.store(true, Ordering::Relaxed);
        state.restart = false;
        if matches!(state.status.phase, Phase::Preparing | Phase::Running) {
            state.status.phase = Phase::Idle;
            state.status.message.clear();
        }
    }

    /// Run only on a blocking thread. A writer admitted before stop() can
    /// still finish its transaction, so wait for publication before scanning.
    #[cfg(any(feature = "desktop", test))]
    pub(crate) fn stop_and_wait(&self) {
        self.stop();
        drop(
            self.idle
                .wait_while(lock(&self.state), |state| state.status.running)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    /// Pause or cancel cooperatively, or begin again from the committed cache.
    ///
    /// # Errors
    /// Returns a database error if the requested hold cannot be persisted.
    pub fn control(self: &Arc<Self>, path: PathBuf, action: Action) -> Result<(), String> {
        let _settings = lock(&self.settings);
        let c = crate::library::db(&path)?;
        let (hold, active, stopped, message) = match action {
            Action::Pause => (
                "paused",
                Phase::Pausing,
                Phase::Paused,
                "Calculations paused. Saved results are ready to use.",
            ),
            Action::Cancel => (
                "cancelled",
                Phase::Cancelling,
                Phase::Cancelled,
                "Calculations cancelled. Start again to calculate the remaining scores.",
            ),
            Action::Resume => {
                c.execute("DELETE FROM metadata WHERE key=?1", [HOLD_KEY])
                    .map_err(|e| format!("Could not resume calculations: {e}"))?;
                self.start(path);
                return Ok(());
            }
        };
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            params![HOLD_KEY, hold],
        )
        .map_err(|e| format!("Could not save calculation settings: {e}"))?;
        let mut state = lock(&self.state);
        self.interrupted.store(true, Ordering::Relaxed);
        state.restart = false;
        if state.status.running {
            state.status.phase = active;
            state.status.message = "Finishing calculations already in progress…".into();
        } else {
            state.status.phase = stopped;
            state.status.message = message.into();
        }
        Ok(())
    }

    pub fn start(self: &Arc<Self>, path: PathBuf) {
        {
            let mut state = lock(&self.state);
            if state.status.running {
                // Coalesce requests received during a scan so recently imported
                // scores are seen even if the current snapshot started earlier.
                state.restart = true;
                return;
            }
            Self::prepare(&mut state, &self.interrupted);
        }
        let ctl = Arc::clone(self);
        let result = std::thread::Builder::new()
            .name("score-calculations".into())
            .spawn(move || {
                loop {
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ctl.run(&path)))
                            .unwrap_or_else(|_| {
                                Err("Calculator worker stopped. Retry calculation.".into())
                            });
                    let mut state = lock(&ctl.state);
                    Self::finish(&mut state, result);
                    if !std::mem::take(&mut state.restart) {
                        ctl.idle.notify_all();
                        break;
                    }
                    Self::prepare(&mut state, &ctl.interrupted);
                }
            });
        if let Err(error) = result {
            Self::finish(
                &mut lock(&self.state),
                Err(format!("Could not start calculations: {error}")),
            );
            self.idle.notify_all();
        }
    }

    fn prepare(state: &mut Progress, interrupted: &AtomicBool) {
        interrupted.store(false, Ordering::Relaxed);
        state.status.running = true;
        state.status.phase = Phase::Preparing;
        state.status.message = "Checking for scores that need calculations…".into();
    }

    fn run(&self, path: &Path) -> Result<(), String> {
        let mut writer = crate::library::db(path)?;
        {
            let _settings = lock(&self.settings);
            let hold: Option<String> = {
                use rusqlite::OptionalExtension;
                writer
                    .query_row(
                        "SELECT data FROM metadata WHERE key=?1",
                        [HOLD_KEY],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|e| format!("Could not read calculation settings: {e}"))?
            };
            if self.interrupted.load(Ordering::Relaxed) {
                return Ok(());
            }
            let phase = match hold.as_deref() {
                Some("paused") => Phase::Paused,
                Some("cancelled") => Phase::Cancelled,
                _ => Phase::Preparing,
            };
            if phase != Phase::Preparing {
                lock(&self.state).status.phase = phase;
                return Ok(());
            }
        }
        self.calculate_pending(path, &mut writer)
    }

    fn finish(state: &mut Progress, result: Result<(), String>) {
        use Phase::*;
        let status = &mut state.status;
        status.running = false;
        if let Err(error) = result {
            status.phase = Failed;
            status.message = error;
            return;
        }
        (status.phase, status.message) = match status.phase {
            Idle => (Idle, String::new()),
            Pausing | Paused => (
                Paused,
                "Calculations paused. Saved results are ready to use.".into(),
            ),
            Cancelling | Cancelled => (
                Cancelled,
                "Calculations cancelled. Start again to calculate the remaining scores.".into(),
            ),
            Preparing | Running | Finished | Failed => (
                Finished,
                format!(
                    "Lazer calculations finished · {} updated · {} need maps or supported score data",
                    status.calculated, status.unavailable
                ),
            ),
        };
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultData {
    pub stars: f64,
    pub pp: f64,
    pub fc_pp: f64,
    pub max_combo: u32,
    pub fc: bool,
}
pub struct Map {
    map: lazer_pp::Beatmap,
    diffs: HashMap<String, lazer_pp::any::DifficultyAttributes>,
}
impl Map {
    pub fn new(bytes: &[u8]) -> Result<Self, String> {
        Ok(Self {
            map: lazer_pp::Beatmap::from_bytes(bytes).map_err(|e| e.to_string())?,
            diffs: HashMap::new(),
        })
    }
    pub fn calculate(
        &mut self,
        s: &Score,
        stats: Option<&Value>,
        maximum: Option<&Value>,
    ) -> Result<ResultData, String> {
        if s.mods & (128 | 2048 | 8192 | 536870912) != 0 {
            return Err("Automation or unsupported mods; PP unavailable".into());
        }
        let mode = match s.mode {
            0 => rosu_mods::GameMode::Osu,
            1 => rosu_mods::GameMode::Taiko,
            2 => rosu_mods::GameMode::Catch,
            3 => rosu_mods::GameMode::Mania,
            _ => return Err("Unsupported ruleset".into()),
        };
        let json = (!s.mods_json.is_empty()).then_some(s.mods_json.as_str());
        let mods = if let Some(json) = json {
            rosu_mods::serde::GameModsSeed::Mode {
                mode,
                deny_unknown_fields: true,
            }
            .deserialize(&mut serde_json::Deserializer::from_str(json))
            .map_err(|e| e.to_string())?
        } else {
            rosu_mods::GameMods::from_intermode(
                &rosu_mods::GameModsIntermode::from_bits(s.mods),
                mode,
            )
        };
        let key = format!(
            "{}:{}:{}",
            s.mode,
            s.gameplay_lazer,
            serde_json::to_string(&mods).map_err(|e| e.to_string())?
        );
        use std::collections::hash_map::Entry;
        let attrs = match self.diffs.entry(key) {
            Entry::Occupied(entry) => entry.get().clone(),
            Entry::Vacant(entry) => {
                let d = lazer_pp::Difficulty::new()
                    .mods(mods.clone())
                    .lazer(s.gameplay_lazer);
                use lazer_pp::any::DifficultyAttributes as A;
                let attrs = match s.mode {
                    0 => d
                        .checked_calculate_for_mode::<lazer_pp::osu::Osu>(&self.map)
                        .map(A::Osu),
                    1 => d
                        .checked_calculate_for_mode::<lazer_pp::taiko::Taiko>(&self.map)
                        .map(A::Taiko),
                    2 => d
                        .checked_calculate_for_mode::<lazer_pp::catch::Catch>(&self.map)
                        .map(A::Catch),
                    _ => d
                        .checked_calculate_for_mode::<lazer_pp::mania::Mania>(&self.map)
                        .map(A::Mania),
                }
                .map_err(|e| e.to_string())?;
                entry.insert(attrs).clone()
            }
        };
        use lazer_pp::any::DifficultyAttributes::*;
        let complete = match &attrs {
            Osu(a) => {
                a.n_circles + a.n_sliders + a.n_spinners == s.n300 + s.n100 + s.n50 + s.misses
            }
            Taiko(a) => a.max_combo == s.n300 + s.n100 + s.misses,
            Catch(a) => {
                a.n_fruits + a.n_droplets == s.n300 + s.n100 + s.misses
                    && a.n_tiny_droplets == s.n50 + s.n_katu
            }
            Mania(a) => a.n_objects == s.n300 + s.n100 + s.n50 + s.n_geki + s.n_katu + s.misses,
        };
        if !complete {
            return Err("Incomplete play or judgments do not match this map".into());
        }
        let stat = |values: Option<&Value>, key: &str| {
            values
                .and_then(|v| v.get(key))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32
        };
        if s.gameplay_lazer && stats.is_none() {
            return Err("Rescan lazer to recover complete slider statistics".into());
        }
        let perform = |score: &Score, fc: bool| -> Result<f64, String> {
            let mut p = attrs
                .clone()
                .performance()
                .mods(mods.clone())
                .lazer(score.gameplay_lazer)
                .combo(score.combo)
                .n300(score.n300)
                .n100(score.n100)
                .n50(score.n50)
                .n_geki(score.n_geki)
                .n_katu(score.n_katu)
                .misses(score.misses);
            if score.gameplay_lazer {
                let values = if fc { maximum.or(stats) } else { stats };
                p = p
                    .large_tick_hits(stat(values, "LargeTickHit"))
                    .small_tick_hits(stat(values, "SmallTickHit"))
                    .slider_end_hits(stat(values, "SliderTailHit"));
            } else if !fc {
                p = p.legacy_total_score(score.raw_score);
            }
            Ok(p.calculate().pp())
        };
        let pp = perform(s, false)?;
        let mut fc = s.clone();
        fc.combo = attrs.max_combo();
        fc.misses = 0;
        match &attrs {
            Catch(a) => {
                fc.n300 = a.n_fruits;
                fc.n100 = a.n_droplets;
            }
            Mania(_) => fc.n_geki += s.misses,
            _ => fc.n300 += s.misses,
        }
        let fc_pp = perform(&fc, true)?;
        if !pp.is_finite() || !fc_pp.is_finite() || !attrs.stars().is_finite() {
            return Err("Calculation produced invalid values".into());
        }
        Ok(ResultData {
            stars: attrs.stars(),
            pp,
            fc_pp,
            max_combo: attrs.max_combo(),
            fc: s.misses == 0 && s.combo == attrs.max_combo(),
        })
    }
}
