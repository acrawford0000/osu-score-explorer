use super::*;
use crate::query::{Preset, Sort};
use rusqlite::{Connection, MAIN_DB, OpenFlags, params};
use score_explorer::library;
use serde_json::json;

fn sample() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.sqlite");
    let db = library::db_for_inspection(&path).unwrap();
    db.execute(
        "INSERT OR REPLACE INTO metadata VALUES('default_player','Aria')",
        [],
    )
    .unwrap();
    for (id, client, player, stars, misses, pp) in [
        ("a", "stable", "Aria", 5.2, 1, 213.),
        ("b", "lazer", "Aria", 5.2, 1, 213.),
        ("c", "stable", "Aria", 6.2, 0, 240.),
        ("d", "lazer", "Guest", 5.2, 2, 182.),
    ] {
        let score = json!({"id":id,"mapHash":if id=="c"{"song2"}else{"song1"},"source":client,
            "mode":0,"player":player,"title":"夜の歌","titleRomanized":"Yoru no Uta",
            "artist":"Test","difficulty":"Expert","mapper":"Mapper","date":"2020-03-04T01:00:00Z",
            "combo":641,"maxCombo":705,"stars":stars,"misses":misses,"pp":pp,"fcPp":pp+17.,
            "fc":false,"ss":false,"accuracy":99.5,"n300":310,"n100":0,"n50":0,"rawScore":123456,
            "mods":576,"status":"Ready","hasArtwork":false,"calculationVersion":library::ENGINE});
        db.execute(
            "INSERT INTO scores(id,data) VALUES(?1,?2)",
            params![id, score.to_string()],
        )
        .unwrap();
    }
    db.execute("INSERT INTO score_links VALUES('b','a')", [])
        .unwrap();
    dir
}

