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
            assert_eq!(json.as_object().unwrap().len(), 7);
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
