use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{DateTime, NaiveDate};
use serde_json::Value;

use crate::catalog::{Catalog, Play, Rules};

use super::{Attempt, Goal, Preferences};

const DAY: i64 = 86_400_000;
const MIN_MAPS: usize = 6;
const MAX_SUGGESTIONS: usize = 5;

pub(super) fn timestamp(date: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(date)
        .map(|d| d.timestamp_millis())
        .or_else(|_| {
            NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|d| {
                d.and_hms_opt(0, 0, 0)
                    .unwrap_or_default()
                    .and_utc()
                    .timestamp_millis()
            })
        })
        .ok()
}

#[derive(PartialEq, Eq, Hash)]
struct Family {
    speed: u64,
    differences: BTreeSet<String>,
    settings: String,
}

impl Family {
    fn of(rules: &Rules, mode: u8) -> Self {
        let bits = rules.bits;
        let mut speed: f64 = if bits & (64 | 512) != 0 {
            1.5
        } else if bits & 256 != 0 {
            0.75
        } else {
            1.0
        };
        let mut differences = BTreeSet::new();
        for (bit, name) in [(2, "EZ"), (16, "HR"), (1024, "FL")] {
            if bits & bit != 0 {
                differences.insert(name.to_owned());
            }
        }
        if mode == 3 {
            for (keys, bit) in [25, 26, 28, 27, 15, 16, 17, 18, 19, 24]
                .into_iter()
                .enumerate()
            {
                if bits & (1 << bit) != 0 {
                    differences.insert(if keys == 0 {
                        "Co-op".to_owned()
                    } else {
                        format!("{keys}K")
                    });
                }
            }
        }
        let mut extras = Vec::new();
        let mut settings = String::new();
        if !rules.json.is_empty() {
            match serde_json::from_str::<Value>(&rules.json) {
                Ok(Value::Array(mods)) => {
                    for m in &mods {
                        let Some(acronym) = m["acronym"].as_str() else {
                            continue;
                        };
                        let settings = &m["settings"];
                        match acronym {
                            "DT" | "NC" | "HT" | "DC" => {
                                speed = settings["speed_change"].as_f64().unwrap_or(
                                    if matches!(acronym, "DT" | "NC") {
                                        1.5
                                    } else {
                                        0.75
                                    },
                                );
                            }
                            "CO" => {
                                differences.insert("Co-op".to_owned());
                            }
                            "EZ" | "HR" | "FL" => {
                                differences.insert(acronym.to_owned());
                            }
                            "CL" | "HD" => {}
                            key if key.len() == 2
                                && key.as_bytes()[1] == b'K'
                                && (b'1'..=b'9').contains(&key.as_bytes()[0]) =>
                            {
                                differences.insert(key.to_owned());
                            }
                            other => {
                                let mut options: Vec<_> =
                                    settings.as_object().into_iter().flatten().collect();
                                options.sort_unstable_by(|a, b| a.0.cmp(b.0));
                                if other == "DA" || !options.is_empty() {
                                    differences.insert(other.to_owned());
                                    extras.push((
                                        other.to_owned(),
                                        serde_json::to_string(&options).unwrap_or_default(),
                                    ));
                                }
                            }
                        }
                    }
                    extras.sort_by(|a, b| a.0.cmp(&b.0));
                    if !extras.is_empty() {
                        settings = serde_json::to_string(&extras).unwrap_or_default();
                    }
                }
                Ok(_) => {}
                Err(_) => settings = rules.json.to_string(),
            }
        }
        // Float bits make rates hashable. Treat 0 and -0 the same as JavaScript.
        let speed = if speed == 0.0 { 0.0 } else { speed };
        Self {
            speed: speed.to_bits(),
            differences,
            settings,
        }
    }

    fn label(&self) -> String {
        let speed = f64::from_bits(self.speed);
        let mut label = if speed == 1.0 {
            "Normal speed".to_owned()
        } else {
            format!("{speed}× speed")
        };
        if !self.differences.is_empty() {
            let mods = self
                .differences
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" + ");
            label.push_str(" · ");
            label.push_str(&mods);
        }
        label
    }
}

type DistinctMaps<'a> = HashMap<&'a str, Vec<f64>>;

#[derive(Default)]
struct Observations<'a> {
    recent: DistinctMaps<'a>,
    current: DistinctMaps<'a>,
}

fn percentile(values: &mut [f64], fraction: f64) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    values[((values.len() - 1) as f64 * fraction) as usize]
}

fn comfort(maps: &mut DistinctMaps<'_>) -> Option<f64> {
    if maps.len() < MIN_MAPS {
        return None;
    }
    let mut medians: Vec<f64> = maps
        .values_mut()
        .map(|stars| percentile(stars, 0.5))
        .collect();
    Some(percentile(&mut medians, 0.7))
}

