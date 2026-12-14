//! Schedule distinct beatmap revisions and commit bounded batches on one writer.
use super::{Cached, Controller, ENGINE, Map, Phase, calculate_cached, input, lock};
use crate::{library, maps};
use rusqlite::{Connection, OpenFlags, params};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::Ordering,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

const SCORES_PER_CHUNK: usize = 64;
const COMMIT_LATENCY: Duration = Duration::from_millis(20);

struct Job {
    score: library::Score,
    score_json: String,
    extra: Option<String>,
    key: String,
}

struct Group {
    hash: String,
    jobs: Vec<Job>,
}

// Keep a score-to-group index so the visible page can reorder pending work without
// visiting the entire library or scheduling another calculation for an active map.
struct Work {
    groups: Vec<Option<Group>>,
    by_score: HashMap<String, usize>,
    next: usize,
    priority_revision: Option<u64>,
    priority: VecDeque<usize>,
}

impl Work {
    fn new(groups: BTreeMap<String, Vec<Job>>) -> Self {
        let mut by_score = HashMap::new();
        let groups = groups
            .into_iter()
            .enumerate()
            .map(|(i, (hash, jobs))| {
                by_score.extend(jobs.iter().map(|job| (job.score.id.clone(), i)));
                Some(Group { hash, jobs })
            })
            .collect();
        Self {
            groups,
            by_score,
            next: 0,
            priority_revision: None,
            priority: VecDeque::new(),
        }
    }

    fn take(&mut self, revision: u64, ids: &[String]) -> Option<(Group, bool)> {
        if self.priority_revision != Some(revision) {
            self.priority_revision = Some(revision);
            self.priority.clear();
            self.priority
                .extend(ids.iter().filter_map(|id| self.by_score.get(id).copied()));
        }
        while let Some(i) = self.priority.pop_front() {
            if let Some(group) = self.groups[i].take() {
                return Some((group, true));
            }
        }
        while let Some(next) = self.groups.get_mut(self.next) {
            self.next += 1;
            if let Some(group) = next.take() {
                return Some((group, false));
            }
        }
        None
    }
}

#[derive(Default)]
struct Batch {
    finished: Vec<(Job, Cached)>,
    missing: usize,
    difficulty_calculations: usize,
}

impl Batch {
    fn len(&self) -> usize {
        self.finished.len() + self.missing
    }
}

