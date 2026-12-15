use rusqlite::{Connection, OpenFlags, backup::Backup};
use score_explorer::{calculators, downloads, library, players, sources};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

const NATIVE_FOLDER: &str = "dev.score-explorer.nuklear";
const INSTALLED_FOLDER: &str = "dev.score-explorer.desktop";
pub(super) const AUTO_RECOVERY: &str = "native_auto_recovery_v1";

fn data_path(folder: &str) -> Option<PathBuf> {
    Some(
        directories::BaseDirs::new()?
            .data_local_dir()
            .join(folder)
            .join("library.sqlite"),
    )
}

pub fn installed_path() -> Option<PathBuf> {
    data_path(INSTALLED_FOLDER)
}

pub fn native_path() -> Option<PathBuf> {
    native_location().map(Path::to_path_buf)
}

static NATIVE: OnceLock<Option<PathBuf>> = OnceLock::new();
pub(super) fn isolated(root: &Path) -> Result<(), String> {
    NATIVE
        .set(Some(root.join("library.sqlite")))
        .map_err(|_| "A library is already active.".to_string())
}
pub(super) fn native_location() -> Option<&'static Path> {
    NATIVE.get_or_init(|| data_path(NATIVE_FOLDER)).as_deref()
}

pub(super) fn require_native(path: &Path) -> Result<(), String> {
    if native_location() != Some(path) {
        return Err("Choose the separate native library before making changes.".into());
    }
    for entry in [Some(path), path.parent()].into_iter().flatten() {
        if fs::symlink_metadata(entry).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("The native library location cannot be a symbolic link.".into());
        }
    }
    if let Some(installed) = installed_path().and_then(|p| p.canonicalize().ok())
        && path.canonicalize().is_ok_and(|native| native == installed)
    {
        return Err("The installed Score Explorer library is read-only.".into());
    }
    Ok(())
}

pub(super) fn lock_writer(path: &Path) -> Result<File, String> {
    let folder = path
        .parent()
        .ok_or("No native library folder is available.")?;
    fs::create_dir_all(folder).map_err(|e| format!("Could not create the library folder. {e}"))?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join("writer.lock"))
        .map_err(|e| format!("Could not open the library lock. {e}"))?;
    file.try_lock().map_err(|e| {
        format!("Another native Score Explorer window may be editing this library. {e}")
    })?;
    Ok(file)
}

pub(super) fn create(path: &Path, from: Option<&Path>) -> Result<(), String> {
    if path.exists() {
        return Err("A native library already exists. Open it to use its scores.".into());
    }
    let folder = path
        .parent()
        .ok_or("No native library folder is available.")?;
    let stage = tempfile::NamedTempFile::new_in(folder)
        .map_err(|e| format!("Could not create a temporary library. {e}"))?
        .into_temp_path();
    let result = (|| -> Result<(), rusqlite::Error> {
        if let Some(from) = from {
            // The online backup API includes data committed to WAL. Holding a read
            // transaction fixes the snapshot even if the installed app keeps writing.
            let mut original = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            original.busy_timeout(Duration::from_secs(3))?;
            let snapshot = original.transaction()?;
            for table in ["scores", "metadata"] {
                snapshot.query_row(
                    "SELECT name FROM sqlite_schema WHERE type='table' AND name=?1",
                    [table],
                    |row| row.get::<_, String>(0),
                )?;
            }
            let mut copy = Connection::open(&stage)?;
            copy.busy_timeout(Duration::from_secs(3))?;
            let backup = Backup::new(&snapshot, &mut copy)?;
            let mut attempts = 0;
            loop {
                use rusqlite::backup::StepResult as Step;
                match backup.step(512)? {
                    Step::Done => break,
                    Step::Busy | Step::Locked if attempts < 60 => {
                        attempts += 1;
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Step::More => {}
                    _ => return Err(rusqlite::Error::ExecuteReturnedResults),
                }
            }
            drop(backup);
            copy.execute_batch(
                "PRAGMA journal_mode=DELETE;
                 PRAGMA secure_delete=ON;
                 DELETE FROM metadata WHERE key IN (
                     'pending_import_v1','osu_api_connection_dpapi_v1','osu_api_connection_keyring_v1',
                     'native_auto_recovery_v1','download_songs'
                 );",
            )?;
        }
        Ok(())
    })();
    result.map_err(|e| format!("Could not copy the saved library. {e}"))?;

    // Initialize and checkpoint before publishing a database. The temp file
    // lives beside the destination, so persist keeps the rename on one volume.
    let connection = library::db_for_inspection(&stage)?;
    if from.is_some() {
        // Resume state belongs to the process that started the download.
        // Keep installed-map indexes and job history, but require a new destination.
        connection
            .execute_batch("DELETE FROM download_batch_maps; DELETE FROM download_batch;")
            .map_err(|e| format!("Cannot clear the copied download queue. {e}"))?;
    }
    connection
        .execute(
            "INSERT OR IGNORE INTO metadata VALUES('calculator','lazer')",
            [],
        )
        .map_err(|e| format!("Could not initialize the calculator. {e}"))?;
    connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .map_err(|e| format!("Could not checkpoint the copied library. {e}"))?;
    connection.close().map_err(|(_, e)| e.to_string())?;
    stage
        .persist_noclobber(path)
        .map_err(|e| format!("Could not publish the native library. {e}"))?;
    Ok(())
}

#[derive(Default)]
pub(super) struct Settings {
    pub sources: Vec<sources::GameSource>,
    pub accounts: Vec<players::Account>,
    pub calculator: String,
    pub auto_recovery: Option<downloads::Selection>,
}

pub(super) fn calculator(path: &Path) -> Result<String, String> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    Ok(calculators::selected(&connection))
}

