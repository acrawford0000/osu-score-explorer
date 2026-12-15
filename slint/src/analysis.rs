//! Derived views retain row numbers in one catalog generation.
use crate::{
    catalog::Catalog,
    query::{Filter, Order, Sort},
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Explore,
    Progression,
    Compare,
    Retry,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    pub page: Page,
    pub metric: Sort,
    pub monthly: bool,
    pub unique: bool,
    pub full: bool,
    pub drill: Option<String>,
    pub opponent: Option<usize>,
    pub unmatched: bool,
    pub search: String,
}
impl Default for Analysis {
    fn default() -> Self {
        Self {
            page: Page::Explore,
            metric: Sort::Stars,
            monthly: false,
            unique: false,
            full: false,
            drill: None,
            opponent: None,
            unmatched: false,
            search: String::new(),
        }
    }
}

pub struct Point {
    pub label: String,
    pub mean: Option<f64>,
    pub count: usize,
    pub missing: usize,
}
#[derive(Default)]
pub struct Comparison {
    pub pairs: Vec<[Option<usize>; 2]>,
    pub shared: usize,
    pub only: [usize; 2],
}
#[derive(Default)]
pub struct Report {
    pub points: Vec<Point>,
    pub comparison: Comparison,
}

fn period(s: &str, monthly: bool) -> Option<i32> {
    let year: i32 = s.get(..4)?.parse().ok()?;
    if !(1..=9999).contains(&year) {
        return None;
    }
    if !monthly {
        return Some(year);
    }
    let month: i32 = s.get(5..7)?.parse().ok()?;
    (1..=12).contains(&month).then_some(year * 12 + month - 1)
}
fn label(i: i32, monthly: bool) -> String {
    if monthly {
        format!("{:04}-{:02}", i / 12, i % 12 + 1)
    } else {
        format!("{i:04}")
    }
}

impl Analysis {
    pub fn run(
        &self,
        data: &Catalog,
        f: &Filter,
        order: &mut Order,
    ) -> Result<(Vec<usize>, Report), String> {
        let mut report = Report::default();
        if self.page == Page::Compare {
            report.comparison = self.compare(data, f);
            return Ok((vec![], report));
        }
        if self.page == Page::Retry || self.page == Page::Settings {
            return Ok((vec![], report));
        }
        let progress = self.page == Page::Progression;
        let mut rows = if progress && self.full {
            order.matching(
                data,
                &Filter {
                    account: f.account,
                    mode: f.mode,
                    sort: f.sort,
                    ascending: f.ascending,
                    ..Default::default()
                },
            )?
        } else {
            order.matching(data, f)?
        };
        if !progress || f.account.is_none() || f.mode.is_none() {
            return Ok((rows, report));
        }
        let group = |i: usize| period(&data.plays[i].date, self.monthly);
        if self.unique {
            let mut best = HashMap::new();
            for &i in &rows {
                let winner = best.entry((group(i), data.target(i, false))).or_insert(i);
                let value = |idx: usize| self.metric.value(&data.plays[idx]);
                if value(i) > value(*winner) {
                    *winner = i;
                }
            }
            rows.retain(|&i| best[&(group(i), data.target(i, false))] == i);
        }
        let mut buckets = BTreeMap::new();
        for &i in &rows {
            let Some(period) = group(i) else { continue };
            let entry = buckets.entry(period).or_insert((0., 0, 0));
            if let Some(value) = self.metric.value(&data.plays[i]) {
                entry.0 += value;
                entry.1 += 1;
            } else {
                entry.2 += 1;
            }
        }
        if let Some((&start, _)) = buckets.first_key_value()
            && let Some((&end, _)) = buckets.last_key_value()
        {
            for i in start..=end {
                let (sum, count, missing) = buckets.get(&i).copied().unwrap_or_default();
                report.points.push(Point {
                    label: label(i, self.monthly),
                    mean: (count != 0).then(|| sum / count as f64),
                    count,
                    missing,
                });
            }
        }
        if let Some(drill) = &self.drill {
            let selected = period(drill, self.monthly);
            rows.retain(|&i| group(i) == selected && self.metric.value(&data.plays[i]).is_some());
        }
        Ok((rows, report))
    }

