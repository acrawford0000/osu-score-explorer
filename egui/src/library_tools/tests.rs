use super::*;
use egui_kittest::{Harness, kittest::Queryable};

struct Sandbox {
    app: LibraryTools,
    path: PathBuf,
}

fn settle(h: &mut Harness<'_, Sandbox>) {
    let expires = Instant::now() + Duration::from_secs(15);
    h.step();
    while h.state().app.busy() {
        assert!(Instant::now() < expires, "library tools did not settle");
        thread::sleep(Duration::from_millis(4));
        h.step();
    }
    h.run();
    assert!(h.state().app.error.is_none(), "{:?}", h.state().app.error);
}

fn enter(h: &mut Harness<'_, Sandbox>, field: &str, value: &str) {
    h.get_by_label(field).click();
    h.run();
    h.get_by_label(field).type_text(value);
    settle(h);
}

#[test]
fn native_settings_saves_a_source_rescans_and_undoes_a_link() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("preview.sqlite");
    let stable = directory.path().join("game");
    std::fs::create_dir_all(stable.join("Songs")).unwrap();
    let bytes = [20200101_i32.to_le_bytes(), 0_i32.to_le_bytes()].concat();
    std::fs::write(stable.join("scores.db"), &bytes).unwrap();
    storage::create(&path, None).unwrap();
    let tools = LibraryTools {
        writer: Some(Arc::new(storage::lock_writer(&path).unwrap())),
        ..Default::default()
    };
    let mut h = Harness::builder().with_size([1180., 1120.]).build_ui_state(
        |ui, sandbox: &mut Sandbox| {
            sandbox.app.poll(ui.ctx());
            let _ = sandbox.app.show(ui, &sandbox.path, true);
        },
        Sandbox {
            app: tools,
            path: path.clone(),
        },
    );

    settle(&mut h);
    h.get_by_label("Add stable folder").click();
    settle(&mut h);
    enter(&mut h, "Game folder path", &stable.display().to_string());
    h.get_by_label("Save folders").click();
    settle(&mut h);
    assert_eq!(storage::Settings::read(&path).unwrap().sources.len(), 1);
    h.get_by_label("Rescan all").click();
    settle(&mut h);
    assert!(
        h.state()
            .app
            .note
            .as_deref()
            .unwrap()
            .starts_with("Finished checking 1 folder")
    );
    assert_eq!(std::fs::read(stable.join("scores.db")).unwrap(), bytes);

    enter(&mut h, "osu! account ID", "https://osu.ppy.sh/users/42/osu");
    enter(&mut h, "Current username", "Current Player");
    enter(&mut h, "Previous usernames", "Earlier Player");
    h.get_by_label("Save account link").click();
    settle(&mut h);
    let accounts = storage::Settings::read(&path).unwrap().accounts;
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].id, 42);
    assert_eq!(accounts[0].aliases, ["Earlier Player"]);

    h.get_by_label("Undo link change").click();
    settle(&mut h);
    assert!(storage::Settings::read(&path).unwrap().accounts.is_empty());

    let songs = stable.join("Songs");
    enter(&mut h, "Recovery destination", &songs.display().to_string());
    h.get_by_label("Use these settings after each import")
        .click();
    settle(&mut h);
    assert_eq!(
        storage::Settings::read(&path)
            .unwrap()
            .auto_recovery
            .unwrap()
            .songs,
        songs.display().to_string()
    );
    // A shortcut checks new scores but must skip automatic downloads.
    let ctx = egui::Context::default();
    assert!(h.state_mut().app.startup(&path, true, &ctx));
    settle(&mut h);
    assert!(
        h.state()
            .app
            .note
            .as_deref()
            .unwrap()
            .starts_with("Finished checking 1 folder")
    );
    assert_eq!(
        sources::value(&db_for_inspection(&path).unwrap(), "download_songs"),
        None
    );
    h.get_by_label("Turn off automatic recovery").click();
    settle(&mut h);
    assert!(
        storage::Settings::read(&path)
            .unwrap()
            .auto_recovery
            .is_none()
    );
}
