use std::path::PathBuf;

use eframe::egui::{self, Key};
use egui_kittest::{Harness, kittest::Queryable};
use rusqlite::params;
use serde_json::{Value, json};

use super::*;

const NOW: &str = "2026-12-14T00:00:00Z";
const RECENT: &str = "2026-11-20T00:00:00Z";
const OLD: &str = "2020-01-01T00:00:00Z";

fn score(id: impl AsRef<str>, stars: f64, overrides: Value) -> Value {
    let id = id.as_ref();
    let mut score = json!({
        "id":id, "mapHash":id, "player":"Player", "playerId":100, "date":RECENT,
        "title":id, "artist":"Artists", "difficulty":"Hard", "mapper":"Mapper",
        "mode":0, "source":"stable", "mods":0, "combo":405,"maxCombo":405,
        "pp":100, "fcPp":100, "accuracy":98.5, "n300":400, "n100":5, "n50":0,
        "rawScore":8100, "misses":0, "status":"Ready", "fc":true, "ss":false,
        "stars":stars, "hasArtwork":false, "calculationVersion":score_explorer::library::ENGINE
    });
    if let (Some(target), Some(overrides)) = (score.as_object_mut(), overrides.as_object()) {
        target.extend(overrides.clone());
    }
    score
}

fn choke(id: &str, stars: f64, overrides: Value) -> Value {
    let mut row = score(
        id,
        stars,
        json!({"date":OLD, "fc":false, "misses":1, "combo":370, "fcPp":119}),
    );
    row.as_object_mut()
        .unwrap()
        .extend(overrides.as_object().unwrap().clone());
    row
}

fn catalog(rows: &[Value]) -> Arc<Catalog> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("library.sqlite");
    let db = score_explorer::library::db_for_inspection(&file).unwrap();
    db.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','stable')",
        [],
    )
    .unwrap();
    for row in rows {
        db.execute(
            "INSERT INTO scores(id,data) VALUES(?1,?2)",
            params![row["id"].as_str().unwrap(), row.to_string()],
        )
        .unwrap();
    }
    drop(db);
    Arc::new(Catalog::open(&file).unwrap())
}

fn player(data: &Catalog) -> usize {
    data.players.iter().position(|p| p.key == "id:100").unwrap()
}

fn run(data: &Catalog, options: &Preferences) -> Report {
    algorithm::report(
        data,
        player(data),
        0,
        options,
        algorithm::timestamp(NOW).unwrap(),
    )
}

fn ids<'a>(data: &'a Catalog, report: &Report) -> Vec<&'a str> {
    report
        .suggestions
        .iter()
        .map(|s| data.plays[s.index].id.as_ref())
        .collect()
}

#[test]
#[ignore = "requires SCORE_EXPLORER_PREVIEW_DB"]
fn compare_saved_retries() {
    let path = PathBuf::from(std::env::var_os("SCORE_EXPLORER_PREVIEW_DB").unwrap());
    let data = Catalog::open(&path).unwrap();
    let account = data.default_player.expect("saved default player");
    let now = std::env::var("SCORE_EXPLORER_RETRY_DATE")
        .unwrap_or_else(|_| chrono::Utc::now().to_rfc3339());
    let start = std::time::Instant::now();
    let report = algorithm::report(
        &data,
        account,
        0,
        &Preferences::default(),
        algorithm::timestamp(&now).unwrap(),
    );
    println!(
        "Ranked {} scores in {:?}",
        data.plays.len(),
        start.elapsed()
    );
    let bands = report
        .bands
        .iter()
        .map(|b| json!([b.label, b.maps, b.comfortable, b.ceiling]))
        .collect::<Vec<_>>();
    let rows = report
        .suggestions
        .iter()
        .map(|row| {
            let score = &data.plays[row.index];
            json!([
                score.id.as_ref(),
                row.attempts,
                row.ceiling,
                row.manual,
                score.pp,
                score.fc_pp
            ])
        })
        .collect::<Vec<_>>();
    println!("RETRY_RESULT {}", json!({"bands":bands,"suggestions":rows}));
}

#[test]
fn caps_outliers_using_distinct_maps_and_recent_form() {
    let mut rows: Vec<_> = [4.1, 4.2, 4.3, 4.4, 4.5, 8.5]
        .into_iter()
        .enumerate()
        .map(|(i, stars)| score(format!("recent-{i}"), stars, json!({})))
        .collect();
    rows.extend((0..80).map(|i| score(format!("farm-{i}"), 8.5, json!({"mapHash":"recent-5"}))));
    rows.extend([
        choke("comfortable", 4.3, json!({})),
        choke("former-peak", 7.0, json!({})),
        choke(
            "missing-map",
            4.1,
            json!({"status":"Cached calculation; local map missing"}),
        ),
    ]);
    let data = catalog(&rows);
    let report = run(&data, &Preferences::default());
    assert_eq!(ids(&data, &report), ["comfortable"]);
    assert_eq!(report.bands[0].maps, 6);
    assert_eq!(report.bands[0].comfortable, Some(4.4));
    assert_eq!(report.bands[0].ceiling, Some(4.55));

    rows.extend((0..30).map(|i| {
        score(
            format!("season-{i}"),
            6.4,
            json!({"date":"2026-10-01T00:00:00Z"}),
        )
    }));
    rows.push(choke("easy-favorite", 4.5, json!({})));
    let data = catalog(&rows);
    let report = run(&data, &Preferences::default());
    assert_eq!(report.bands[0].maps, 36);
    assert_eq!(report.bands[0].ceiling, Some(4.55));
    assert_eq!(ids(&data, &report).len(), 2);
}