impl Controller {
    pub(super) fn calculate_pending(
        &self,
        path: &Path,
        writer: &mut Connection,
    ) -> Result<(), String> {
        let groups = self.load_jobs(writer)?;
        if self.interrupted.load(Ordering::Relaxed) {
            return Ok(());
        }
        let total = groups.values().map(Vec::len).sum();
        // Keep capacity available for the webview, game and OS on small machines.
        let available = std::thread::available_parallelism().map_or(1, |n| n.get());
        let workers = (available / 2).clamp(1, 4).min(groups.len());
        {
            let mut progress = lock(&self.state);
            if self.interrupted.load(Ordering::Relaxed) {
                return Ok(());
            }
            let status = &mut progress.status;
            status.phase = Phase::Running;
            status.total = total;
            status.processed = 0;
            status.calculated = 0;
            status.unavailable = 0;
            status.difficulty_calculations = 0;
            status.workers = workers;
            status.message = "Calculating with lazer 2026 rules in the background…".into();
        }
        if workers == 0 {
            return Ok(());
        }
        let pending = Mutex::new(Work::new(groups));
        std::thread::scope(|scope| {
            let (sender, receiver) = sync_channel(workers);
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    let sender = sender.clone();
                    let pending = &pending;
                    scope.spawn(move || self.calculate_groups(path, pending, sender))
                })
                .collect();
            drop(sender);
            let result = self.commit_batches(writer, &receiver);
            // Unblock senders if a database write failed.
            drop(receiver);
            for handle in handles {
                handle
                    .join()
                    .map_err(|_| "A calculation worker stopped unexpectedly".to_string())??;
            }
            result
        })
    }

    fn load_jobs(&self, c: &Connection) -> Result<BTreeMap<String, Vec<Job>>, String> {
        // The keys are small. Two sequential reads avoid a pair of random
        // SQLite index lookups on every score during an unchanged startup.
        let snapshot = c.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut inputs = super::native_inputs(&snapshot)?;
        let saved: HashMap<String, String> = snapshot
            .prepare("SELECT score_id,input_key FROM calculator_results WHERE engine=?1")
            .map_err(|e| e.to_string())?
            .query_map([ENGINE], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        let mut query = snapshot
            .prepare("SELECT data FROM scores")
            .map_err(|e| format!("Could not read the calculation backlog: {e}"))?;
        let mut rows = query.query([]).map_err(|e| e.to_string())?;
        let mut groups = BTreeMap::<String, Vec<Job>>::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            if self.interrupted.load(Ordering::Relaxed) {
                break;
            }
            let score_json = row.get::<_, String>(0).map_err(|e| e.to_string())?;
            let score: library::Score =
                serde_json::from_str(&score_json).map_err(|e| e.to_string())?;
            let extra = inputs.remove(&score.id);
            let key = input(&score, extra.as_deref())?;
            if saved.get(&score.id) == Some(&key) {
                continue;
            }
            groups
                .entry(score.map_hash.to_ascii_lowercase())
                .or_default()
                .push(Job {
                    score,
                    score_json,
                    extra,
                    key,
                });
        }
        Ok(groups)
    }

    fn calculate_groups(
        &self,
        path: &Path,
        pending: &Mutex<Work>,
        sender: SyncSender<Batch>,
    ) -> Result<(), String> {
        let reader = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Could not open a calculation reader: {e}"))?;
        reader
            .busy_timeout(Duration::from_secs(20))
            .map_err(|e| e.to_string())?;
        loop {
            let group = {
                let mut work = lock(pending);
                let state = lock(&self.state);
                if self.interrupted.load(Ordering::Relaxed) {
                    return Ok(());
                }
                work.take(state.priority_revision, &state.priority)
                    .map(|(group, is_preferred)| {
                        (group, is_preferred.then(|| Arc::clone(&state.priority)))
                    })
            };
            let Some((Group { hash, mut jobs }, priority)) = group else {
                return Ok(());
            };
            let bytes = map_bytes(&reader, &hash)?;
            let Some(mut map) = bytes.as_deref().and_then(|b| Map::new(b).ok()) else {
                let batch = Batch {
                    missing: jobs.len(),
                    ..Batch::default()
                };
                if sender.send(batch).is_err() {
                    return Ok(());
                }
                continue;
            };

            if let Some(ids) = priority {
                prioritize_jobs(&mut jobs, &ids);
            }
            let mut identical = HashMap::new();
            let mut batch = Batch::default();
            let mut prior_difficulty_count = 0;
            for job in jobs {
                if self.interrupted.load(Ordering::Relaxed) {
                    break;
                }
                let cached = identical
                    .entry(job.key.clone())
                    .or_insert_with(|| calculate_cached(&job.score, &mut map, job.extra.as_deref()))
                    .clone();
                batch.finished.push((job, cached));
                if batch.finished.len() == SCORES_PER_CHUNK {
                    let count = map.diffs.len();
                    batch.difficulty_calculations = count - prior_difficulty_count;
                    prior_difficulty_count = count;
                    if sender.send(std::mem::take(&mut batch)).is_err() {
                        return Ok(());
                    }
                }
            }
            if !batch.finished.is_empty() {
                batch.difficulty_calculations = map.diffs.len() - prior_difficulty_count;
                if sender.send(batch).is_err() {
                    return Ok(());
                }
            }
        }
    }

    fn commit_batches(&self, c: &mut Connection, receiver: &Receiver<Batch>) -> Result<(), String> {
        while let Ok(mut batch) = receiver.recv() {
            let deadline = Instant::now() + COMMIT_LATENCY;
            while batch.finished.len() < SCORES_PER_CHUNK * 2 {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let Ok(extra) = receiver.recv_timeout(remaining) else {
                    break;
                };
                batch.finished.extend(extra.finished);
                batch.missing += extra.missing;
                batch.difficulty_calculations += extra.difficulty_calculations;
            }
            let processed = batch.len();
            let (updates, unavailable) = commit(c, batch.finished)?;
            let mut state = lock(&self.state);
            state.status.processed += processed;
            state.status.calculated += updates.len() - unavailable;
            state.status.unavailable += batch.missing + unavailable;
            state.status.difficulty_calculations += batch.difficulty_calculations;
            state.updates.extend(updates);
        }
        Ok(())
    }
}

