use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameSource {
    pub kind: String,
    pub root: String,
    pub songs: Option<String>,
}
pub fn key(kind: &str, root: &Path) -> String {
    let full = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    #[cfg(windows)]
    let name = full
        .to_string_lossy()
        .replace("\\\\?\\", "")
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase();
    // A backslash is an ordinary filename character on Unix.
    #[cfg(not(windows))]
    let name = full.as_os_str().as_encoded_bytes();
    #[cfg(not(windows))]
    let name = name.strip_suffix(b"/").unwrap_or(name);
    format!("{kind}-{:x}", md5::compute(name))
}
pub fn value(c: &Connection, key: &str) -> Option<String> {
    c.query_row("SELECT data FROM metadata WHERE key=?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .ok()
    .flatten()
}
pub fn list(c: &Connection) -> Result<Vec<GameSource>, String> {
    if let Some(json) = value(c, "game_sources") {
        return serde_json::from_str(&json).map_err(|e| e.to_string());
    }
    let mut sources = Vec::new();
    for kind in ["stable", "lazer"] {
        if let Some(root) = value(c, &format!("{kind}_root")) {
            let songs = if kind == "stable" {
                value(c, "stable_configuration")
                    .and_then(|s| s.split_once('|').map(|(_, p)| p.to_string()))
            } else {
                None
            };
            sources.push(GameSource {
                kind: kind.into(),
                root,
                songs,
            });
        }
    }
    Ok(sources)
}
// Only validate explicit edits. An offline drive must not prevent another source
// from being rescanned or make its existing history disappear.
pub fn save_edits(c: &Connection, sources: Vec<GameSource>) -> Result<Vec<GameSource>, String> {
    let existing = list(c)?;
    let mut seen = std::collections::HashSet::new();
    for (index, source) in sources.iter().enumerate() {
        let folder = index + 1;
        let root = Path::new(source.root.trim());
        let file = match source.kind.as_str() {
            "stable" => "scores.db",
            "lazer" => "client.realm",
            _ => return Err(format!("folder {folder} has an unknown client")),
        };
        if !root.is_absolute() {
            return Err(format!(
                "choose an absolute folder for entry {folder} containing {file}"
            ));
        }
        if !seen.insert(key(&source.kind, root)) {
            return Err(format!(
                "folder {folder} repeats another {} library",
                source.kind
            ));
        }
        if existing.contains(source) {
            continue;
        }
        let db = root.join(file);
        let metadata = std::fs::File::open(&db)
            .and_then(|f| f.metadata())
            .map_err(|err| format!("cannot read {} in folder {folder} ({err})", db.display()))?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Err(format!("folder {folder} needs a nonempty {file} file"));
        }
        if source.kind == "stable"
            && let Some(path) = source.songs.as_deref().filter(|p| !p.trim().is_empty())
            && !Path::new(path).is_dir()
        {
            return Err(format!(
                "cannot find the custom Songs directory for folder {folder}"
            ));
        }
    }
    save(c, sources)
}
pub fn save(c: &Connection, sources: Vec<GameSource>) -> Result<Vec<GameSource>, String> {
    let mut normalized: Vec<GameSource> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for mut s in sources {
        s.root = s.root.trim().to_string();
        if !matches!(s.kind.as_str(), "stable" | "lazer") || !Path::new(&s.root).is_absolute() {
            return Err("Each game source needs a client type and an absolute folder path".into());
        }
        s.songs = s.songs.filter(|p| !p.trim().is_empty());
        if s.kind == "lazer" {
            s.songs = None;
        }
        if let Some(p) = &s.songs
            && !Path::new(p).is_absolute()
        {
            return Err("Songs folders must be absolute paths".into());
        }
        if seen.insert(key(&s.kind, Path::new(&s.root))) {
            normalized.push(s);
        }
    }
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('game_sources',?1)",
        [serde_json::to_string(&normalized).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    Ok(normalized)
}
pub fn remember(
    c: &Connection,
    kind: &str,
    root: &Path,
    songs: Option<&Path>,
) -> Result<(), String> {
    let mut sources = list(c)?;
    let source = GameSource {
        kind: kind.into(),
        root: root.to_string_lossy().to_string(),
        songs: songs.map(|p| p.to_string_lossy().to_string()),
    };
    if let Some(old) = sources
        .iter_mut()
        .find(|s| key(&s.kind, Path::new(&s.root)) == key(kind, root))
    {
        *old = source;
    } else {
        sources.push(source);
    }
    save(c, sources)?;
    Ok(())
}
// Migrate the previous single-install fingerprints, then keep one set per install.
pub fn scope(c: &Connection, kind: &str, root: &Path) -> Result<String, String> {
    let id = key(kind, root);
    if value(c, &format!("{kind}_root")).is_some_and(|p| key(kind, Path::new(&p)) == id) {
        for field in ["stamp", "configuration"] {
            let old = format!("{kind}_{field}");
            if let Some(data) = value(c, &old) {
                c.execute(
                    "INSERT OR IGNORE INTO metadata VALUES(?1,?2)",
                    params![format!("{old}:{id}"), data],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(unix)]
    fn unix_paths_do_not_use_windows_separator_rules() {
        assert_ne!(
            key("stable", Path::new(r"/one\two")),
            key("stable", Path::new("/one/two"))
        );
        assert_eq!(
            key("stable", Path::new("/one/two/")),
            key("stable", Path::new("/one/two"))
        );
    }

    #[test]
    fn migrates_old_folders_and_saves_multiple_distinct_installs() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE metadata(key TEXT PRIMARY KEY,data TEXT NOT NULL)")
            .unwrap();
        let a = std::env::temp_dir().join("fixture-stable");
        let b = std::env::temp_dir().join("fixture-lazer");
        let extra = std::env::temp_dir().join("fixture-stable-two");
        for (key, root) in [("stable_root", &a), ("lazer_root", &b)] {
            c.execute(
                "INSERT INTO metadata VALUES(?1,?2)",
                params![key, root.to_string_lossy()],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO metadata VALUES('stable_stamp','old-fingerprint')",
            [],
        )
        .unwrap();
        let id = scope(&c, "stable", &a).unwrap();
        assert_eq!(
            value(&c, &format!("stable_stamp:{id}")).as_deref(),
            Some("old-fingerprint")
        );
        assert_eq!(list(&c).unwrap().len(), 2);
        remember(&c, "stable", &extra, None).unwrap();
        remember(&c, "stable", &extra.join(""), None).unwrap();
        assert_eq!(list(&c).unwrap().len(), 3);
        assert_ne!(key("stable", &a), key("stable", &extra));
        assert_ne!(key("stable", &a), key("lazer", &a));
        assert!(
            save(
                &c,
                vec![GameSource {
                    kind: "stable".into(),
                    root: "relative/path".into(),
                    songs: None
                }]
            )
            .is_err()
        );
        assert_eq!(
            list(&c).unwrap().len(),
            3,
            "invalid edits must not overwrite the saved list"
        );
        save(&c, vec![]).unwrap();
        assert!(
            list(&c).unwrap().is_empty(),
            "removed paths must not reappear from old settings"
        );
    }
    #[test]
    fn invalid_database_edits_preserve_previous_folders() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT)")
            .unwrap();
        let root = std::env::current_dir()
            .unwrap()
            .join("missing-score-explorer-fixture");
        remember(&db, "stable", &root, None).unwrap();
        for (kind, expected) in [("stable", "scores.db"), ("lazer", "client.realm")] {
            let draft = GameSource {
                kind: kind.into(),
                root: root.join("new").display().to_string(),
                songs: None,
            };
            let error = save_edits(&db, vec![draft]).unwrap_err();
            assert!(error.contains(expected), "{error}");
            assert_eq!(list(&db).unwrap()[0].root, root.display().to_string());
        }
        assert!(save_edits(&db, vec![]).unwrap().is_empty());
    }
}