#[test]
fn respects_rate_groups_rough_runs_and_new_close_results() {
    let favorite = choke("favorite", 4.0, json!({}));
    let rough = |id| {
        choke(
            id,
            4.0,
            json!({"mapHash":"favorite","date":RECENT,"misses":14,"accuracy":85}),
        )
    };
    let custom = choke(
        "custom",
        4.5,
        json!({"mods":64,"modsJson":"[{\"acronym\":\"DT\",\"settings\":{\"speed_change\":1.2}}]"}),
    );
    let stock = choke("stock", 4.8, json!({"mods":64}));
    let options = Preferences {
        max_stars: Some(4.7),
        ..Default::default()
    };
    let data = catalog(&[
        favorite.clone(),
        rough("rough-a"),
        rough("rough-b"),
        custom.clone(),
        stock.clone(),
    ]);
    let report = run(&data, &options);
    assert_eq!(ids(&data, &report), ["custom"]);
    assert!(report.suggestions[0].manual);
    let mut result = vec![
        favorite,
        rough("rough-a"),
        rough("rough-b"),
        custom,
        stock,
        choke(
            "improved",
            4.0,
            json!({"mapHash":"favorite","date":"2026-12-10T00:00:00Z"}),
        ),
    ];
    result.extend((0..6).map(|i| score(format!("baseline-{i}"), 4.8, json!({}))));
    let data = catalog(&result);
    let report = run(&data, &Preferences::default());
    assert_eq!(ids(&data, &report), ["improved"]);
    assert_eq!(report.suggestions[0].attempts, 2);
    assert_eq!(
        report.bands.iter().filter(|b| b.ceiling.is_some()).count(),
        1
    );
    assert!(
        report
            .bands
            .iter()
            .any(|b| b.label == "1.2× speed" && b.ceiling.is_none())
    );
}

#[test]
fn completion_uses_exact_gameplay_and_mods_and_updates_pinned_goals() {
    let rows = [
        choke("target", 4.0, json!({})),
        score("cleared-hd", 4.0, json!({"mapHash":"target","mods":8})),
        score(
            "cleared-lazer",
            4.0,
            json!({"mapHash":"target","gameplayLazer":true}),
        ),
    ];
    let data = catalog(&rows);
    let options = Preferences {
        max_stars: Some(4.7),
        ..Default::default()
    };
    assert_eq!(ids(&data, &run(&data, &options)), ["target"]);
    let mut any = Preferences {
        any_mods: true,
        ..options.clone()
    };
    assert!(ids(&data, &run(&data, &any)).is_empty());
    let index = data
        .plays
        .iter()
        .position(|p| p.id.as_ref() == "target")
        .unwrap();
    let pin = Pin::of(&data, index);
    any.pins.push(pin.clone());
    let report = run(&data, &any);
    assert_eq!(report.pins[&pin.goal].target, Some(index));
    assert!(report.pins[&pin.goal].fc.is_some());
    any.any_mods = false;
    assert!(run(&data, &any).pins[&pin.goal].fc.is_none());
}

#[test]
fn pins_store_notes_atomically_and_follow_the_original_score_on_relink() {
    let original = catalog(&[choke("target", 4.0, json!({}))]);
    let next = catalog(&[choke(
        "target",
        4.0,
        json!({"player":"Renamed","playerId":200}),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("retry-tools").join("retries.json");
    let mut ui = Retries::load(path.clone());
    assert!(!path.is_file());
    ui.add(&original, 0);
    ui.lists.get_mut("0/id:100").unwrap().pins[0].note = "Practice the ending".into();
    ui.save();
    assert!(ui.save_message.is_none());
    let mut restored = Retries::load(path.clone());
    restored.reassign(&next);
    assert!(restored.lists["0/id:100"].pins.is_empty());
    assert_eq!(
        restored.lists["0/id:200"].pins[0].note,
        "Practice the ending"
    );
    assert_eq!(Retries::load(path).lists["0/id:200"].pins.len(), 1);
}

fn render_retry(data: &Arc<Catalog>) -> Harness<'_, Retries> {
    Harness::builder()
        .with_size([880., 760.])
        .with_context_setup(|ctx| {
            ctx.add_font_provider(Arc::new(
                egui_system_font_provider::SystemFontProvider::new(),
            ));
        })
        .build_ui_state(
            |ui, state: &mut Retries| {
                state.show(ui, data, Some(player(data)), Some(0), true);
            },
            Retries::default(),
        )
}

fn await_report(harness: &mut Harness<'_, Retries>) {
    let start = std::time::Instant::now();
    harness.step();
    harness.step();
    while harness.state().report.is_none() || harness.state().pending.is_some() {
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
        std::thread::yield_now();
        harness.step();
    }
    harness.run();
}

#[test]
fn user_can_set_a_cap_pin_and_undo_removal_without_a_window() {
    let data = catalog(&[choke("favorite", 4.0, json!({}))]);
    let mut h = render_retry(&data);
    await_report(&mut h);
    h.get_by_label_contains("Recent scores cover too few comparable maps");
    h.get_by_role(egui::Role::TextInput).click();
    h.run();
    h.get_by_role(egui::Role::TextInput).type_text("4.5");
    await_report(&mut h);
    h.get_by_label("Original play 100.0 pp · FC estimate 119.0 pp (+19.0 pp)");
    h.get_by_label("Add").click();
    await_report(&mut h);
    h.get_by_label("My retry list (1)");
    h.get_by_label("Mark done").click();
    await_report(&mut h);
    h.get_by_label("Marked done");
    h.get_by_label("Remove").click();
    await_report(&mut h);
    h.get_by_label("My retry list (0)");
    h.get_by_label("Undo").click();
    await_report(&mut h);
    h.get_by_label("My retry list (1)");
    h.get_by_label("Marked done");
    h.key_press(Key::Escape);
}