    fn compare(&self, data: &Catalog, f: &Filter) -> Comparison {
        let mut result = Comparison::default();
        let (Some(left), Some(right)) = (f.account, self.opponent) else {
            return result;
        };
        if left == right {
            return result;
        }
        let mut pairs = HashMap::new();
        for (i, p) in data.plays.iter().enumerate() {
            if ![left, right].contains(&p.account)
                || f.mode.is_some_and(|mode| mode != p.mode)
                || data.songs[p.song].hash.is_empty()
            {
                continue;
            }
            let slot = &mut pairs.entry(data.target(i, false)).or_insert([None, None])
                [usize::from(p.account == right)];
            if slot.is_none_or(|old| best_first(data, i, old, Sort::Pp).is_lt()) {
                *slot = Some(i);
            }
        }
        let text = self.search.to_lowercase();
        let terms: Vec<_> = text.split_whitespace().collect();
        for pair in pairs.into_values() {
            if !pair.iter().flatten().any(|&i| {
                terms
                    .iter()
                    .all(|s| data.songs[data.plays[i].song].search.contains(s))
            }) {
                continue;
            }
            if pair[0].is_some() && pair[1].is_some() {
                result.shared += 1;
            } else {
                result.only[usize::from(pair[0].is_none())] += 1;
                if !self.unmatched {
                    continue;
                }
            }
            result.pairs.push(pair);
        }
        let peak = |pair: &[Option<usize>; 2]| {
            pair.iter()
                .flatten()
                .filter_map(|&i| data.plays[i].pp)
                .max_by(f64::total_cmp)
        };
        result.pairs.sort_unstable_by(|a, b| {
            peak(b)
                .partial_cmp(&peak(a))
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        result
    }
}

fn best_first(data: &Catalog, a: usize, b: usize, metric: Sort) -> Ordering {
    let other = if metric == Sort::Pp {
        Sort::Accuracy
    } else {
        Sort::Pp
    };
    let (a, b) = (&data.plays[a], &data.plays[b]);
    let descending = |sort: Sort| {
        sort.value(b)
            .partial_cmp(&sort.value(a))
            .unwrap_or(Ordering::Equal)
    };
    descending(metric)
        .then_with(|| descending(other))
        .then_with(|| b.date.cmp(&a.date))
        .then_with(|| a.id.cmp(&b.id))
}

#[derive(Default)]
pub struct Attempts {
    pub rows: Vec<usize>,
    pub previous: Option<usize>,
    pub pp: Option<usize>,
    pub accuracy: Option<usize>,
}
impl Attempts {
    pub fn find(data: &Catalog, current: usize, any: bool) -> Self {
        let focus = &data.plays[current];
        let target = data.attempt(current, any);
        let mut rows = vec![current];
        if !data.songs[focus.song].hash.is_empty() {
            rows.extend(
                data.plays
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| {
                        *i != current
                            && p.account == focus.account
                            && data.attempt(*i, any) == target
                    })
                    .map(|(i, _)| i),
            );
        }
        rows.sort_unstable_by(|&a, &b| data.plays[b].date.cmp(&data.plays[a].date).then(a.cmp(&b)));
        let previous = rows
            .iter()
            .copied()
            .find(|&i| data.plays[i].date < focus.date);
        let best = |metric: Sort| {
            rows.iter()
                .copied()
                .filter(|&i| i != current && metric.value(&data.plays[i]).is_some())
                .min_by(|&a, &b| best_first(data, a, b, metric))
        };
        Self {
            previous,
            pp: best(Sort::Pp),
            accuracy: best(Sort::Accuracy),
            rows,
        }
    }
}
