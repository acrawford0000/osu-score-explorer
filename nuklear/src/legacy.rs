//! The installed app's default profile is read once, without WebView2.
//! A custom database does not opt into importing personal settings.
mod filters;
mod storage;
use super::{Settings, retry};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn read(library: &Path) -> Result<Settings, String> {
    let mut prefs = Settings::default();
    let Some(root) = library.parent() else {
        return Ok(prefs);
    };
    let profile = root.join("EBWebView/Default/Local Storage/leveldb");
    if !fs::exists(&profile).map_err(|e| e.to_string())? {
        return Ok(prefs);
    }
    let values = storage::read(&profile).map_err(|e| {
        format!("Tauri import paused. {e} This session will use temporary settings.")
    })?;
    if let Some(raw) = values.get("sx-filters")
        && let Ok(v) = serde_json::from_str(raw)
        && let Some((f, account)) = filters::parse(v)
    {
        prefs.filter = f;
        prefs.player =
            account.or_else(|| values.contains_key("sx-player-selected").then(String::new));
    }
    if let Some(raw) = values.get("sx-retry-lists-v1") {
        prefs.retries = retry::import::import(raw)?;
    }
    if let Some(raw) = values.get("sx-view") {
        prefs.cards = raw != "\"table\"";
    }
    if let Some(raw) = values.get("sx-romanize-japanese") {
        prefs.romanized = raw != "false";
    }
    if let Some(raw) = values.get("sx-volume")
        && let Ok(v) = raw.parse::<f32>()
        && v.is_finite()
    {
        prefs.volume = v.clamp(0., 1.);
    }
    prefs.export = values
        .get("sx-replay-folder")
        .and_then(|s| serde_json::from_str::<PathBuf>(s).ok())
        .filter(|p| p.is_absolute());
    import_extras(&mut prefs, &values);
    Ok(prefs)
}
fn import_extras(prefs: &mut Settings, values: &storage::Values) {
    if let Some(raw) = values.get("sx-searches")
        && let Ok(rows) = serde_json::from_str::<Vec<serde_json::Value>>(raw)
    {
        for item in rows {
            if let Some(name) = item["name"]
                .as_str()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                && let Some(pair) = filters::parse(item["filters"].clone())
            {
                prefs.saved.entry(name.to_owned()).or_insert(pair);
            }
        }
    }
    if let Some(raw) = values.get("sx-download-songs")
        && let Ok(path) = serde_json::from_str::<String>(raw)
    {
        prefs.recovery = path;
    }
    if let Some(v) = values.get("sx-metric") {
        prefs.metric = match v.trim_matches('"') {
            "accuracy" => crate::query::Sort::Accuracy,
            "pp" => crate::query::Sort::Pp,
            _ => crate::query::Sort::Stars,
        };
    }
    prefs.theme = crate::theme::get(values.get("sx-theme").map_or("bento", String::as_str))
        .id
        .into();
    prefs.reveal = values
        .get("sx-replay-auto-reveal")
        .is_some_and(|v| v == "true");
    prefs.lookup = values.get("sx-online-replays").is_none_or(|v| v != "false");
}
pub fn upgrade(prefs: &mut Settings, library: &Path) -> Result<(), String> {
    if prefs.settings_version >= 1 {
        return Ok(());
    }
    if let Some(root) = library.parent() {
        let profile = root.join("EBWebView/Default/Local Storage/leveldb");
        if profile.is_dir() {
            import_extras(prefs, &storage::read(&profile)?);
        }
    }
    if library.is_file() {
        let db = rusqlite::Connection::open_with_flags(
            library,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| e.to_string())?;
        prefs.launchers = score_explorer::replay_actions::read_settings(&db)?;
    }
    prefs.settings_version = 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn preferences_and_goals_are_read_once_into_a_separate_profile() {
        let root = tempfile::tempdir().unwrap();
        let scope = json!([false, "0", "name:aya"]).to_string();
        let key = json!(["name:aya", "0:abc:0:[]"]).to_string();
        let values=storage::Values::from([
            ("sx-volume".to_owned(),"0.22".to_owned()),
            ("sx-view".to_owned(),json!("table").to_string()),
            ("sx-filters".to_owned(),json!({"player":"name:aya","minStars":4.7,"maxStars":6.3}).to_string()),
            ("sx-retry-lists-v1".to_owned(),json!({(scope):{"pins":[{"key":key,"scoreId":"x","date":"2025-04-01","title":"春","note":"練習","difficulty":"Hard","done":true}],"maxStars":6.1,"dismissed":[json!(["name:aya","0:other"]).to_string()]}}).to_string())
        ]);
        storage::profile(root.path(), &values);
        let mut prefs = read(&root.path().join("library.sqlite")).unwrap();
        assert_eq!(prefs.volume, 0.22);
        assert!(!prefs.cards);
        assert_eq!(prefs.filter.stars.max, "6.3");
        let list = prefs.retries.get_mut("0/name:aya").unwrap();
        assert!(list.pins[0].done);
        assert_eq!(list.pins[0].note, "練習");
        assert_eq!(list.dismissed, ["other"]);
        list.pins.clear();
        let file = root.path().join("native/preferences.json");
        prefs.save(&file).unwrap();
        assert!(
            Settings::load(&file).unwrap().retries["0/name:aya"]
                .pins
                .is_empty()
        );
    }
}
