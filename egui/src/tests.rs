use crate::{
    catalog::Catalog,
    query::{Filter, Order, Preset, Sort},
    session::Explorer,
    ui,
};
use eframe::egui::{self, Key};
use egui_kittest::{Harness, kittest::Queryable};
use rusqlite::params;
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) fn sample() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let db =
        score_explorer::library::db_for_inspection(&dir.path().join("library.sqlite")).unwrap();
    db.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','stable')",
        [],
    )
    .unwrap();
    for (id, source, mode, player, title, stars, pp, misses, combo, ss) in [
        (
            "a",
            "stable",
            0,
            "Aria",
            "夜の歌",
            Some(5.),
            Some(205.),
            1,
            700,
            false,
        ),
        (
            "alias",
            "lazer",
            0,
            "Aria",
            "夜の歌",
            Some(5.),
            Some(205.),
            1,
            700,
            false,
        ),
        (
            "b",
            "stable",
            0,
            "Guest",
            "Twilight",
            Some(6.),
            Some(180.),
            0,
            700,
            false,
        ),
        ("c", "lazer", 0, "Aria", "Sunrise", None, None, 0, 800, true),
        (
            "d",
            "lazer",
            3,
            "Aria",
            "Moonrise",
            Some(4.),
            Some(90.),
            1,
            660,
            false,
        ),
    ] {
        let score = serde_json::json!({
            "id":id,"mapHash":title,"source":source,"mode":mode,"player":player,"title":title,
            "titleRomanized": if title == "夜の歌" {"Yoru no Uta"} else {title},
            "artist":"Test Artist","mapper":"Mapper","difficulty":"Expert","date":"2020-01-02T01:02:03Z",
            "stars":stars,"pp":pp,"fcPp":pp.map(|v|v+8.),"misses":misses,"ss":ss,"fc":combo==800,
            "combo":combo,"maxCombo":800,"n300":999,"n100":0,"n50":0,"accuracy":99.5,
            "rawScore":150000,"mods":576,"status":"Ready","hasArtwork":false,
            "calculationVersion":score_explorer::library::ENGINE
        });
        db.execute(
            "INSERT INTO scores(id,data) VALUES(?1,?2)",
            params![id, score.to_string()],
        )
        .unwrap();
    }
    db.execute("INSERT INTO score_links VALUES('alias','a')", [])
        .unwrap();
    dir
}

#[test]
fn projection_merges_clients_and_filters_in_both_spellings() {
    let dir = sample();
    let file = dir.path().join("library.sqlite");
    let before = std::fs::read(&file).unwrap();
    let data = Catalog::open(&file).unwrap();
    assert_eq!(before, std::fs::read(file).unwrap());
    assert_eq!(data.plays.len(), 4);
    assert_eq!(data.plays[0].source(), "stable + lazer");
    assert_eq!(&*data.plays[0].mods, "NC");
    let mut order = Order::default();
    let mut f = Filter::default();
    for (preset, count) in Preset::ALL.into_iter().zip([3, 1, 1, 1, 1, 1]) {
        f.preset = preset;
        assert_eq!(order.matching(&data, &f).unwrap().len(), count);
    }
    f = Filter {
        stable: false,
        ..Default::default()
    };
    assert_eq!(order.matching(&data, &f).unwrap(), [0, 2]);
    for query in ["夜の", "YORU mapper", "Test   Uta"] {
        f.search = query.into();
        assert_eq!(order.matching(&data, &f).unwrap(), [0]);
    }
    f = Filter {
        sort: Sort::Pp,
        ascending: true,
        ..Default::default()
    };
    assert_eq!(order.matching(&data, &f).unwrap(), [1, 0, 2]);
    f.stars.min = "5".into();
    f.stars.max = "5".into();
    assert_eq!(order.matching(&data, &f).unwrap(), [0]);
    f.stars.max = "4".into();
    assert!(order.matching(&data, &f).is_err());
    f.stars.max = "NaN".into();
    assert!(order.matching(&data, &f).is_err());
}

