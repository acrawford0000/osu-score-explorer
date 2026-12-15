use super::*;
use crate::{
    downloads::tests::{fixture, map, score},
    library,
};
#[test]
fn calculator_switch_preserves_original_results_and_rejects_stale_inputs() {
    let (root, songs, path) = fixture("calculators");
    let mut c = library::db(&path).unwrap();
    let text = String::from_utf8(map("Engine fixture")).unwrap();
    let header = text.split("[HitObjects]").next().unwrap();
    let objects = (0..100)
        .map(|i| {
            format!(
                "{},{},{},1,0,0:0:0:0:",
                64 + (i % 5) * 90,
                64 + (i % 3) * 90,
                1000 + i * 150
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = format!("{header}[HitObjects]\n{objects}\n").into_bytes();
    let hash = format!("{:x}", md5::compute(&bytes));
    score(&c, "fixture", &hash, "Player");
    c.execute(
        "UPDATE scores SET data=json_set(data,'$.n300',99,'$.combo',90,'$.rawScore',320000)",
        [],
    )
    .unwrap();
    c.execute("UPDATE scores SET data=json_set(data,'$.pp',999,'$.fcPp',1000,'$.stars',9,'$.calculationVersion',?1)",[library::ENGINE]).unwrap();
    let raw: String = c
        .query_row("SELECT data FROM scores", [], |r| r.get(0))
        .unwrap();
    let s: Score = serde_json::from_str(&raw).unwrap();
    cache(&c, &s, &mut Map::new(&bytes).unwrap()).unwrap();
    assert_eq!(
        c.query_row::<String, _, _>("SELECT data FROM scores", [], |r| r.get(0))
            .unwrap(),
        raw
    );
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','lazer')",
        [],
    )
    .unwrap();
    let l = library::load(&path).unwrap();
    assert!(l.scores[0].pp.is_some(), "{}", l.scores[0].status);
    assert_ne!(l.scores[0].pp, Some(999.0));
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','rosu')",
        [],
    )
    .unwrap();
    assert_eq!(library::load(&path).unwrap().scores[0].pp, Some(999.0));
    c.execute("UPDATE scores SET data=json_set(data,'$.rawScore',321)", [])
        .unwrap();
    c.execute(
        "INSERT OR REPLACE INTO metadata VALUES('calculator','lazer')",
        [],
    )
    .unwrap();
    assert!(library::load(&path).unwrap().scores[0].pp.is_none());
    let file = songs.join("map.osu");
    std::fs::write(&file, &bytes).unwrap();
    crate::recovery::installed(&mut c, &songs, &[file]).unwrap();
    assert!(library::load(&path).unwrap().scores[0].pp.is_some());
    drop(c);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "manual release-mode queue benchmark"]
fn benchmark_status_queue() {
    let mut timings = Vec::new();
    for _ in 0..5 {
        let ctl = Controller::default();
        let template = crate::replays::tests::score("stable");
        ctl.state.lock().unwrap().updates = (0..60_000)
            .map(|i| {
                let mut s = template.clone();
                s.id = i.to_string();
                s
            })
            .collect();
        let start = std::time::Instant::now();
        let mut count = 0;
        let mut checksum = 0usize;
        loop {
            let result = std::hint::black_box(ctl.status());
            if result.updates.is_empty() {
                break;
            }
            for s in result.updates {
                count += 1;
                checksum += s.id.parse::<usize>().unwrap();
            }
        }
        timings.push(start.elapsed().as_micros());
        assert_eq!(count, 60_000);
        assert_eq!(checksum, 1_799_970_000);
    }
    timings.sort();
    println!(
        "60000 updates, five runs (microseconds): {timings:?}; median {}",
        timings[2]
    );
}

#[test]
fn progress_batches_are_bounded_ordered_and_keep_the_wire_contract() {
    for size in [0, 1, 1000, 1001, 60000] {
        let ctl = Controller::default();
        let template = crate::replays::tests::score("stable");
        {
            let mut state = ctl.state.lock().unwrap();
            state.status.total = size;
            state.status.processed = size;
            state.status.calculated = size;
            state.status.message = "complete".into();
            state.updates.extend((0..size).map(|i| {
                let mut s = template.clone();
                s.id = i.to_string();
                s
            }));
        }
        let mut ids = Vec::new();
        loop {
            let batch = ctl.status();
            assert!(batch.updates.len() <= 1000);
            assert_eq!(batch.total, size);
            assert_eq!(batch.processed, size);
            assert_eq!(batch.calculated, size);
            assert_eq!(batch.message, "complete");
            let json = serde_json::to_value(&batch).unwrap();
            assert!(json["updates"].is_array());
            assert_eq!(json.as_object().unwrap().len(), 10);
            assert!(json["phase"].is_string());
            assert!(json["workers"].is_number());
            assert!(json["difficultyCalculations"].is_number());
            if batch.updates.is_empty() {
                break;
            }
            ids.extend(
                batch
                    .updates
                    .into_iter()
                    .map(|s| s.id.parse::<usize>().unwrap()),
            );
        }
        assert_eq!(ids, (0..size).collect::<Vec<_>>());
        assert_eq!(ctl.state.lock().unwrap().updates.capacity(), 0);
    }
}
#[test]
fn newly_produced_updates_follow_the_existing_backlog() {
    let ctl = Controller::default();
    let template = crate::replays::tests::score("stable");
    ctl.state.lock().unwrap().updates.extend((0..1001).map(|i| {
        let mut s = template.clone();
        s.id = i.to_string();
        s
    }));
    assert_eq!(ctl.status().updates.len(), 1000);
    let mut next = template;
    next.id = "1001".into();
    ctl.state.lock().unwrap().updates.push_back(next);
    assert_eq!(
        ctl.status()
            .updates
            .into_iter()
            .map(|s| s.id)
            .collect::<Vec<_>>(),
        vec!["1000", "1001"]
    );
    assert!(ctl.status().updates.is_empty());
}

struct TempFixture(PathBuf);

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wait_until_idle(ctl: &Controller) -> (Status, Vec<Score>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut updates = Vec::new();
    loop {
        let mut status = ctl.status();
        updates.append(&mut status.updates);
        if !status.running {
            // Drain any remaining progress published between status snapshots.
            loop {
                let mut more = ctl.status().updates;
                if more.is_empty() {
                    break;
                }
                updates.append(&mut more);
            }
            return (status, updates);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "calculation did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn paused_and_cancelled_work_stay_held_after_reopen_and_resume_uses_committed_cache() {
    let (root, songs, path) = fixture("calculators-pause");
    let _cleanup = TempFixture(root);
    let mut c = library::db(&path).unwrap();
    let bytes = map("Queued fixture");
    let hash = format!("{:x}", md5::compute(&bytes));
    let map_file = songs.join("map.osu");
    std::fs::write(&map_file, &bytes).unwrap();
    crate::recovery::installed(&mut c, &songs, &[map_file]).unwrap();
    for id in ["s1", "s2", "s3"] {
        score(&c, id, &hash, "Player");
    }
    assert_eq!(
        c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0,
    );
    let ctl = Arc::new(Controller::default());
    ctl.control(path.clone(), Action::Pause).unwrap();
    let reopened = Arc::new(Controller::default());
    reopened.start(path.clone());
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Paused);
    assert!(updates.is_empty());

    reopened.control(path.clone(), Action::Resume).unwrap();
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Finished);
    assert_eq!(status.processed, 3);
    assert_eq!(status.difficulty_calculations, 1);
    assert_eq!(updates.len(), 3);
    assert_eq!(
        c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        3,
    );

    score(&c, "new", &hash, "Player");
    reopened.control(path.clone(), Action::Cancel).unwrap();
    reopened.start(path.clone());
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Cancelled);
    assert!(updates.is_empty());

    reopened.control(path, Action::Resume).unwrap();
    let (status, updates) = wait_until_idle(&reopened);
    assert_eq!(status.phase, Phase::Finished);
    assert_eq!(status.processed, 1);
    assert_eq!(
        updates.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["new"]
    );
    assert_eq!(
        c.query_row("SELECT count(*) FROM calculator_results", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        4,
    );
}

#[test]
fn repeated_attempts_share_difficulty_but_gameplay_and_custom_rates_do_not() {
    let bytes = map("Difficulty keys");
    let mut map = Map::new(&bytes).unwrap();
    let mut score = crate::replays::tests::score("stable");
    score.mode = 0;
    let _first = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 1);
    score.raw_score += 1;
    let _repeat = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 1);
    score.mods_json = "[{\"acronym\":\"DT\",\"settings\":{\"speed_change\":1.2}}]".into();
    let _slower = map.calculate(&score, None, None);
    score.mods_json = "[{\"acronym\":\"DT\",\"settings\":{\"speed_change\":1.4}}]".into();
    let _faster = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 3);
    score.gameplay_lazer = true;
    let _native = map.calculate(&score, None, None);
    assert_eq!(map.diffs.len(), 4);
}