fn prioritize_jobs(jobs: &mut [Job], ids: &[String]) {
    if jobs.len() > 1 && !ids.is_empty() {
        let mut ranks = HashMap::with_capacity(ids.len());
        for (rank, id) in ids.iter().enumerate() {
            ranks.entry(id.as_str()).or_insert(rank);
        }
        if jobs
            .iter()
            .any(|job| ranks.contains_key(job.score.id.as_str()))
        {
            jobs.sort_by_cached_key(|job| {
                ranks
                    .get(job.score.id.as_str())
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
    }
}

fn map_bytes(c: &Connection, hash: &str) -> Result<Option<Vec<u8>>, String> {
    let mut paths = c
        .prepare_cached(
            "SELECT root,path FROM beatmap_files WHERE hash=?1 AND present=1 ORDER BY path",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = paths.query([hash]).map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let root: String = row.get(0).map_err(|e| e.to_string())?;
        let path: String = row.get(1).map_err(|e| e.to_string())?;
        if let Some(bytes) = maps::safe_file(Path::new(&root), Path::new(&path))
            .and_then(|p| std::fs::read(p).ok())
            .filter(|b| format!("{:x}", md5::compute(b)) == hash)
        {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

fn commit(
    c: &mut Connection,
    jobs: Vec<(Job, Cached)>,
) -> Result<(Vec<library::Score>, usize), String> {
    if jobs.is_empty() {
        return Ok((Vec::new(), 0));
    }
    let tx = c
        .transaction()
        .map_err(|e| format!("Could not start a calculation batch: {e}"))?;
    let mut updates = Vec::with_capacity(jobs.len());
    let mut unavailable = 0;
    {
        // Imported/recovered scores and native slider data can change while a
        // worker is calculating. Publish a patch only if the snapshot still matches.
        let mut save = tx
            .prepare_cached(
                "INSERT OR REPLACE INTO calculator_results (score_id,engine,input_key,data)
             SELECT ?1,?2,?3,?4
             FROM scores s
             WHERE s.id=?1 AND s.data=?5
               AND (SELECT data FROM metadata WHERE key='lazer-input:'||s.id) IS ?6",
            )
            .map_err(|e| e.to_string())?;
        for (mut job, cached) in jobs {
            let data = serde_json::to_string(&cached).map_err(|e| e.to_string())?;
            let changed = save
                .execute(params![
                    job.score.id,
                    ENGINE,
                    job.key,
                    data,
                    job.score_json,
                    job.extra
                ])
                .map_err(|e| format!("Could not save a calculation: {e}"))?;
            if changed != 0 {
                unavailable += usize::from(cached.result.is_none());
                super::apply(&mut job.score, Some(&cached));
                updates.push(job.score);
            }
        }
    }
    tx.commit()
        .map_err(|e| format!("Could not commit calculated scores: {e}"))?;
    Ok((updates, unavailable))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str) -> Job {
        let mut score = crate::replays::tests::score("stable");
        score.id = id.into();
        Job {
            score_json: serde_json::to_string(&score).unwrap(),
            extra: None,
            key: input(&score, None).unwrap(),
            score,
        }
    }

    #[test]
    fn visible_scores_reorder_pending_revisions_and_attempts_without_claiming_twice() {
        let mut work = Work::new(BTreeMap::from([
            ("a".into(), vec![job("old")]),
            ("b".into(), vec![job("middle")]),
            (
                "c".into(),
                vec![job("other"), job("visible"), job("opened")],
            ),
        ]));
        let ids = vec![
            "opened".to_string(),
            "visible".to_string(),
            "opened".to_string(),
        ];
        let (mut first, preferred) = work.take(1, &ids).unwrap();
        assert!(preferred);
        assert_eq!(first.hash, "c");
        prioritize_jobs(&mut first.jobs, &ids);
        assert_eq!(
            first
                .jobs
                .iter()
                .map(|job| job.score.id.as_str())
                .collect::<Vec<_>>(),
            ["opened", "visible", "other"],
        );

        let (second, preferred) = work.take(2, &["middle".into()]).unwrap();
        assert!(preferred);
        assert_eq!(second.hash, "b");
        let (last, preferred) = work.take(2, &[]).unwrap();
        assert!(!preferred);
        assert_eq!(last.hash, "a");
        assert!(work.take(3, &ids).is_none());
    }

    #[test]
    fn a_score_changed_during_calculation_is_neither_saved_nor_published() {
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE scores(id TEXT PRIMARY KEY,data TEXT);
                         CREATE TABLE metadata(key TEXT PRIMARY KEY,data TEXT);",
        )
        .unwrap();
        super::super::schema(&c).unwrap();
        let unchanged = job("current");
        let changed = job("changed");
        let new_stats = job("native");
        for job in [&unchanged, &changed, &new_stats] {
            c.execute(
                "INSERT INTO scores VALUES(?1,?2)",
                params![job.score.id, job.score_json],
            )
            .unwrap();
        }
        c.execute(
            "UPDATE scores SET data=json_set(data,'$.rawScore',99) WHERE id='changed'",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO metadata VALUES('lazer-input:native','new extra data')",
            [],
        )
        .unwrap();
        let computed = Cached {
            result: None,
            status: "fixture".into(),
        };
        let (updates, unavailable) = commit(
            &mut c,
            vec![
                (unchanged, computed.clone()),
                (changed, computed.clone()),
                (new_stats, computed),
            ],
        )
        .unwrap();

        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].id, "current");
        assert_eq!(unavailable, 1);
        assert_eq!(
            c.query_row("SELECT score_id FROM calculator_results", [], |row| row
                .get::<_, String>(
                0
            ))
            .unwrap(),
            "current",
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1,
        );
    }
}