impl Settings {
    pub fn read(path: &Path) -> Result<Self, String> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Could not read library settings. {e}"))?;
        connection
            .busy_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sources: sources::list(&connection)?,
            accounts: players::manual_links(&connection)?,
            calculator: calculators::selected(&connection),
            auto_recovery: sources::value(&connection, AUTO_RECOVERY)
                .as_deref()
                .and_then(|value| serde_json::from_str(value).ok()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_native_copy_includes_committed_wal_and_is_independent() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("installed.sqlite");
        let copy = directory.path().join("native.sqlite");
        let writer = library::db_for_inspection(&original).unwrap();
        writer
            .execute_batch(
                "PRAGMA wal_autocheckpoint=0;
             INSERT INTO metadata VALUES('native_test','committed');
             INSERT INTO metadata VALUES('osu_api_connection_dpapi_v1','private');
             INSERT INTO metadata VALUES('osu_api_connection_keyring_v1','auto');
             INSERT INTO metadata VALUES('pending_import_v1','pending');
             INSERT INTO metadata VALUES('download_songs','old');
             INSERT INTO download_batch(id,target,legacy) VALUES(1,'old',0);
             INSERT INTO download_batch_maps VALUES('map');
             BEGIN IMMEDIATE;
             UPDATE metadata SET data='uncommitted' WHERE key='native_test';",
            )
            .unwrap();

        create(&copy, Some(&original)).unwrap();
        let reader = Connection::open(&copy).unwrap();
        assert_eq!(
            sources::value(&reader, "native_test").as_deref(),
            Some("committed")
        );
        assert_eq!(sources::value(&reader, "pending_import_v1"), None);
        assert_eq!(sources::value(&reader, "osu_api_connection_dpapi_v1"), None);
        assert_eq!(
            sources::value(&reader, "osu_api_connection_keyring_v1"),
            None
        );
        assert_eq!(
            sources::value(&writer, "osu_api_connection_keyring_v1").as_deref(),
            Some("auto")
        );
        assert_eq!(
            sources::value(&writer, "osu_api_connection_dpapi_v1").as_deref(),
            Some("private")
        );
        assert_eq!(sources::value(&reader, "download_songs"), None);
        for table in ["download_batch", "download_batch_maps"] {
            let query = format!("SELECT count(*) FROM {table}");
            assert_eq!(
                reader
                    .query_row(&query, [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                writer
                    .query_row(&query, [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                1
            );
        }
        assert!(!writer.is_autocommit());
        assert!(create(&copy, None).is_err());
    }

    #[test]
    fn concurrent_native_windows_cannot_acquire_two_writer_locks() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("library.sqlite");
        let lock = lock_writer(&path).unwrap();
        assert!(lock_writer(&path).is_err());
        drop(lock);
        assert!(lock_writer(&path).is_ok());
    }
}
