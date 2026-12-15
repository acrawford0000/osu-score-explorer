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

fn sample() -> tempfile::TempDir {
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
    let mut h = Harness::builder()
        .with_context_setup(|ctx| {
            ui::style(ctx);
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

fn settle(h: &mut Browser) {
    let deadline = Instant::now() + Duration::from_secs(45);
    h.step();
    while h.state().pending {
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