#[test]
fn reopening_checks_only_the_private_api_cache_and_allows_retry() {
    fn settle(app: &mut App) {
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while app.working() {
            app.poll();
            assert!(Instant::now() < deadline, "startup worker did not finish");
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        assert!(app.error.is_empty());
    }

    let dir = sample();
    let library = dir.path().join("library.sqlite");
    let prefs = dir.path().join("preferences.json");
    let cache = dir.path().join("online.sqlite");
    let original = std::fs::read(&library).unwrap();
    let open = || App::new(library.clone(), Some(prefs.clone()), false);
    let mut first = open();
    settle(&mut first);
    first.save();
    assert!(!first.online.state.saved && !cache.exists());
    drop(first);

    // Malformed records fail before any network or system keyring access.
    library::db_for_inspection(&cache)
        .unwrap()
        .execute_batch(
            "INSERT INTO metadata VALUES('osu_api_connection_dpapi_v1','invalid fixture');
             INSERT INTO metadata VALUES('osu_api_connection_keyring_v1','invalid fixture');",
        )
        .unwrap();
    let mut reopened = open();
    settle(&mut reopened);
    assert!(reopened.online.state.saved && !reopened.online.state.connected);
    assert!(!reopened.online.message.is_empty());
    assert!(!reopened.online.message.contains("invalid fixture"));

    // Simulate the cache being cleared in a second window, then retry.
    Connection::open(&cache)
        .unwrap()
        .execute(
            "DELETE FROM metadata WHERE key LIKE 'osu_api_connection_%'",
            [],
        )
        .unwrap();
    reopened.online.change(online::Action::Restore);
    settle(&mut reopened);
    assert!(!reopened.online.state.saved && !reopened.online.state.connected);
    assert!(reopened.online.message.is_empty());
    assert_eq!(std::fs::read(&library).unwrap(), original);
}

#[test]
fn native_filters_and_chart_preserve_the_desktop_history() {
    let dir = sample();
    let path = dir.path().join("library.sqlite");
    let expected = Catalog::from_library(library::load(&path).unwrap());
    let bytes = std::fs::read(&path).unwrap();
    let data = Catalog::open(&path).unwrap();
    assert_eq!(data, expected);
    assert_eq!(bytes, std::fs::read(path).unwrap());
    assert_eq!(data.plays.len(), 3);
    assert_eq!(data.plays[0].source(), "stable + lazer");
    let mut f = Filter {
        account: data.default_player,
        preset: Preset::AlmostSs,
        ..Default::default()
    };
    let mut order = Order::default();
    for search in ["夜の歌", "yoru no uta"] {
        f.search = search.into();
        f.stars.min = "5.2".into();
        f.stars.max = "5.2".into();
        assert_eq!(order.matching(&data, &f).unwrap(), [0]);
    }
    f.stars.min = "6".into();
    assert!(order.matching(&data, &f).is_err());
    f.stars = Default::default();
    f.preset = Preset::All;
    f.sort = Sort::Gain;
    assert_eq!(data.plays[0].gain(), Some(17.));
    let a = Analysis {
        page: Page::Progression,
        ..Default::default()
    };
    let (_, r) = a.run(&data, &f, &mut order).unwrap();
    assert_eq!(r.points[0].count, 2);
    assert_eq!(r.points[0].label, "2020");
    let a = Analysis {
        page: Page::Compare,
        opponent: data.account_for("Guest"),
        ..Default::default()
    };
    let (_, r) = a.run(&data, &f, &mut order).unwrap();
    assert_eq!(r.comparison.shared, 1);
}

#[test]
fn a_pin_follows_only_its_verified_original_play() {
    let dir = sample();
    let mut data = Catalog::open(&dir.path().join("library.sqlite")).unwrap();
    let mut pin = Pin::of(&data, 0);
    pin.note = "Last jump".into();
    let mut missing = Pin::of(&data, 1);
    missing.score_id = "unavailable".into();
    let mut lists = Lists::new();
    lists.entry("0/name:aria".into()).or_default().pins = vec![pin, missing];
    let player = data.plays[0].account;
    data.players[player].key = "id:42".into();
    retry::relink(&mut lists, &data);
    retry::relink(&mut lists, &data);
    assert_eq!(lists["0/id:42"].pins.len(), 1);
    assert_eq!(lists["0/id:42"].pins[0].note, "Last jump");
    assert_eq!(lists["0/name:aria"].pins[0].score_id, "unavailable");
}

#[test]
#[ignore = "requires SCORE_EXPLORER_PREVIEW_DB with an installed Windows library"]
fn verify_installed_library() {
    let source = PathBuf::from(std::env::var_os("SCORE_EXPLORER_PREVIEW_DB").unwrap());
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("copy.sqlite");
    Connection::open_with_flags(&source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .unwrap()
        .backup(MAIN_DB, &temp, None)
        .unwrap();
    let data = Catalog::open(&temp).unwrap();
    let expected = Catalog::from_library(library::load(&temp).unwrap());
    assert!(data == expected, "mismatched desktop score projection");
    let prefs = legacy::read(&source).unwrap();
    let dismissed: usize = prefs.retries.values().map(|r| r.dismissed.len()).sum();
    prefs.save(&dir.path().join("settings.json")).unwrap();
    println!(
        "{} plays, {} maps, {} players, {} retry lists, {} dismissals",
        data.plays.len(),
        data.songs.len(),
        data.players.len(),
        prefs.retries.len(),
        dismissed
    );
}

#[test]
fn missing_player_names_get_a_label_without_changing_the_account() {
    let dir = sample();
    let mut lib = library::load(&dir.path().join("library.sqlite")).unwrap();
    let guest = lib.scores.iter_mut().find(|s| s.player == "Guest").unwrap();
    guest.player = "  ".into();
    guest.player_id = None;
    let d = Catalog::from_library(lib);
    let p = d.players.iter().find(|p| p.key == "name:").unwrap();
    assert_eq!(p.name, "Unnamed player");
    assert_ne!(d.players[d.default_player.unwrap()].name, p.name);
}