fn is_close(play: &Play) -> bool {
    play.accuracy.is_some_and(|acc| acc >= 90.0)
        && play.misses <= 3
        && (play.misses > 0
            || play
                .max_combo
                .is_some_and(|max| max > 0 && f64::from(play.combo) >= f64::from(max) * 0.85))
}

#[derive(Default)]
struct Recent {
    close: Option<i64>,
    last_two_rough: [Option<i64>; 2],
}

impl Recent {
    fn record(&mut self, play: &Play, date: i64, close: bool) {
        if close {
            self.close = self.close.max(Some(date));
        } else if play.accuracy.is_some_and(|acc| acc < 90.0) || play.misses > 6 {
            let [first, second] = &mut self.last_two_rough;
            let date = Some(date);
            if first.is_none_or(|d| date >= Some(d)) {
                *second = *first;
                *first = date;
            } else if date > *second {
                *second = date;
            }
        }
    }
}

pub(super) struct Band {
    pub label: String,
    pub maps: usize,
    pub comfortable: Option<f64>,
    pub ceiling: Option<f64>,
}
pub(super) struct Suggestion {
    pub index: usize,
    pub attempts: usize,
    pub ceiling: f64,
    pub manual: bool,
    rank: f64,
    latest: i64,
    first: usize,
}
pub(super) struct PinResult {
    pub target: Option<usize>,
    pub fc: Option<usize>,
}
#[derive(Default)]
pub(super) struct Report {
    pub bands: Vec<Band>,
    pub suggestions: Vec<Suggestion>,
    pub pins: HashMap<Goal, PinResult>,
}

#[derive(Clone, Copy)]
struct Row<'a> {
    index: usize,
    date: i64,
    exact: Attempt<'a>,
    family: usize,
    stars: f64,
}

