use super::*;
use crate::tests::{harness_with_state, sample, settle};
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn fixture(installed: &Path) {
    let name = "name:aria";
    let pin = |map: &str| json!([name, format!("0:{map}")]).to_string();
    let lists = json!({
        (json!([false,"0",name]).to_string()): {
            "maxStars":6.25, "anyMods":true,
            "pins":[
                {"key":pin(r#"夜の歌:0:[["NC",{}]]"#), "scoreId":"a",
                "title":"夜の歌", "titleRomanized":"Yoru no Uta","difficulty":"Expert",
                "date":"2020-01-02T01:02:03Z", "note":"練習 🎵"},
                {"key":pin(r#"stable:missing:1:[["DT",{"speed_change":1.35}]]"#),
                "scoreId":"stable:missing", "title":"Unavailable song","difficulty":"Insane",
                "date":"2019-01-02", "note":"last jump","done":true}
            ],"dismissed":[pin("Sunrise")]
        },
        (json!([true,"0",name]).to_string()): {"dismissed":[pin("sample")]},
        (json!([false,"3","id:42"]).to_string()): {"maxStars":3.5}
    });
    let settings = Values::from([
        ("sx-retry-lists-v1".into(), lists.to_string()),
        ("sx-theme".into(), "nord".into()),
        ("sx-view".into(), json!("table").to_string()),
        ("sx-metric".into(), json!("accuracy").to_string()),
        ("sx-romanize-japanese".into(), "false".into()),
        ("sx-volume".into(), "0.7".into()),
        ("sx-replay-folder".into(), json!(installed).to_string()),
        ("sx-replay-auto-reveal".into(), "true".into()),
        ("sx-online-replays".into(), "false".into()),
        ("sx-auto-downloads".into(), "true".into()),
        ("sx-download-songs".into(), json!(installed).to_string()),
        (
            "sx-filters".into(),
            json!({"player":name,"mode":"0","minStars":4.5,
            "maxStars":6.25,"maxNon300":2,"preset":"oneMiss","sort":"gain"})
            .to_string(),
        ),
        (
            "sx-searches".into(),
            json!([{"name":"Warm up","linkedFrom":"Aria",
            "filters":{"player":"id:42","mode":"3","mod":"K4","minPp":50,
            "maxPp":120,"from":"2020-01-02","includeStable":false}}])
            .to_string(),
        ),
    ]);
    storage::profile(installed, &settings);
}

fn retries(home: &Path) -> Value {
    serde_json::from_slice(&fs::read(home.join("retries.json")).unwrap()).unwrap()
}

#[test]
fn first_launch_shows_migrated_goals_and_restart_preserves_removal() {
    let installed = sample();
    let root = installed.path();
    let home = root.join("preview");
    fixture(root);
    let (prefs, message) = first_launch(&home, root).unwrap();
    let report = prefs
        .migration
        .as_ref()
        .unwrap_or_else(|| panic!("{message:?}"));
    assert_eq!(
        (
            report.searches,
            report.pins,
            report.dismissed,
            report.skipped
        ),
        (1, 2, 1, 0)
    );
    assert!(!prefs.romanized && !prefs.cards && prefs.recovery_suggested);
    assert_eq!(prefs.theme, 4);
    assert_eq!(prefs.metric, Sort::Accuracy);
    let active = &prefs.current.as_ref().unwrap().filter;
    assert_eq!(active.stars.min, "4.5");
    assert_eq!(active.stars.max, "6.25");
    assert_eq!(active.extra.imperfect, "2");
    let saved = &prefs.saved["Warm up"];
    assert_eq!(saved.filter.extra.mods, "4K");
    assert_eq!(saved.filter.pp.max, "120");
    assert!(!saved.filter.stable);
    let media = MediaPreferences::read(&home).unwrap();
    assert_eq!(media.volume, 0.7);
    assert_eq!(media.folder.as_deref(), Some(root));
    assert!(media.reveal && !media.check_online);
    let lists = retries(&home);
    let list = &lists["0/name:aria"];
    assert_eq!(list["pins"][0]["note"], "練習 🎵");
    assert_eq!(list["pins"][1]["goal"]["map"], "stable:missing");
    assert_eq!(list["pins"][1]["done"], true);
    assert_eq!(list["dismissed"], json!(["Sunrise"]));
    assert_eq!(list["max_stars"], 6.25);
    assert_eq!(list["any_mods"], true);
    assert_eq!(lists["3/id:42"]["max_stars"], 3.5);
    let state = crate::session::Explorer::start(
        root.join("library.sqlite"),
        &eframe::egui::Context::default(),
        prefs,
        false,
        false,
    );
    let mut h = harness_with_state(state, [1410., 1050.], 1.);
    let data = &h.state().results.as_ref().unwrap().data;
    let linked = h.state().prefs.saved["Warm up"].apply(data).unwrap();
    assert_eq!(linked.account, h.state().filter.account);
    assert!(linked.account.is_some());
    h.get_by_label("Retry list").click();
    settle(&mut h);
    h.get_by_label("My retry list (2)");
    h.get_by_label("Insane · Score unavailable in this library");
    h.get_by_label("Marked done");
    h.query_all_by_label("Remove").next().unwrap().click();
    settle(&mut h);
    h.get_by_label("My retry list (1)");
    h.get_by_label("Library & settings").click();
    settle(&mut h);
    if cfg!(windows) {
        h.get_by_label("Import from the installed Tauri app")
            .click();
        h.run();
        h.get_by_label("Merge searches and retries");
    }
    drop(h);
    let (_, message) = first_launch(&home, root).unwrap();
    assert!(message.is_none());
    assert_eq!(
        retries(&home)["0/name:aria"]["pins"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn existing_preview_wins_conflicts_and_replacing_settings_makes_a_backup() {
    let root = sample();
    let home = root.path().join("native");
    fixture(root.path());
    let (mut prefs, _) = first_launch(&home, root.path()).unwrap();
    prefs.theme = 1;
    prefs.migration = None;
    prefs.saved.get_mut("Warm up").unwrap().filter.search = "edited".into();
    prefs.save().unwrap();
    MediaPreferences::default().write(&home).unwrap();
    let mut lists = retries(&home);
    let list = &mut lists["0/name:aria"];
    list["pins"][0]["note"] = json!("my native edit");
    list["pins"].as_array_mut().unwrap().pop();
    list["max_stars"] = json!(5.);
    fs::write(home.join("retries.json"), lists.to_string()).unwrap();
    let (prefs, _) = first_launch(&home, root.path()).unwrap();
    assert_eq!(prefs.theme, 1);
    assert_eq!(prefs.migration.unwrap().pins, 1);
    let merged = manual(&home, root.path(), Mode::Merge).unwrap();
    assert_eq!(merged.prefs.migration.unwrap().pins, 0);
    assert_eq!(merged.media.volume, 0.5);
    let before = fs::read(home.join("settings.json")).unwrap();
    let imported = manual(&home, root.path(), Mode::UseInstalled).unwrap();
    assert_eq!(imported.prefs.theme, 4);
    assert_eq!(imported.media.volume, 0.7);
    assert_eq!(imported.prefs.saved["Warm up"].filter.search, "edited");
    let list = &retries(&home)["0/name:aria"];
    assert_eq!(list["pins"][0]["note"], "my native edit");
    assert_eq!(list["pins"].as_array().unwrap().len(), 2);
    assert_eq!(list["max_stars"], 5.);
    let backup = fs::read_dir(&home)
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("before-import-")
        })
        .unwrap();
    assert_eq!(
        before,
        fs::read(backup.path().join("settings.json")).unwrap()
    );
}

#[test]
fn failed_imports_preserve_files_and_can_be_retried() {
    let installed = sample();
    let root = installed.path();
    let home = root.join("preview");
    assert!(first_launch(&home, root).unwrap().1.is_none());
    assert!(!home.exists());
    fs::create_dir_all(root.join("EBWebView/Default/Local Storage/leveldb")).unwrap();
    assert!(
        first_launch(&home, root)
            .unwrap()
            .1
            .unwrap()
            .contains("paused")
    );
    fixture(root);
    fs::write(home.join("retries.json"), b"broken").unwrap();
    let (prefs, msg) = first_launch(&home, root).unwrap();
    assert!(prefs.migration.is_none() && msg.unwrap().contains("paused"));
    assert_eq!(fs::read(home.join("retries.json")).unwrap(), b"broken");
    assert!(!home.join("media.json").exists());
    fs::remove_file(home.join("retries.json")).unwrap();
    assert!(first_launch(&home, root).unwrap().0.migration.is_some());
}

#[test]
#[ignore = "requires SCORE_EXPLORER_WEBVIEW_SNAPSHOT and SCORE_EXPLORER_PREVIEW_DB"]
fn installed_profile_to_temporary_preview() {
    let source = PathBuf::from(std::env::var_os("SCORE_EXPLORER_WEBVIEW_SNAPSHOT").unwrap());
    let library = PathBuf::from(std::env::var_os("SCORE_EXPLORER_PREVIEW_DB").unwrap());
    let installed = library.parent().unwrap();
    assert_eq!(
        source,
        installed.join("EBWebView/Default/Local Storage/leveldb")
    );
    let before = storage::read(&source).unwrap();
    let home = tempfile::tempdir().unwrap();
    let start = std::time::Instant::now();
    let (prefs, msg) = first_launch(home.path(), installed).unwrap();
    let elapsed = start.elapsed();
    let report = prefs
        .migration
        .as_ref()
        .unwrap_or_else(|| panic!("{msg:?}"));
    println!(
        "Migration took {elapsed:?} for {} supported keys. {}",
        before.len(),
        report.summary()
    );
    assert_eq!(report.skipped, 0);
    assert!(prefs.current.is_some());
    assert_eq!(before, storage::read(&source).unwrap());
    let (reopened, msg) = first_launch(home.path(), installed).unwrap();
    assert!(msg.is_none());
    assert_eq!(reopened.migration.unwrap().dismissed, report.dismissed);
    drop(before);
    let loaded = std::time::Instant::now();
    let app = crate::session::Explorer::start(
        library,
        &eframe::egui::Context::default(),
        prefs,
        false,
        false,
    );
    let mut h = harness_with_state(app, [1320., 830.], 1.);
    let results = h.state().results.as_ref().unwrap();
    assert!(!results.data.plays.is_empty());
    let measure = std::env::var_os("SCORE_EXPLORER_MEASURE_IDLE").is_some();
    println!(
        "Profile loaded {} plays, {} results, cards={} in {:?}",
        results.data.plays.len(),
        results.rows.len(),
        h.state().prefs.cards,
        loaded.elapsed()
    );
    if measure {
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    let start = std::time::Instant::now();
    h.get_by_label("Retry list").click();
    settle(&mut h);
    println!("Retry list ready in {:?}", start.elapsed());
    if measure {
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}

#[test]
fn imported_pin_follows_an_exact_score_to_a_linked_account_once() {
    let root = sample();
    let home = root.path().join("preview");
    fixture(root.path());
    let library = root.path().join("library.sqlite");
    let db = Connection::open(&library).unwrap();
    db.execute(
        "UPDATE scores SET data=json_set(data,'$.playerId',55) WHERE id IN ('a','alias','c','d')",
        [],
    )
    .unwrap();
    drop(db);
    let (prefs, _) = first_launch(&home, root.path()).unwrap();
    let state = crate::session::Explorer::start(
        library,
        &eframe::egui::Context::default(),
        prefs,
        false,
        false,
    );
    let mut h = harness_with_state(state, [1410., 1050.], 1.);
    h.get_by_label("Retry list").click();
    settle(&mut h);
    h.get_by_label("My retry list (1)");
    h.get_by_label("夜の歌");
    let list = retries(&home);
    assert_eq!(list["0/id:55"]["pins"][0]["note"], "練習 🎵");
    assert_eq!(list["0/name:aria"]["pins"][0]["score_id"], "stable:missing");
    drop(h);
    let report = manual(&home, root.path(), Mode::Merge)
        .unwrap()
        .prefs
        .migration
        .unwrap();
    assert_eq!(report.pins, 0);
}

#[test]
fn cancelling_then_confirming_an_import_preserves_an_unavailable_search() {
    let root = sample();
    let home = root.path().join("native");
    let installed = root.path().to_owned();
    storage::profile(
        &installed,
        &Values::from([
            ("sx-theme".into(), "nord".into()),
            (
                "sx-filters".into(),
                json!({"player":"id:404","search":"unavailable","mode":"0"}).to_string(),
            ),
        ]),
    );
    let prefs = Preferences::open(&home.join("settings.json")).unwrap();
    let state = crate::session::Explorer::start(
        installed.join("library.sqlite"),
        &eframe::egui::Context::default(),
        prefs,
        false,
        false,
    );
    let mut h = egui_kittest::Harness::builder()
        .with_size([960., 660.])
        .build_ui_state(
            move |ui, app: &mut crate::session::Explorer| {
                app.poll();
                app.import_panel(ui, app.pending, &installed);
            },
            state,
        );
    settle(&mut h);
    for button in [
        "Import from the installed Tauri app",
        "Use Tauri settings too…",
        "Cancel",
    ] {
        h.get_by_label(button).click();
        h.run();
    }
    assert!(!home.join("settings.json").exists());
    for button in ["Use Tauri settings too…", "Back up and import"] {
        h.get_by_label(button).click();
        h.run();
    }
    assert_eq!(h.state().filter.search, "unavailable");
    assert_eq!(h.state().filter.account, None);
    h.state_mut().save_preferences();
    let restored = Preferences::open(&home.join("settings.json")).unwrap();
    assert_eq!(restored.theme, 4);
    let saved = &restored.saved["Unavailable player (id:404)"];
    assert_eq!(saved.filter.search, "unavailable");
    assert_eq!(saved.account.as_deref(), Some("id:404"));
}