#[test]
fn a_link_cycle_cannot_hide_plays_or_double_count_duplicate_ids() {
    let dir = sample();
    let path = dir.path().join("library.sqlite");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("INSERT INTO score_links VALUES('a','alias');
        INSERT INTO scores(id,data) SELECT 'other',json_set(data,'$.player','Latest') FROM scores WHERE id='b';").unwrap();
    let data = Catalog::open(&path).unwrap();
    assert_eq!(data.plays.len(), 5);
    assert_eq!(&*data.plays[2].player, "Latest");
    assert_eq!(data.plays[0].source(), "stable");
    assert_eq!(data.plays[1].source(), "lazer");
}

#[test]
fn missing_or_unrelated_database_is_never_initialized() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("missing.sqlite");
    assert!(Catalog::open(&p).is_err());
    assert!(!p.exists());
    let conn = rusqlite::Connection::open(&p).unwrap();
    conn.execute_batch("CREATE TABLE other(test TEXT)").unwrap();
    assert!(Catalog::open(&p).is_err());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r
            .get::<_, i32>(0))
            .unwrap(),
        1
    );
}

type Browser = Harness<'static, Explorer>;

fn harness(path: &Path, size: [f32; 2], scale: f32) -> Browser {
    let ctx = egui::Context::default();
    let state = Explorer::new(path.to_path_buf(), &ctx);
    harness_with_state(state, size, scale)
}

