//! One durable API connection, protected by the current Windows user's DPAPI keys.
use crate::{
    library,
    online_replays::{Credentials, Service},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
const KEY: &str = "osu_api_connection_dpapi_v1";
#[derive(Serialize, Deserialize)]
struct Saved {
    credentials: Credentials,
    auto_connect: bool,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub connected: bool,
    pub saved: bool,
    pub client_id: String,
    pub message: String,
}

#[cfg(windows)]
fn crypt(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(|_| "API details exceed the supported size")?,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: input points to bytes alive throughout this synchronous call; output
    // is writable, and all optional pointers are null. No machine-wide flag is used.
    let ok = unsafe {
        if protect {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return Err(if protect{"Windows could not protect the API details"}else{"Saved API details could not be unlocked by this Windows account. Re-enter them or forget the saved connection."}.into());
    }
    let result = if output.cbData == 0 {
        Vec::new()
    } else {
        // SAFETY: successful DPAPI returns cbData initialized bytes in pbData,
        // retained until LocalFree below; u8 needs no additional alignment.
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() }
    };
    // SAFETY: DPAPI allocates output with LocalAlloc; this is its only free,
    // after copying the bytes. LocalFree also permits a null pointer.
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(result)
}
#[cfg(not(windows))]
fn crypt(_bytes: &[u8], _protect: bool) -> Result<Vec<u8>, String> {
    Err("Secure API persistence currently requires Windows".into())
}
fn load(path: &Path) -> Result<Option<Saved>, String> {
    read_saved(&library::db(path)?)
}

fn read_saved(c: &rusqlite::Connection) -> Result<Option<Saved>, String> {
    let data: Option<String> = c
        .query_row("SELECT data FROM metadata WHERE key=?1", [KEY], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(data) = data else { return Ok(None) };
    if data.len() > 128 * 1024 {
        return Err("Saved API details are not valid".into());
    }
    let encrypted = STANDARD
        .decode(data)
        .map_err(|_| "Saved API details are not valid")?;
    let mut plain = crypt(&encrypted, false)?;
    let saved =
        serde_json::from_slice(&plain).map_err(|_| "Saved API details are not valid".to_string());
    plain.fill(0);
    saved.map(Some)
}
fn encode(saved: &Saved) -> Result<String, String> {
    let mut plain = serde_json::to_vec(saved).map_err(|e| e.to_string())?;
    let encrypted = crypt(&plain, true);
    plain.fill(0);
    Ok(STANDARD.encode(encrypted?))
}

fn store(path: &Path, saved: &Saved) -> Result<(), String> {
    let encrypted = encode(saved)?;
    library::db(path)?
        .execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            params![KEY, encrypted],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}
/// Explicit, same-user migration only. The original database stays read-only,
/// and the new app must be connected manually before it can use the service.
pub fn import_connection(source: &Path, destination: &Path) -> Result<State, String> {
    let c =
        rusqlite::Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| "Could not read the installed Score Explorer library.")?;
    let mut saved = read_saved(&c)?.ok_or("No saved connection found in the installed app.")?;
    saved.auto_connect = false;
    let encrypted = encode(&saved)?;
    let added = library::db(destination)?
        .execute(
            "INSERT OR IGNORE INTO metadata(key,data) VALUES(?1,?2)",
            params![KEY, encrypted],
        )
        .map_err(|e| e.to_string())?;
    if added == 0 {
        return Err("A connection is already saved here. It was left unchanged.".into());
    }
    Ok(State {
        saved: true,
        client_id: saved.credentials.client_id,
        message: "Connection copied. Choose Connect osu! API to go online.".into(),
        ..State::default()
    })
}

pub fn connect(
    path: &Path,
    service: &Service,
    mut credentials: Credentials,
) -> Result<State, String> {
    credentials.client_id = credentials.client_id.trim().into();
    credentials.client_secret = credentials.client_secret.trim().into();
    if credentials.client_secret.is_empty() {
        credentials.client_secret = load(path)?
            .filter(|s| s.credentials.client_id == credentials.client_id)
            .map(|s| s.credentials.client_secret)
            .ok_or("Enter the client secret for this Client ID")?;
    }
    let client_id = credentials.client_id.clone();
    service.connect_committing(credentials, |c| {
        store(
            path,
            &Saved {
                credentials: c.clone(),
                auto_connect: true,
            },
        )
    })?;
    Ok(State {
        connected: true,
        saved: true,
        client_id,
        message: String::new(),
    })
}
pub fn restore(path: &Path, service: &Service) -> Result<State, String> {
    let Some(saved) = load(path)? else {
        return Ok(State::default());
    };
    let client_id = saved.credentials.client_id.clone();
    if !saved.auto_connect {
        return Ok(State {
            saved: true,
            client_id,
            ..State::default()
        });
    }
    match service.connect(saved.credentials) {
        Ok(()) => Ok(State {
            connected: true,
            saved: true,
            client_id,
            message: String::new(),
        }),
        Err(e) => Ok(State {
            saved: true,
            client_id,
            message: format!("Your saved API details are available. Could not reconnect: {e}"),
            ..State::default()
        }),
    }
}
pub fn disconnect(path: &Path, service: &Service) -> Result<State, String> {
    let mut state = State::default();
    if let Some(mut saved) = load(path)? {
        saved.auto_connect = false;
        store(path, &saved)?;
        state.client_id = saved.credentials.client_id;
        state.saved = true;
    }
    service.disconnect();
    Ok(state)
}
pub fn forget(path: &Path, service: &Service) -> Result<State, String> {
    library::db(path)?
        .execute("DELETE FROM metadata WHERE key=?1", [KEY])
        .map_err(|e| e.to_string())?;
    service.disconnect();
    Ok(State::default())
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn encrypted_details_survive_new_service_instances_and_disconnect_without_leaking_secrets() {
        let root = std::env::temp_dir().join(format!(
            "sx-api-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("library.sqlite");
        store(
            &path,
            &Saved {
                credentials: Credentials {
                    client_id: "12345".into(),
                    client_secret: "test-secret-not-plaintext".into(),
                },
                auto_connect: false,
            },
        )
        .unwrap();
        let c = library::db(&path).unwrap();
        let encoded: String = c
            .query_row("SELECT data FROM metadata WHERE key=?1", [KEY], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(!encoded.contains("test-secret"));
        assert!(
            !STANDARD
                .decode(encoded)
                .unwrap()
                .windows(b"test-secret-not-plaintext".len())
                .any(|w| w == b"test-secret-not-plaintext")
        );
        drop(c);
        assert_eq!(
            load(&path).unwrap().unwrap().credentials.client_secret,
            "test-secret-not-plaintext"
        );
        let next_version = Service::default();
        let state = restore(&path, &next_version).unwrap();
        assert!(state.saved);
        assert!(!state.connected);
        assert_eq!(state.client_id, "12345");
        let mut original = load(&path).unwrap().unwrap();
        original.auto_connect = true;
        store(&path, &original).unwrap();
        let before = std::fs::read(&path).unwrap();
        let dest = root.join("native-api.sqlite");
        let imported = import_connection(&path, &dest).unwrap();
        assert!(imported.saved && !imported.connected);
        assert_eq!(imported.client_id, "12345");
        assert_eq!(before, std::fs::read(&path).unwrap());
        let copy = load(&dest).unwrap().unwrap();
        assert!(!copy.auto_connect);
        assert_eq!(
            copy.credentials.client_secret,
            original.credentials.client_secret
        );
        assert!(
            !std::fs::read(&dest)
                .unwrap()
                .windows(11)
                .any(|w| w == b"test-secret")
        );
        assert!(import_connection(&path, &dest).is_err());
        assert!(load(&path).unwrap().unwrap().auto_connect);
        assert!(disconnect(&path, &next_version).unwrap().saved);
        assert!(load(&path).unwrap().is_some());
        assert!(!forget(&path, &next_version).unwrap().saved);
        assert!(load(&path).unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn damaged_encrypted_details_are_not_silently_replaced() {
        assert!(crypt(b"not a protected blob", false).is_err());
    }
}

pub fn open_registration() -> Result<(), String> {
    crate::links::open_registration()
}
