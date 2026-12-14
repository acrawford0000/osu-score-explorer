//! Keep the destination and map revisions of the active batch together.
use super::{BatchInfo, Controller, Options, Request, Selection, catalogs, valid_hash};
use crate::{library, maps, players, sources};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

fn read(c: &Connection) -> Result<Option<BatchInfo>, String> {
    c.query_row(
        "SELECT target,player,player_label,legacy FROM download_batch WHERE id=1",
        [],
        |row| {
            Ok(BatchInfo {
                songs: row.get(0)?,
                player: row.get(1)?,
                player_label: row.get(2)?,
                legacy: row.get(3)?,
                resumable: false,
            })
        },
    )
    .optional()
    .map_err(|e| format!("could not read saved download batch: {e}"))
}

fn write(tx: &Transaction<'_>, batch: &BatchInfo) -> Result<(), String> {
    tx.execute(
        "INSERT OR REPLACE INTO download_batch(id,target,player,player_label,legacy)
         VALUES(1,?1,?2,?3,?4)",
        params![batch.songs, batch.player, batch.player_label, batch.legacy],
    )
    .map_err(|e| format!("could not save download batch: {e}"))?;
    Ok(())
}

fn migrate_legacy(c: &mut Connection) -> Result<(), String> {
    if read(c)?.is_some() {
        return Ok(());
    }
    let Some(songs) = sources::value(c, "download_songs") else {
        return Ok(());
    };
    let tx = c.transaction().map_err(|e| e.to_string())?;
    // Old releases mixed jobs from different players at each destination.
    // Preserve retryable jobs at the last destination without assigning a player.
    let saved = tx
        .execute(
            "INSERT INTO download_batch_maps(hash)
             SELECT hash FROM download_jobs WHERE target=?1
                 AND state IN ('pending','working','failed','needs_api')",
            [&songs],
        )
        .map_err(|e| format!("could not preserve the older download queue: {e}"))?;
    if saved > 0 {
        write(
            &tx,
            &BatchInfo {
                songs,
                player: None,
                player_label: None,
                legacy: true,
                resumable: true,
            },
        )?;
    }
    tx.commit().map_err(|e| e.to_string())
}

#[derive(Default)]
struct Counts {
    pending: usize,
    installed: usize,
    unavailable: usize,
    retryable: usize,
}