pub(crate) fn harness_with_state(state: Explorer, size: [f32; 2], scale: f32) -> Browser {
    let theme = state.prefs.theme;
    let mut h = Harness::builder()
        // Card thumbnails and replay badges can finish on different frames.
        // Keep a finite repaint limit while allowing the last visible rows to settle.
        .with_max_steps(32)
        // Kittest applies its base theme after the app context setup.
        .with_theme(ui::base_theme(theme))
        .with_context_setup(move |ctx| {
            ui::apply_theme(ctx, theme);
            ctx.add_font_provider(Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        .with_render_cursor(false)
        .with_size(size)
        .with_pixels_per_point(scale)
        .build_ui_state(|ui, app: &mut Explorer| app.show(ui), state);
    settle(&mut h);
    h
}

pub(crate) fn settle(h: &mut Browser) {
    let deadline = Instant::now() + Duration::from_secs(45);
    h.step();
    while h.state().pending
        || h.state().art_pending()
        || (h.state().analysis.page == crate::analysis::Page::Retry && h.state().retries.ranking())
    {
        assert!(Instant::now() < deadline, "timed out waiting for library");
        std::thread::sleep(Duration::from_millis(4));
        h.step();
    }
    h.run();
    assert!(h.state().failure.is_none(), "{:?}", h.state().failure);
}

#[test]
fn click_through_search_details_and_reset() {
    let dir = sample();
    for (size, scale) in [([1000., 660.], 1.), ([1350., 840.], 1.5)] {
        let mut h = harness(&dir.path().join("library.sqlite"), size, scale);
        h.key_press(Key::End);
        settle(&mut h);
        assert_eq!(h.state().selection, Some(2));
        h.key_press(Key::Home);
        settle(&mut h);
        assert_eq!(h.state().selection, Some(0));
        h.get_by_label("SS chokes").click();
        settle(&mut h);
        assert_eq!(h.state().results.as_ref().unwrap().rows.len(), 1);
        h.get_by_label_contains("Yoru no Uta").click();
        settle(&mut h);
        h.get_by_label("213.0 pp if FC");
        h.get_by_label("Close").click();
        settle(&mut h);
        h.get_by_label("Reset filters").click();
        settle(&mut h);
        h.key_press_modifiers(egui::Modifiers::COMMAND, Key::F);
        h.run();
        h.get_by_label("Search scores").type_text("Twilight");
        settle(&mut h);
        assert_eq!(h.state().results.as_ref().unwrap().rows.len(), 1);
        h.get_by_label_contains("Twilight");
    }
}

#[test]
fn replacement_results_clear_an_old_selection_even_during_a_search() {
    let dir = sample();
    let mut h = harness(&dir.path().join("library.sqlite"), [1100., 720.], 1.);
    let app = h.state_mut();
    app.filter.search = "sunrise".into();
    app.submit();
    app.filter.search = "Twilight".into();
    app.submit();
    // A click on the old list can arrive before the worker replies.
    app.selection = Some(2);
    settle(&mut h);
    assert!(h.state().selection.is_none());
    h.get_by_label_contains("Twilight");
    h.key_press(Key::ArrowDown);
    settle(&mut h);
    h.get_by_label("188.0 pp if FC");
    h.key_press(Key::Escape);
    settle(&mut h);
    assert!(h.state().selection.is_none());
}

#[test]
fn bounds_sources_and_spelling_are_interactive() {
    let dir = sample();
    let mut h = harness(&dir.path().join("library.sqlite"), [1000., 660.], 1.);
    h.get_by_label("Filters").click();
    settle(&mut h);
    for (name, value) in [("Max Stars", "5"), ("Min Stars", "5")] {
        h.get_by_label(name).click();
        h.run();
        h.get_by_label(name).type_text(value);
        settle(&mut h);
    }
    assert_eq!(h.state().results.as_ref().unwrap().rows, [0]);
    h.get_by_label("Romanized titles").click();
    settle(&mut h);
    h.get_by_label_contains("夜の歌");
    h.get_by_label("stable").click();
    settle(&mut h);
    assert_eq!(h.state().results.as_ref().unwrap().rows, [0]);
    h.get_by_label("lazer").click();
    settle(&mut h);
    h.get_by_label("Select stable or lazer.");
    h.get_by_label("No stable   ×").click();
    settle(&mut h);
    assert!(h.state().filter.stable);
    assert!(!h.state().filter.lazer);
    h.get_by_label("Reset filters").click();
    settle(&mut h);
    assert_eq!(h.state().results.as_ref().unwrap().rows.len(), 3);
}

#[test]
fn saved_account_is_restored_and_can_be_changed() {
    let dir = sample();
    let path = dir.path().join("library.sqlite");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute(
        "INSERT OR REPLACE INTO metadata VALUES('default_player','aria')",
        [],
    )
    .unwrap();
    let mut warming = Explorer::new(path.clone(), &egui::Context::default());
    warming.analysis.page = crate::analysis::Page::Progression;
    warming.submit();
    let deadline = Instant::now() + Duration::from_secs(5);
    while warming.pending {
        assert!(Instant::now() < deadline);
        warming.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(warming.filter.account.is_some());
    let mut h = harness(&path, [1100., 720.], 1.);
    assert_eq!(h.state().results.as_ref().unwrap().rows, [0, 2]);
    h.get_by_label("Player").click();
    h.run();
    h.get_by_label("Guest").click();
    settle(&mut h);
    assert_eq!(h.state().results.as_ref().unwrap().rows, [1]);
    h.get_by_label("Reload library").click();
    settle(&mut h);
    assert_eq!(h.state().results.as_ref().unwrap().rows, [1]);
}

/// Explicit local diagnostics only. No windows, writes to the library, or uploads.
#[test]
#[ignore = "requires SCORE_EXPLORER_PREVIEW_DB"]
fn library_preview() {
    let path = std::env::var_os("SCORE_EXPLORER_PREVIEW_DB").unwrap();
    let start = Instant::now();
    let mut h = harness(Path::new(&path), [1350., 840.], 1.);
    let results = h.state().results.as_ref().unwrap();
    println!(
        "{} scores, {} visible results in {:?}, {} unique song records",
        results.data.plays.len(),
        results.rows.len(),
        start.elapsed(),
        results.data.songs.len()
    );
    if std::env::var_os("SCORE_EXPLORER_MEASURE_IDLE").is_some() {
        std::thread::sleep(Duration::from_millis(400));
    }
    h.get_by_role_and_label(egui::Role::Button, "SS chokes")
        .click();
    settle(&mut h);
    if let Some(file) = std::env::var_os("SCORE_EXPLORER_CAPTURE") {
        let frame: image::RgbaImage = h.render().unwrap();
        frame.save(&file).unwrap();
        h.set_size(egui::vec2(1000., 660.));
        h.key_press(Key::ArrowDown);
        settle(&mut h);
        let frame = h.render().unwrap();
        frame
            .save(Path::new(&file).with_extension("details.png"))
            .unwrap();
        h.set_size(egui::vec2(1350., 840.));
        settle(&mut h);
        if h.state().filter.account.is_some() {
            for (label, extension) in [
                ("Progression", "progression.png"),
                ("Retry list", "retries.png"),
                ("Library & settings", "settings.png"),
                ("Explore scores", "browse.png"),
            ] {
                h.get_by_role_and_label(egui::Role::Button, label).click();
                settle(&mut h);
                if label == "Progression" {
                    h.get_by_label("Full history").click();
                    settle(&mut h);
                }
                let frame = h.render().unwrap();
                frame
                    .save(Path::new(&file).with_extension(extension))
                    .unwrap();
            }
            h.get_by_role_and_label(egui::Role::Button, "SS chokes")
                .click();
            settle(&mut h);
            h.get_by_label("Cards").click();
            settle(&mut h);
            // Allow the settled-viewport replay badges to finish before the capture.
            for _ in 0..38 {
                std::thread::sleep(Duration::from_millis(18));
                h.step();
            }
            h.render()
                .unwrap()
                .save(Path::new(&file).with_extension("cards.png"))
                .unwrap();
            h.set_size(egui::vec2(1920., 1017.));
            settle(&mut h);
            h.render()
                .unwrap()
                .save(Path::new(&file).with_extension("cards-wide.png"))
                .unwrap();
            h.get_by_label("Progression").click();
            settle(&mut h);
            h.render()
                .unwrap()
                .save(Path::new(&file).with_extension("progression-wide.png"))
                .unwrap();
            h.set_size(egui::vec2(1350., 840.));
            settle(&mut h);
            for (theme, name) in [
                ("Explorer Light", "light"),
                ("Explorer Dark", "dark"),
                ("Bento", "bento"),
                ("Serika Dark", "serika"),
                ("Nord", "nord"),
                ("Paper", "paper"),
                ("osu! Web Dark", "osu-web"),
                ("Discord Dark", "discord"),
                ("Catppuccin", "catppuccin"),
            ] {
                h.get_by_role_and_label(egui::Role::Button, "Library & settings")
                    .click();
                settle(&mut h);
                h.get_by_label(theme).click();
                settle(&mut h);
                h.render()
                    .unwrap()
                    .save(Path::new(&file).with_extension(format!("settings-{name}.png")))
                    .unwrap();
                h.get_by_role_and_label(egui::Role::Button, "SS chokes")
                    .click();
                settle(&mut h);
                h.render()
                    .unwrap()
                    .save(Path::new(&file).with_extension(format!("cards-{name}.png")))
                    .unwrap();
            }
            h.get_by_label("Table").click();
            settle(&mut h);
        }
    }
    h.get_by_label("Reset filters").click();
    settle(&mut h);
    for preset in Preset::ALL {
        h.get_by_role_and_label(egui::Role::Button, preset.name())
            .click();
        settle(&mut h);
        println!(
            "{} {}",
            preset.name(),
            h.state().results.as_ref().unwrap().rows.len()
        );
    }
    assert!(h.state().results.is_some());
}

fn history() -> tempfile::TempDir {
    let dir = sample();
    let db = rusqlite::Connection::open(dir.path().join("library.sqlite")).unwrap();
    db.execute_batch("
        INSERT OR REPLACE INTO metadata VALUES('default_player','aria');
        INSERT INTO scores(id,data) SELECT 'e',json_set(data,'$.id','e','$.date','2022-02-04T00:00:00+00:00','$.pp',245,'$.fc',json('true'),'$.misses',0,'$.combo',800) FROM scores WHERE id='a';
        INSERT INTO scores(id,data) SELECT 'f',json_set(data,'$.id','f','$.date','2020-01-02T01:02:03+00:00','$.pp',191) FROM scores WHERE id='a';
        INSERT INTO scores(id,data) SELECT 'g',json_set(data,'$.id','g','$.player','Guest','$.pp',202) FROM scores WHERE id='a';
        INSERT INTO scores(id,data) SELECT 'h',json_set(data,'$.id','h','$.player','Guest','$.pp',257,'$.modsJson','[{\"acronym\":\"NC\",\"settings\":{\"speed_change\":1.3}}]') FROM scores WHERE id='a';
        INSERT INTO scores(id,data) SELECT 'i',json_set(data,'$.id','i','$.player','Guest','$.pp',260,'$.gameplayLazer',json('true')) FROM scores WHERE id='a';
    ").unwrap();
    dir
}

#[test]
fn periods_attempts_and_comparisons_keep_exact_rules_and_real_utc_order() {
    use crate::analysis::{Analysis, Attempts, Page};
    use crate::query::{Cleared, ModPolicy};
    let dir = history();
    let data = Catalog::open(&dir.path().join("library.sqlite")).unwrap();
    let by_id = |id: &str| data.plays.iter().position(|p| p.id.as_ref() == id).unwrap();
    let old = by_id("a");
    let latest = by_id("e");
    assert_eq!(Attempts::find(&data, old, false).previous, None);
    let attempts = Attempts::find(&data, latest, false);
    assert_eq!(attempts.rows.len(), 3);
    assert_eq!(attempts.pp, Some(old));
    assert_eq!(attempts.previous, Some(old));
    let mut f = Filter {
        account: data.default_player,
        ..Default::default()
    };
    let mut a = Analysis {
        page: Page::Compare,
        opponent: Some(data.plays[by_id("g")].account),
        ..Default::default()
    };
    let mut order = Order::default();
    let (_, r) = a.run(&data, &f, &mut order).unwrap();
    assert_eq!(r.comparison.pairs, [[Some(latest), Some(by_id("g"))]]);
    assert_eq!(r.comparison.only, [1, 3]);
    a.page = Page::Progression;
    a.unique = true;
    a.metric = Sort::Pp;
    let (_, r) = a.run(&data, &f, &mut order).unwrap();
    assert_eq!(r.points.len(), 3);
    assert_eq!(r.points[0].mean, Some(205.));
    assert_eq!(r.points[0].missing, 1);
    assert_eq!(r.points[1].mean, None);
    a.drill = Some("2020".into());
    assert_eq!(a.run(&data, &f, &mut order).unwrap().0, [old]);
    a.monthly = true;
    a.drill = Some("2022-02".into());
    assert_eq!(a.run(&data, &f, &mut order).unwrap().0, [latest]);
    f.extra.mods = "NC".into();
    f.extra.policy = ModPolicy::Exact;
    f.extra.misses = "1".into();
    f.extra.from = "2020-01-02".into();
    f.extra.to = "2020-01-02".into();
    f.extra.best = true;
    f.ascending = true;
    assert_eq!(order.matching(&data, &f).unwrap(), [old]);
    f.extra.cleared = Cleared::Same;
    assert!(order.matching(&data, &f).unwrap().is_empty());
    f.extra.from = "2020-02-30".into();
    assert!(order.matching(&data, &f).is_err());
}

#[test]
fn browse_progression_drill_compare_attempts_and_cards() {
    let dir = history();
    let mut h = harness(&dir.path().join("library.sqlite"), [1250., 840.], 1.);
    h.get_by_label("Progression").click();
    settle(&mut h);
    h.get_by_label("2022").scroll_to_me();
    settle(&mut h);
    h.get_by_label("2022").click();
    settle(&mut h);
    assert_eq!(h.state().results.as_ref().unwrap().rows.len(), 1);
    h.get_by_label("Back to progression").click();
    settle(&mut h);
    h.get_by_label("Month").click();
    settle(&mut h);
    assert_eq!(h.state().results.as_ref().unwrap().report.points.len(), 26);
    h.get_by_label("Compare players").click();
    settle(&mut h);
    h.get_by_label("Second player").click();
    h.run();
    h.get_by_label("Guest").click();
    settle(&mut h);
    assert_eq!(
        h.state().results.as_ref().unwrap().report.comparison.shared,
        1
    );
    h.get_by_label("Include unmatched").click();
    settle(&mut h);
    assert_eq!(
        h.state()
            .results
            .as_ref()
            .unwrap()
            .report
            .comparison
            .pairs
            .len(),
        5
    );
    h.get_by_label("Explore scores").click();
    settle(&mut h);
    h.key_press(Key::ArrowDown);
    settle(&mut h);
    h.get_by_label("Attempts, replay & more").click();
    settle(&mut h);
    h.get_by_label("Best PP").click();
    settle(&mut h);
    h.get_by_label_contains("Selected play vs 2020-01-02");
    h.get_by_label_contains("191.00 pp").click();
    settle(&mut h);
    h.get_by_label_contains("+54.00 pp");
    h.key_press(Key::Escape);
    settle(&mut h);
    h.get_by_label("Cards").click();
    settle(&mut h);
    assert!(h.state().prefs.cards);
    h.get_by_label_contains("Sunrise").click();
    settle(&mut h);
    h.get_by_label("Check local replay");
    h.key_press(Key::Escape);
    settle(&mut h);
    h.get_by_label("Library & settings").click();
    settle(&mut h);
    h.get_by_label("Paper").click();
    settle(&mut h);
    assert_eq!(h.state().prefs.theme, 6);
    h.get_by_label("Retry list").click();
    settle(&mut h);
    h.get_by_label("Suggested retries");
}

#[test]
fn preferences_reopen_with_saved_identity_and_bounds() {
    use crate::preferences::{Preferences, Search};
    let dir = sample();
    let path = dir.path().join("settings.json");
    let mut prefs = Preferences::open(&path).unwrap();
    let mut data = Catalog::open(&dir.path().join("library.sqlite")).unwrap();
    let mut f = Filter {
        account: Some(1),
        ..Default::default()
    };
    f.stars.max = "6.1".into();
    prefs
        .saved
        .insert("My stars".into(), Search::capture(&f, &data));
    prefs.cards = true;
    prefs.theme = 6;
    prefs.save().unwrap();
    let restored = Preferences::open(&path).unwrap();
    data.players.swap(0, 1);
    let filter = restored.saved["My stars"].apply(&data).unwrap();
    assert_eq!(filter.account, Some(0));
    assert_eq!(filter.stars.max, "6.1");
    assert!(restored.cards);
    assert_eq!(restored.theme, 6);
    data.players.remove(0);
    assert!(restored.saved["My stars"].apply(&data).is_err());
}

#[test]
#[ignore = "compares projections on an isolated backup of SCORE_EXPLORER_PREVIEW_DB"]
fn compare_native_and_desktop_catalogs() {
    use rusqlite::{Connection, MAIN_DB, OpenFlags};
    let source = std::env::var_os("SCORE_EXPLORER_PREVIEW_DB").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("copy.sqlite");
    Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .unwrap()
        .backup(MAIN_DB, &db, None)
        .unwrap();
    let expected = Catalog::from_library(score_explorer::library::load(&db).unwrap());
    let actual = Catalog::open(&db).unwrap();
    assert!(
        expected == actual,
        "Compact projection differs from the full desktop library"
    );
    println!(
        "Identical catalogs for {} scores, {} players, {} distinct maps.",
        actual.plays.len(),
        actual.players.len(),
        actual.songs.len()
    );
}

#[test]
fn launch_view_switches_do_not_become_database_paths() {
    let parse = |args: &[&str]| crate::launch_args(args.iter().map(std::ffi::OsString::from));
    assert_eq!(parse(&["--cards"]), (None, false, Some(true)));
    assert_eq!(
        parse(&["--retry-list", "test.sqlite", "--table"]),
        (Some("test.sqlite".into()), true, Some(false))
    );
    assert_eq!(
        parse(&["--table", "--cards", "test.sqlite"]),
        (Some("test.sqlite".into()), false, Some(true))
    );
}

#[test]
fn settings_show_saved_import_notices_and_empty_names_have_a_label() {
    let dir = sample();
    let path = dir.path().join("library.sqlite");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        r#"UPDATE scores SET data=json_set(data, '$.player', ' ') WHERE id='b';
    INSERT OR REPLACE INTO metadata VALUES('warnings','["Missing Songs folder"]');"#,
    )
    .unwrap();
    let mut h = harness(&path, [1000., 660.], 1.);
    let catalog = &h.state().results.as_ref().unwrap().data;
    let player = catalog.account_for("name:").unwrap();
    assert_eq!(catalog.players[player].name, "Unknown player");
    h.get_by_label("Library & settings").click();
    settle(&mut h);
    h.get_by_label("Missing Songs folder");
    h.get_by_label_contains("Check for egui updates");
    h.get_by_label("Reload library").click();
    settle(&mut h);
    h.get_by_label("Missing Songs folder");
}

#[test]
fn all_nine_appearance_choices_change_the_palette_and_survive_reopening() {
    use crate::preferences::Preferences;
    let dir = sample();
    let settings = dir.path().join("settings.json");
    let open = || {
        let prefs = Preferences::open(&settings).unwrap();
        let state = Explorer::start(
            dir.path().join("library.sqlite"),
            &egui::Context::default(),
            prefs,
            true,
            false,
        );
        harness_with_state(state, [1000., 660.], 1.)
    };
    let mut h = open();
    for (index, name, background, light) in [
        (1, "Explorer Dark", [16, 17, 21], false),
        (2, "Explorer Light", [247, 247, 250], true),
        (3, "Serika Dark", [50, 52, 55], false),
        (4, "Nord", [36, 41, 51], false),
        (5, "Catppuccin", [30, 30, 46], false),
        (6, "Paper", [238, 238, 238], true),
        (7, "osu! Web Dark", [28, 23, 25], false),
        (8, "Discord Dark", [49, 51, 56], false),
        (0, "Bento", [45, 57, 77], false),
    ] {
        h.get_by_role_and_label(egui::Role::Button, "Library & settings")
            .click();
        settle(&mut h);
        h.get_by_label(name).click();
        settle(&mut h);
        let active = h.ctx.global_style();
        let [r, g, b] = background;
        assert_eq!(
            active.visuals.panel_fill,
            egui::Color32::from_rgb(r, g, b),
            "{name}"
        );
        assert_eq!(active.visuals.dark_mode, !light, "{name}");
        drop(h);
        h = open();
        assert_eq!(h.state().prefs.theme, index, "{name}");
        assert_eq!(
            h.ctx.global_style().visuals.panel_fill,
            active.visuals.panel_fill,
            "{name}"
        );
    }
    h.get_by_label("Dark").click();
    settle(&mut h);
    assert_eq!(h.state().prefs.theme, 1);
    h.get_by_label("Light").click();
    settle(&mut h);
    assert!(!h.ctx.global_style().visuals.dark_mode);
    drop(h);
    let mut h = open();
    assert_eq!(h.state().prefs.theme, 2);
    h.get_by_label("Dark").click();
    settle(&mut h);
    assert!(h.ctx.global_style().visuals.dark_mode);
    drop(h);
    assert_eq!(open().state().prefs.theme, 1);
}