pub(super) fn report(
    catalog: &Catalog,
    account: usize,
    mode: u8,
    options: &Preferences,
    now: i64,
) -> Report {
    let min_recent = now - 120 * DAY;
    let min_current = now - 30 * DAY;
    let manual = options.max_stars.filter(|n| n.is_finite() && *n > 0.0);
    let mut families = HashMap::new();
    let mut family_by_rule = HashMap::new();
    let mut observations = Vec::<Observations<'_>>::new();
    let mut recent = HashMap::<Attempt<'_>, Recent>::new();
    let mut full_combos = HashMap::<Attempt<'_>, (i64, usize)>::new();
    let mut saved = HashMap::<Attempt<'_>, (i64, usize)>::new();
    let wanted: HashSet<_> = options.pins.iter().map(|p| p.goal.borrow()).collect();
    let requested: HashSet<&str> = options.pins.iter().map(|p| p.score_id.as_str()).collect();
    let dismissed: HashSet<&str> = options.dismissed.iter().map(String::as_str).collect();
    let mut close_rows = Vec::new();

    for (index, play) in catalog.plays.iter().enumerate() {
        if play.account != account || play.mode != mode || catalog.songs[play.song].hash.is_empty()
        {
            continue;
        }
        let Some(date) = timestamp(&play.date).filter(|date| *date <= now) else {
            continue;
        };
        let exact = Attempt::of(catalog, play);
        let completion = exact.for_completion(options.any_mods);
        if play.fc {
            let top = full_combos.entry(completion).or_insert((date, index));
            if date > top.0 {
                *top = (date, index);
            }
        }
        if wanted.contains(&exact) {
            let previous = saved.entry(exact).or_insert((date, index));
            if requested.contains(&*play.id)
                || (!requested.contains(&*catalog.plays[previous.1].id) && date > previous.0)
            {
                *previous = (date, index);
            }
        }
        let Some(stars) = play.stars.filter(|stars| stars.is_finite() && *stars > 0.0) else {
            continue;
        };
        let family = *family_by_rule.entry(play.rules).or_insert_with(|| {
            *families
                .entry(Family::of(&catalog.rules[play.rules], mode))
                .or_insert_with(|| {
                    let index = observations.len();
                    observations.push(Observations::default());
                    index
                })
        });
        let known = play.status.as_ref() == "Ready"
            || (!play.stable
                && !play.lazer
                && play.status.as_ref() == "Illustrative sample values");
        if !known {
            continue;
        }
        let close = is_close(play);
        if date >= min_recent && play.accuracy.is_some_and(|a| a >= 94.0) && (close || play.fc) {
            observations[family]
                .recent
                .entry(exact.map)
                .or_default()
                .push(stars);
            if date >= min_current {
                observations[family]
                    .current
                    .entry(exact.map)
                    .or_default()
                    .push(stars);
            }
        }
        if date >= min_current {
            recent.entry(exact).or_default().record(play, date, close);
        }
        if close && !play.fc {
            close_rows.push(Row {
                index,
                date,
                exact,
                family,
                stars,
            });
        }
    }

    let mut bands: Vec<Option<Band>> = (0..observations.len()).map(|_| None).collect();
    for (family, index) in families {
        let data = &mut observations[index];
        let comfortable = comfort(&mut data.recent)
            .map(|recent| comfort(&mut data.current).map_or(recent, |current| current.min(recent)));
        bands[index] = Some(Band {
            label: family.label(),
            maps: data.recent.len(),
            comfortable,
            ceiling: comfortable.map(|limit| ((limit + 0.15) * 100.0).round() / 100.0),
        });
    }
    let bands: Vec<_> = bands.into_iter().flatten().collect();
    let auto_limit = |family| -> Option<f64> { bands.get(family).and_then(|b: &Band| b.ceiling) };
    let limit = |family| -> Option<f64> {
        match (auto_limit(family), manual) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    };

    let pinned_maps: HashSet<&str> = saved.keys().map(|key| key.map).collect();
    close_rows.retain(|row| {
        !recent
            .get(&row.exact)
            .is_some_and(|r| r.last_two_rough[1].is_some() && r.last_two_rough[1] > r.close)
            && !pinned_maps.contains(row.exact.map)
            && !dismissed.contains(row.exact.map)
            && !full_combos.contains_key(&row.exact.for_completion(options.any_mods))
            && limit(row.family).is_some_and(|ceiling| row.stars <= ceiling)
    });
    let mut repetition = HashMap::<Attempt<'_>, usize>::new();
    for row in &close_rows {
        *repetition.entry(row.exact).or_default() += 1;
    }
    let mut best = HashMap::<&str, Suggestion>::new();
    for row in close_rows {
        let Some(ceiling) = limit(row.family) else {
            continue;
        };
        let play = &catalog.plays[row.index];
        let attempts = repetition.get(&row.exact).copied().unwrap_or(1);
        let gain = play
            .gain()
            .filter(|g| g.is_finite())
            .unwrap_or_default()
            .clamp(0.0, 40.0)
            / 40.0;
        let fit = (1.0 - (ceiling - row.stars) / 1.5).max(0.0);
        let precision = ((play.accuracy.unwrap_or(90.0) - 90.0) / 10.0).max(0.0);
        let combo = play
            .max_combo
            .filter(|v| *v > 0)
            .map_or(0.0, |max| (f64::from(play.combo) / f64::from(max)).min(1.0));
        let freshness = (1.0 - (now - row.date) as f64 / (365 * DAY) as f64).max(0.0);
        let rank = attempts.min(4) as f64
            + f64::from(3 - play.misses) * 0.75
            + freshness
            + gain * 0.4
            + fit
            + precision
            + combo * 0.5;
        let mut candidate = Suggestion {
            index: row.index,
            attempts,
            ceiling,
            manual: manual.is_some_and(|cap| auto_limit(row.family).is_none_or(|auto| cap <= auto)),
            rank,
            latest: row.date,
            first: row.index,
        };
        match best.entry(row.exact.map) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(candidate);
            }
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                let old = entry.get_mut();
                let latest = old.latest.max(row.date);
                if candidate.rank > old.rank
                    || (candidate.rank == old.rank && play.id < catalog.plays[old.index].id)
                {
                    candidate.first = old.first;
                    *old = candidate;
                }
                old.latest = latest;
            }
        }
    }
    let mut suggestions: Vec<_> = best.into_values().collect();
    suggestions.sort_unstable_by(|a, b| {
        b.rank
            .total_cmp(&a.rank)
            .then_with(|| b.latest.cmp(&a.latest))
            .then_with(|| a.first.cmp(&b.first))
    });
    suggestions.truncate(MAX_SUGGESTIONS);

    let pins = options
        .pins
        .iter()
        .map(|pin| {
            let exact = pin.goal.borrow();
            let target = saved.get(&exact);
            let fc = if !options.any_mods || target.is_some() {
                full_combos
                    .get(&exact.for_completion(options.any_mods))
                    .filter(|(date, _)| {
                        timestamp(&pin.date).is_some_and(|pin_date| *date > pin_date)
                    })
                    .map(|(_, index)| *index)
            } else {
                None
            };
            (
                pin.goal.clone(),
                PinResult {
                    target: target.map(|(_, index)| *index),
                    fc,
                },
            )
        })
        .collect();
    let mut bands = bands;
    bands.sort_unstable_by(|a, b| b.maps.cmp(&a.maps).then_with(|| a.label.cmp(&b.label)));
    Report {
        bands,
        suggestions,
        pins,
    }
}