#[test]
fn stopping_before_import_waits_for_pending_writes_and_clears_restart() {
    let ctl = Controller::default();
    {
        let mut state = lock(&ctl.state);
        Controller::prepare(&mut state, &ctl.interrupted);
        state.restart = true;
    }
    std::thread::scope(|scope| {
        let waiter = scope.spawn(|| ctl.stop_and_wait());
        while !ctl.interrupted.load(Ordering::Relaxed) {
            std::thread::yield_now();
        }
        {
            let mut state = lock(&ctl.state);
            assert!(!state.restart);
            assert!(!waiter.is_finished());
            Controller::finish(&mut state, Ok(()));
            ctl.idle.notify_all();
        }
        waiter.join().unwrap();
    });
    assert!(!ctl.status().running);
}

#[test]
fn native_and_legacy_cache_fingerprints_stay_compatible() {
    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch(
        "CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT NOT NULL);
         INSERT INTO metadata VALUES('lazer-input:lazer:one','[1,2,3]');",
    )
    .unwrap();
    let stats = native_inputs(&c).unwrap();
    assert_eq!(stats["lazer:one"], "[1,2,3]");
    let s = crate::replays::tests::score("lazer");
    for extra in [None, Some(stats["lazer:one"].as_str())] {
        let previous = serde_json::json!([
            s.map_hash,
            s.mode,
            s.mods,
            s.mods_json,
            s.gameplay_lazer,
            s.raw_score,
            s.combo,
            s.n300,
            s.n100,
            s.n50,
            s.n_geki,
            s.n_katu,
            s.misses,
            extra
        ])
        .to_string();
        assert_eq!(
            input(&s, extra).unwrap(),
            format!("{:x}", md5::compute(previous))
        );
    }
}

