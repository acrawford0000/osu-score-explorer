//! Read only Score Explorer's production localStorage from an in-memory copy.
//! LevelDB recovery can write files, so the database engine never gets a
//! filesystem environment or the path of the installed WebView profile.
use rusty_leveldb::{DB, Options};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(super) type Values = BTreeMap<String, String>;

const ROOT: &str = "snapshot";
const ORIGIN: &[u8] = b"_http://tauri.localhost\x00";
const LIMIT: u64 = 32 * 1024 * 1024;
const ALLOWED: &[&str] = &[
    "sx-filters",
    "sx-view",
    "sx-player-selected",
    "sx-romanize-japanese",
    "sx-retry-lists-v1",
    "sx-replay-folder",
    "sx-volume",
    "sx-theme",
    "sx-replay-auto-reveal",
    "sx-online-replays",
    "sx-searches",
    "sx-metric",
    "sx-download-songs",
];

fn options() -> Options {
    Options {
        create_if_missing: false,
        paranoid_checks: true,
        block_cache_capacity_bytes: 256 * 1024,
        ..rusty_leveldb::in_memory()
    }
}

fn db_file(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name == "CURRENT"
        || name.strip_prefix("MANIFEST-").is_some_and(digits)
        || name
            .split_once('.')
            .is_some_and(|(n, ext)| digits(n) && matches!(ext, "log" | "ldb" | "sst"))
}

type Directory = BTreeMap<PathBuf, (u64, SystemTime)>;
fn inventory(source: &Path) -> Result<Directory, String> {
    let mut files = Directory::new();
    let mut remaining = LIMIT;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_name().to_str().is_some_and(db_file) {
            continue;
        }
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || files.len() >= 512 {
            return Err("Unexpected WebView storage layout.".into());
        }
        remaining = remaining
            .checked_sub(meta.len())
            .ok_or("WebView settings exceed the import size limit.")?;
        files.insert(
            PathBuf::from(entry.file_name()),
            (meta.len(), meta.modified().map_err(|e| e.to_string())?),
        );
    }
    if !files.contains_key(Path::new("CURRENT")) {
        return Err("Incomplete WebView settings. Close the installed app and try again.".into());
    }
    Ok(files)
}

fn snapshot(source: &Path) -> Result<Options, String> {
    let files = inventory(source)?;
    let opt = options();
    for (name, (size, _)) in &files {
        let file = File::open(source.join(name)).map_err(|e| e.to_string())?;
        let mut target = Path::new(ROOT).join(name);
        if target.extension().is_some_and(|e| e == "sst") {
            target.set_extension("ldb");
            if files.contains_key(&name.with_extension("ldb")) {
                return Err("Two storage tables have the same number.".into());
            }
        }
        let mut dest = opt
            .env
            .open_writable_file(&target)
            .map_err(|e| e.to_string())?;
        let copied =
            std::io::copy(&mut file.take(size + 1), &mut dest).map_err(|e| e.to_string())?;
        if copied != *size {
            return Err("Settings changed while copying. Please retry.".into());
        }
    }
    if inventory(source)? != files {
        return Err("Settings changed while copying. Please retry.".into());
    }
    Ok(opt)
}

fn key(name: &str, latin1: bool) -> Vec<u8> {
    let mut key = ORIGIN.to_vec();
    key.push(u8::from(latin1));
    if latin1 {
        key.extend_from_slice(name.as_bytes());
    } else {
        key.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    key
}

fn decode(bytes: &[u8]) -> Result<String, String> {
    match bytes.split_first() {
        Some((1, body)) => Ok(body.iter().copied().map(char::from).collect()),
        Some((0, body)) if body.len().is_multiple_of(2) => char::decode_utf16(
            body.as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]])),
        )
        .collect::<Result<String, _>>()
        .map_err(|_| "Invalid UTF-16 in a saved preference.".into()),
        _ => Err("Unrecognized WebView string encoding.".into()),
    }
}

fn read_values(opt: Options) -> Result<Values, String> {
    let mut db = DB::open(ROOT, opt)
        .map_err(|e| format!("Could not read the copied WebView settings. {e}"))?;
    let view = db.get_snapshot();
    let mut all = Values::new();
    for &name in ALLOWED {
        for latin in [true, false] {
            if let Some(bytes) = db
                .get_at(&view, &key(name, latin))
                .map_err(|e| e.to_string())?
            {
                all.insert(name.to_owned(), decode(&bytes)?);
                break;
            }
        }
    }
    Ok(all)
}

pub(super) fn read(source: &Path) -> Result<Values, String> {
    std::panic::catch_unwind(|| read_values(snapshot(source)?))
        .map_err(|_| "Could not decode the copied WebView settings.")?
}

#[cfg(test)]
pub(super) fn fixture(source: &Path, populate: impl FnOnce(&mut DB)) {
    let mut opt = options();
    opt.create_if_missing = true;
    {
        let mut db = DB::open(ROOT, opt.clone()).unwrap();
        populate(&mut db);
        db.close().unwrap();
    }
    fs::create_dir_all(source).unwrap();
    for name in opt.env.children(Path::new(ROOT)).unwrap() {
        let mut data = Vec::new();
        opt.env
            .open_sequential_file(&Path::new(ROOT).join(&name))
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        fs::write(source.join(name), data).unwrap();
    }
}

#[cfg(test)]
pub(super) fn profile(installed: &Path, values: &Values) {
    fixture(
        &installed.join("EBWebView/Default/Local Storage/leveldb"),
        |db| {
            for (name, value) in values {
                let mut bytes = vec![0];
                bytes.extend(value.encode_utf16().flat_map(u16::to_le_bytes));
                db.put(&key(name, true), &bytes).unwrap();
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_respects_updates_deletes_encodings_and_origins() {
        let dir = tempfile::tempdir().unwrap();
        fixture(dir.path(), |db| {
            db.put(&key("sx-player-selected", true), b"\x01dark")
                .unwrap();
            db.put(&key("sx-view", true), b"\x01cards").unwrap();
            db.put(&key("sx-filters", false), b"\x01caf\xe9").unwrap();
            db.compact_range(b"", b"\xff").unwrap();
            db.put(&key("sx-player-selected", true), b"\x01nord")
                .unwrap();
            db.delete(&key("sx-view", true)).unwrap();
            db.put(&key("sx-debug", true), b"\x01other").unwrap();
            db.put(b"_https://tauri.localhost\x00\x01sx-view", b"\x01foreign")
                .unwrap();
        });
        let before = inventory(dir.path()).unwrap();
        let values = read(dir.path()).unwrap();
        assert_eq!(
            values,
            Values::from([
                ("sx-player-selected".into(), "nord".into()),
                ("sx-filters".into(), "café".into())
            ])
        );
        assert_eq!(inventory(dir.path()).unwrap(), before);
        assert!(decode(&[0, 1]).is_err());
        assert!(decode(&[0, 0x00, 0xd8]).is_err());
    }
}
