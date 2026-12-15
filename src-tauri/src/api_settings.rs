//! One API connection per library, protected by the current OS account.
use crate::{
    library,
    online_replays::{Credentials, Service},
};
#[cfg(windows)]
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::OptionalExtension;
#[cfg(windows)]
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
#[cfg(windows)]
const KEY: &str = "osu_api_connection_dpapi_v1";
#[cfg(not(windows))]
use vault::{Native, Profile};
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
fn load(path: &Path) -> Result<Option<Saved>, String> {
    read_saved(path, &library::db(path)?)
}

#[cfg(windows)]
fn read_saved(_path: &Path, c: &rusqlite::Connection) -> Result<Option<Saved>, String> {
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
#[cfg(windows)]
fn encode(saved: &Saved) -> Result<String, String> {
    let mut plain = serde_json::to_vec(saved).map_err(|e| e.to_string())?;
    let encrypted = crypt(&plain, true);
    plain.fill(0);
    Ok(STANDARD.encode(encrypted?))
}

#[cfg(windows)]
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

// The library records only the reconnect preference. In particular, a database
// copy cannot direct a lookup or deletion to another profile's keychain entry.
#[cfg(any(not(windows), test))]
mod vault {
    use super::*;
    use rusqlite::Connection;
    use sha2::{Digest, Sha256};

    pub(super) const KEY: &str = "osu_api_connection_keyring_v1";
    const LOCKED: &str = "Could not access saved API details. Unlock secure storage and try again.";

    pub(super) trait Secrets {
        fn get(&self, account: &str) -> Result<Vec<u8>, ()>;
        fn put(&self, account: &str, bytes: &[u8]) -> Result<(), ()>;
        fn remove(&self, account: &str) -> Result<(), ()>;
    }

    #[cfg(not(windows))]
    pub(super) struct Native;

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn entry(account: &str) -> Result<keyring::Entry, ()> {
        keyring::Entry::new("dev.score-explorer.osu-api", account).map_err(|_| ())
    }

    // Never include an OS error in a response or log. Some providers attach
    // credential data to errors. The account label is a hash, never a client ID.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    impl Secrets for Native {
        fn get(&self, account: &str) -> Result<Vec<u8>, ()> {
            entry(account)?.get_secret().map_err(|_| ())
        }

        fn put(&self, account: &str, bytes: &[u8]) -> Result<(), ()> {
            entry(account)?.set_secret(bytes).map_err(|_| ())
        }

        fn remove(&self, account: &str) -> Result<(), ()> {
            match entry(account)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err(()),
            }
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    impl Secrets for Native {
        fn get(&self, _: &str) -> Result<Vec<u8>, ()> {
            Err(())
        }
        fn put(&self, _: &str, _: &[u8]) -> Result<(), ()> {
            Err(())
        }
        fn remove(&self, _: &str) -> Result<(), ()> {
            Err(())
        }
    }

    pub(super) struct Profile<'a, S> {
        pub path: &'a Path,
        pub secrets: &'a S,
    }

    impl<S: Secrets> Profile<'_, S> {
        fn account(&self) -> Result<String, String> {
            let path = self
                .path
                .canonicalize()
                .map_err(|_| "Could not identify the library")?;
            Ok(format!(
                "{:x}",
                Sha256::digest(path.as_os_str().as_encoded_bytes())
            ))
        }

        pub fn read(&self, db: &Connection) -> Result<Option<Saved>, String> {
            let mode: Option<String> = db
                .query_row("SELECT data FROM metadata WHERE key=?1", [KEY], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(|e| e.to_string())?;
            let auto_connect = match mode.as_deref() {
                None => return Ok(None),
                Some("auto") => true,
                Some("manual") => false,
                _ => return Err("Invalid saved connection. Forget it and connect again.".into()),
            };
            let mut bytes = self.secrets.get(&self.account()?).map_err(|_| LOCKED)?;
            let credentials = serde_json::from_slice(&bytes);
            bytes.fill(0);
            Ok(Some(Saved {
                credentials: credentials
                    .map_err(|_| "Invalid saved API details. Forget them and connect again.")?,
                auto_connect,
            }))
        }

        // Reserve the profile before writing the external secret. Leave a new
        // entry disconnected if the app exits before the last database write.
        pub fn save(&self, credentials: &Credentials, auto_connect: bool) -> Result<bool, String> {
            let db = library::db(self.path)?;
            let account = self.account()?;
            let added = db
                .execute(
                    "INSERT OR IGNORE INTO metadata(key,data) VALUES(?1,'manual')",
                    [KEY],
                )
                .map_err(|e| e.to_string())?
                != 0;
            if !added && !auto_connect {
                return Err("A connection is already saved here. It was left unchanged.".into());
            }
            let mut bytes = serde_json::to_vec(credentials).map_err(|_| "Invalid API details")?;
            let result = self.secrets.put(&account, &bytes);
            bytes.fill(0);
            if result.is_err() {
                if !added {
                    return Err("Could not replace your saved API details. Unlock secure storage and try again.".into());
                }
                db.execute("DELETE FROM metadata WHERE key=?1 AND data='manual'", [KEY])
                    .map_err(|e| e.to_string())?;
                return Ok(false);
            }
            if auto_connect {
                db.execute("UPDATE metadata SET data='auto' WHERE key=?1", [KEY])
                    .map_err(
                        |_| "API details saved, but automatic reconnection could not be enabled.",
                    )?;
            }
            Ok(true)
        }

        pub fn stop(&self, service: &Service, forget: bool) -> Result<State, String> {
            // Disable future automatic access before requesting deletion. On a
            // locked store, the marker survives so Forget can be retried.
            let db = library::db(self.path)?;
            let has_entry = db
                .execute("UPDATE metadata SET data='manual' WHERE key=?1", [KEY])
                .map_err(|e| e.to_string())?
                != 0;
            service.disconnect();
            if !has_entry {
                return Ok(State::default());
            }
            if !forget {
                return Ok(match self.read(&db) {
                    Ok(Some(saved)) => State {
                        saved: true,
                        client_id: saved.credentials.client_id,
                        ..State::default()
                    },
                    Ok(None) => State::default(),
                    Err(message) => unavailable(&message),
                });
            }
            if self.secrets.remove(&self.account()?).is_err() {
                return Ok(unavailable(
                    "Disconnected. Could not forget saved details. Unlock secure storage and retry Forget saved connection.",
                ));
            }
            db.execute("DELETE FROM metadata WHERE key=?1", [KEY])
                .map_err(|e| e.to_string())?;
            Ok(State::default())
        }
    }
}