#[test]
fn sorted_projection_streams_past_orphans_gaps_stale_and_custom_inputs() {
    let c = Connection::open_in_memory().unwrap();
    schema(&c).unwrap();
    c.execute_batch(
        "CREATE TABLE metadata(key TEXT PRIMARY KEY, data TEXT NOT NULL);
        INSERT INTO metadata VALUES ('calculator','lazer'),('lazer-input:d','[1,2,3]');",
    )
    .unwrap();
    let mut scores = ["a", "b", "d", "e", "g"].map(|id| {
        let mut score = crate::replays::tests::score("lazer");
        score.id = id.into();
        score
    });
    for (id, key) in [
        ("f", "orphan".into()),
        ("b", input(&scores[1], None).unwrap()),
        ("0", "orphan".into()),
        ("d", input(&scores[2], Some("[1,2,3]")).unwrap()),
        ("e", "stale".into()),
    ] {
        let data = serde_json::to_string(&Cached {
            result: None,
            status: format!("cached {id}"),
        })
        .unwrap();
        c.execute(
            "INSERT INTO calculator_results VALUES(?1,?2,?3,?4)",
            params![id, ENGINE, key, data],
        )
        .unwrap();
    }
    project_in_id_order::<false>(&c, &mut scores).unwrap();
    assert_eq!(scores[1].status, "cached b");
    assert_eq!(scores[2].status, "cached d");
    for i in [0, 3, 4] {
        assert!(scores[i].status.contains("pending"));
    }
}
