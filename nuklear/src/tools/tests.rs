use super::*;

#[test]
fn offline_source_survives_edits_to_another_client() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("scores.sqlite");
    let db = db_for_inspection(&path).unwrap();
    let offline = sources::GameSource {
        kind: "lazer".into(),
        root: root.path().join("offline").display().to_string(),
        songs: None,
    };
    sources::save(&db, vec![offline.clone()]).unwrap();
    std::fs::write(root.path().join("scores.db"), [1, 2, 3, 4]).unwrap();
    let stable = sources::GameSource {
        kind: "stable".into(),
        root: root.path().display().to_string(),
        songs: None,
    };
    let both = vec![offline.clone(), stable.clone()];
    assert_eq!(sources::save_edits(&db, both.clone()).unwrap(), both);
    assert!(sources::save_edits(&db, vec![offline.clone(), offline]).is_err());
    assert_eq!(sources::list(&db).unwrap(), both);
    assert_eq!(
        sources::save_edits(&db, vec![stable.clone()]).unwrap(),
        [stable]
    );
}

#[test]
fn a_reader_cannot_start_a_write_task() {
    let mut reader = LibraryTools::default();
    reader.start(|| panic!("read-only worker must never run"));
    assert!(!reader.busy());
    assert!(reader.message().unwrap().contains("editable"));
}