impl Counts {
    fn read(c: &Connection, root: &Path) -> Result<Self, String> {
        let mut q = c
            .prepare(
                "SELECT state,count(*) FROM download_jobs
                 JOIN download_batch_maps USING(hash) WHERE target=?1 GROUP BY state",
            )
            .map_err(|e| e.to_string())?;
        let rows = q
            .query_map([root.to_string_lossy()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(|e| e.to_string())?;
        let mut counts = Self::default();
        for row in rows {
            let (state, n) = row.map_err(|e| e.to_string())?;
            let n = usize::try_from(n).map_err(|e| e.to_string())?;
            match state.as_str() {
                "pending" | "working" => counts.pending += n,
                "installed" => counts.installed += n,
                "failed" | "needs_api" => {
                    counts.retryable += n;
                    counts.unavailable += n;
                }
                _ => counts.unavailable += n,
            }
        }
        Ok(counts)
    }

    fn resumable(&self) -> bool {
        self.pending > 0 || self.retryable > 0
    }

    fn publish(self, ctl: &Controller, batch: Option<BatchInfo>) {
        ctl.change(|s| {
            s.total = self.pending + self.installed + self.unavailable;
            s.pending = self.pending;
            s.completed = self.installed;
            s.unavailable = self.unavailable;
            if let Some(batch) = batch {
                s.batch = Some(batch);
            }
            if let Some(batch) = &mut s.batch {
                batch.resumable = self.resumable();
            }
        });
    }
}

pub(super) fn restore(path: &Path, ctl: &Controller) -> Result<(), String> {
    let mut c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| e.to_string())?;
    c.busy_timeout(Duration::from_secs(2))
        .map_err(|e| e.to_string())?;
    migrate_legacy(&mut c)?;
    if let Some(batch) = read(&c)? {
        let counts = Counts::read(&c, Path::new(&batch.songs))?;
        let pending = counts.resumable();
        counts.publish(ctl, Some(batch));
        ctl.change(|s| {
            if pending {
                s.phase = "paused".into();
                s.message = "Saved download batch ready to resume.".into();
            } else {
                s.phase = "finished".into();
                s.message = "Saved download batch finished.".into();
            }
        });
    }
    Ok(())
}

fn available(c: &Connection, hash: &str) -> Result<bool, String> {
    Ok(maps::cached(c, hash)?
        .iter()
        .any(|map| maps::safe_file(Path::new(&map.root), Path::new(&map.path)).is_some()))
}

fn start(
    c: &mut Connection,
    path: &Path,
    root: &Path,
    selection: &Selection,
) -> Result<BatchInfo, String> {
    let batch = BatchInfo {
        songs: root.to_string_lossy().into_owned(),
        player: selection.player.clone().filter(|v| !v.is_empty()),
        player_label: selection
            .player_label
            .clone()
            .filter(|v| !v.trim().is_empty()),
        legacy: false,
        resumable: false,
    };
    let hashes: HashSet<String> = library::load(path)?
        .scores
        .into_iter()
        .filter(|score| {
            batch
                .player
                .as_ref()
                .is_none_or(|player| players::matches(score, player))
        })
        .filter(|score| valid_hash(&score.map_hash))
        .map(|score| score.map_hash.to_ascii_lowercase())
        .collect();
    let mut roots: Vec<String> = sources::value(c, "download_roots")
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    if !roots.contains(&batch.songs) {
        roots.push(batch.songs.clone());
    }
    let tx = c.transaction().map_err(|e| e.to_string())?;
    // Retain past jobs and installations for future batches.
    tx.execute("DELETE FROM download_batch_maps", [])
        .map_err(|e| e.to_string())?;
    write(&tx, &batch)?;
    {
        let mut member = tx
            .prepare("INSERT INTO download_batch_maps(hash) VALUES(?1)")
            .map_err(|e| e.to_string())?;
        let mut job = tx
            .prepare(
                "INSERT INTO download_jobs(hash,target,state) VALUES(?1,?2,'pending')
             ON CONFLICT(hash,target) DO UPDATE SET state=CASE
                 WHEN download_jobs.state IN ('not_found','mismatch') THEN download_jobs.state
                 ELSE 'pending' END,
             error=CASE WHEN download_jobs.state IN ('not_found','mismatch')
                 THEN download_jobs.error ELSE '' END",
            )
            .map_err(|e| e.to_string())?;
        for hash in hashes {
            if available(&tx, &hash)? {
                continue;
            }
            job.execute(params![hash, batch.songs])
                .map_err(|e| e.to_string())?;
            member.execute([hash]).map_err(|e| e.to_string())?;
        }
    }
    // The destination remains a media library independent of any scores.db.
    tx.execute(
        "INSERT OR REPLACE INTO metadata VALUES('download_roots',?1)",
        [serde_json::to_string(&roots).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO metadata VALUES('download_songs',?1)",
        [&batch.songs],
    )
    .map_err(|e| e.to_string())?;
    tx.commit()
        .map_err(|e| format!("could not commit download batch: {e}"))?;
    Ok(batch)
}

pub(super) fn prepare(
    path: &Path,
    options: &Options,
    ctl: &Controller,
) -> Result<Option<(Connection, PathBuf)>, String> {
    let mut c = library::db(path)?;
    migrate_legacy(&mut c)?;
    let saved = read(&c)?;
    if matches!(options.request, Request::Automatic(_))
        && let Some(batch) = &saved
    {
        let counts = Counts::read(&c, Path::new(&batch.songs))?;
        if counts.resumable() {
            counts.publish(ctl, Some(batch.clone()));
            ctl.change(|s| {
                s.phase = "paused".into();
                s.message = "Resume the saved batch or start a new one in Settings.".into();
            });
            return Ok(None);
        }
    }

    let (batch, root) = match &options.request {
        Request::New(selection) | Request::Automatic(selection) => {
            let root = Path::new(&selection.songs);
            if !root.is_absolute() || !root.is_dir() {
                return Err("Choose an existing Songs folder before downloading beatmaps".into());
            }
            let root = root
                .canonicalize()
                .map_err(|e| format!("could not open Songs folder: {e}"))?;
            catalogs(&mut c)?;
            (start(&mut c, path, &root, selection)?, root)
        }
        Request::Resume => {
            let batch = saved.ok_or("There is no saved download batch to resume")?;
            let root = PathBuf::from(&batch.songs);
            if !root.is_absolute() || !root.is_dir() {
                return Err(
                    "The saved Songs folder is unavailable. Reconnect it to resume.".into(),
                );
            }
            catalogs(&mut c)?;
            c.execute(
                "UPDATE download_jobs SET state='pending',error=''
                 WHERE target=?1 AND state IN ('needs_api','failed','working')
                    AND hash IN (SELECT hash FROM download_batch_maps)",
                [&batch.songs],
            )
            .map_err(|e| e.to_string())?;
            (batch, root)
        }
    };
    Counts::read(&c, &root)?.publish(ctl, Some(batch));
    Ok(Some((c, root)))
}

pub(super) fn pending_jobs(c: &Connection, root: &Path) -> Result<Vec<String>, String> {
    let mut q = c
        .prepare(
            "SELECT hash FROM download_jobs JOIN download_batch_maps USING(hash)
         WHERE target=?1 AND state='pending' ORDER BY hash",
        )
        .map_err(|e| e.to_string())?;
    q.query_map([root.to_string_lossy()], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}

pub(super) fn ready_on_disk(c: &Connection, root: &Path, hash: &str) -> Result<bool, String> {
    if !available(c, hash)? {
        return Ok(false);
    }
    super::job(c, root, hash, "installed", "")?;
    Ok(true)
}

pub(super) fn totals(c: &Connection, root: &Path, ctl: &Controller) -> Result<(), String> {
    Counts::read(c, root)?.publish(ctl, None);
    Ok(())
}