#[cfg(not(windows))]
fn read_saved(path: &Path, db: &rusqlite::Connection) -> Result<Option<Saved>, String> {
    Profile {
        path,
        secrets: &Native,
    }
    .read(db)
}

/// Explicit, same-user migration only. The original database stays read-only,
/// and the new app must be connected manually before it can use the service.
pub fn import_connection(source: &Path, destination: &Path) -> Result<State, String> {
    let c =
        rusqlite::Connection::open_with_flags(source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| "Could not read the installed Score Explorer library.")?;
    let mut saved =
        read_saved(source, &c)?.ok_or("No saved connection found in the installed app.")?;
    saved.auto_connect = false;
    #[cfg(windows)]
    {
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
    }
    #[cfg(not(windows))]
    {
        let dest = Profile {
            path: destination,
            secrets: &Native,
        };
        if !dest.save(&saved.credentials, saved.auto_connect)? {
            return Err("Could not copy API details. Unlock secure storage and try again.".into());
        }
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
    let mut state = State {
        connected: true,
        saved: true,
        client_id: credentials.client_id.clone(),
        message: String::new(),
    };
    service.connect_committing(credentials, |c| {
        #[cfg(windows)]
        {
            store(
                path,
                &Saved {
                    credentials: c.clone(),
                    auto_connect: true,
                },
            )?;
        }
        #[cfg(not(windows))]
        {
            state.saved = Profile {
                path,
                secrets: &Native,
            }
            .save(c, true)?;
        }
        Ok(())
    })?;
    if !state.saved {
        state.message = "Secure storage is unavailable. Connected for this session only. Unlock secure storage and reconnect to save your details.".into();
    }
    Ok(state)
}
pub fn restore(path: &Path, service: &Service) -> Result<State, String> {
    let db = library::db(path)?;
    restore_saved(read_saved(path, &db), service)
}

fn unavailable(message: &str) -> State {
    State {
        saved: true,
        message: message.into(),
        ..State::default()
    }
}

fn restore_saved(
    result: Result<Option<Saved>, String>,
    service: &Service,
) -> Result<State, String> {
    let saved = match result {
        Ok(None) => return Ok(State::default()),
        Err(message) => return Ok(unavailable(&message)),
        Ok(Some(saved)) => saved,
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
#[cfg(windows)]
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
#[cfg(windows)]
pub fn forget(path: &Path, service: &Service) -> Result<State, String> {
    library::db(path)?
        .execute("DELETE FROM metadata WHERE key=?1", [KEY])
        .map_err(|e| e.to_string())?;
    service.disconnect();
    Ok(State::default())
}
#[cfg(not(windows))]
pub fn disconnect(path: &Path, service: &Service) -> Result<State, String> {
    Profile {
        path,
        secrets: &Native,
    }
    .stop(service, false)
}
#[cfg(not(windows))]
pub fn forget(path: &Path, service: &Service) -> Result<State, String> {
    Profile {
        path,
        secrets: &Native,
    }
    .stop(service, true)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
    };

    #[derive(Default)]
    struct FakeSecrets {
        locked: Cell<bool>,
        entries: RefCell<HashMap<String, Vec<u8>>>,
    }

    impl vault::Secrets for FakeSecrets {
        fn get(&self, account: &str) -> Result<Vec<u8>, ()> {
            if self.locked.get() {
                return Err(());
            }
            self.entries.borrow().get(account).cloned().ok_or(())
        }

        fn put(&self, account: &str, bytes: &[u8]) -> Result<(), ()> {
            if self.locked.get() {
                return Err(());
            }
            self.entries
                .borrow_mut()
                .insert(account.into(), bytes.to_vec());
            Ok(())
        }

        fn remove(&self, account: &str) -> Result<(), ()> {
            if self.locked.get() {
                return Err(());
            }
            self.entries.borrow_mut().remove(account);
            Ok(())
        }
    }

    fn fixture_credentials() -> Credentials {
        Credentials {
            client_id: "139728461".into(),
            client_secret: "fixture-secret".into(),
        }
    }

    #[test]
    fn locked_store_preserves_saved_data_and_blocks_reconnect_after_failed_forget() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("library.sqlite");
        let secrets = FakeSecrets::default();
        let profile = vault::Profile {
            path: &path,
            secrets: &secrets,
        };
        let service = Service::default();
        let db = library::db(&path).unwrap();
        secrets.locked.set(true);
        assert!(!profile.save(&fixture_credentials(), true).unwrap());
        assert!(profile.read(&db).unwrap().is_none());
        secrets.locked.set(false);
        assert!(profile.save(&fixture_credentials(), true).unwrap());
        assert!(profile.read(&db).unwrap().unwrap().auto_connect);
        secrets.locked.set(true);
        let state = restore_saved(profile.read(&db), &service).unwrap();
        assert!(state.saved && !state.connected && state.client_id.is_empty());
        assert!(!state.message.is_empty());
        let replacement = Credentials {
            client_secret: "other-secret".into(),
            ..fixture_credentials()
        };
        assert!(profile.save(&replacement, true).is_err());
        let state = profile.stop(&service, true).unwrap();
        assert!(state.saved && !state.connected && state.message.contains("retry"));
        secrets.locked.set(false);
        let saved = profile.read(&db).unwrap().unwrap();
        assert!(!saved.auto_connect);
        assert_eq!(saved.credentials.client_secret, "fixture-secret");
        assert!(!profile.stop(&service, true).unwrap().saved);
        assert!(secrets.entries.borrow().is_empty());
        assert!(profile.read(&db).unwrap().is_none());
    }

    fn roundtrip(secrets: &impl vault::Secrets) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("portable.sqlite");
        let other = root.path().join("native.sqlite");
        let profile = vault::Profile {
            path: &path,
            secrets,
        };
        let copy = vault::Profile {
            path: &other,
            secrets,
        };
        let service = Service::default();
        assert!(profile.save(&fixture_credentials(), true).unwrap());
        let db = library::db(&path).unwrap();
        let marker: String = db
            .query_row(
                "SELECT data FROM metadata WHERE key=?1",
                [vault::KEY],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(marker, "auto");
        let saved = profile.read(&db).unwrap().unwrap();
        assert_eq!(saved.credentials.client_secret, "fixture-secret");
        assert!(saved.auto_connect);
        assert!(copy.save(&saved.credentials, false).unwrap());
        assert!(copy.save(&saved.credentials, false).is_err());
        let state = profile.stop(&service, false).unwrap();
        assert!(state.saved && !state.connected);
        assert!(
            !serde_json::to_string(&state)
                .unwrap()
                .contains("fixture-secret")
        );
        assert!(!profile.read(&db).unwrap().unwrap().auto_connect);
        assert!(!profile.stop(&service, true).unwrap().saved);
        assert!(profile.read(&db).unwrap().is_none());
        let copied = copy.read(&library::db(&other).unwrap()).unwrap().unwrap();
        assert_eq!(copied.credentials.client_secret, "fixture-secret");
        assert!(!copied.auto_connect);
        assert!(!copy.stop(&service, true).unwrap().saved);
    }

    #[test]
    fn external_credentials_are_scoped_to_one_library() {
        let secrets = FakeSecrets::default();
        roundtrip(&secrets);
        assert!(secrets.entries.borrow().is_empty());
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    #[ignore = "requires an isolated, unlocked disposable Keychain or Secret Service"]
    fn isolated_keyring_roundtrip() {
        roundtrip(&vault::Native);
    }

    #[cfg(windows)]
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
    #[cfg(windows)]
    #[test]
    fn damaged_encrypted_details_are_not_silently_replaced() {
        assert!(crypt(b"not a protected blob", false).is_err());
    }
}

pub fn open_registration() -> Result<(), String> {
    crate::links::open_registration()
}
