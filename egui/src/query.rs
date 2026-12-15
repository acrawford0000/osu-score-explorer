use crate::catalog::{Catalog, Play};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::HashMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    #[default]
    All,
    OneMiss,
    AlmostSs,
    Combo,
    Fc,
    Ss,
}

impl Preset {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::OneMiss,
        Self::AlmostSs,
        Self::Fc,
        Self::Ss,
        Self::Combo,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "Explore scores",
            Self::OneMiss => "1× miss chokes",
            Self::AlmostSs => "SS chokes",
            Self::Combo => "Combo chokes",
            Self::Fc => "Full combos",
            Self::Ss => "SS scores",
        }
    }
    fn accepts(self, p: &Play, non300: Option<u64>) -> bool {
        match self {
            Self::All => true,
            Self::OneMiss => p.misses == 1,
            Self::AlmostSs => !p.ss && (1..=non300.unwrap_or(1)).contains(&p.imperfect()),
            Self::Combo => !p.fc && p.misses == 0 && p.max_combo.is_some_and(|max| p.combo < max),
            Self::Fc => p.fc,
            Self::Ss => p.ss,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Pp,
    Date,
    Stars,
    Accuracy,
    FcPp,
    Gain,
}
impl Sort {
    pub const ALL: [Self; 6] = [
        Self::Pp,
        Self::Date,
        Self::Stars,
        Self::Accuracy,
        Self::FcPp,
        Self::Gain,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Pp => "PP",
            Self::Date => "Date",
            Self::Stars => "Stars",
            Self::Accuracy => "Accuracy",
            Self::FcPp => "PP if FC",
            Self::Gain => "PP gain",
        }
    }
    pub fn value(self, p: &Play) -> Option<f64> {
        match self {
            Self::Pp => p.pp,
            Self::Stars => p.stars,
            Self::Accuracy => p.accuracy,
            Self::FcPp => p.fc_pp,
            Self::Gain => p.gain(),
            Self::Date => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub min: String,
    pub max: String,
}
impl Range {
    fn parse(&self, name: &str, limit: f64) -> Result<Bounds, String> {
        let parse = |text: &str| {
            let text = text.trim();
            if text.is_empty() {
                return Ok(None);
            }
            let value = text
                .parse::<f64>()
                .ok()
                .filter(|n| (0.0..=limit).contains(n));
            value
                .map(Some)
                .ok_or_else(|| format!("Check the {name} range."))
        };
        let (min, max) = (parse(&self.min)?, parse(&self.max)?);
        if min.zip(max).is_some_and(|(lo, hi)| lo > hi) {
            return Err(format!("Minimum {name} exceeds maximum."));
        }
        Ok(Bounds { min, max })
    }
}

struct Bounds {
    min: Option<f64>,
    max: Option<f64>,
}
impl Bounds {
    fn contains(&self, value: Option<f64>) -> bool {
        (self.min.is_none() && self.max.is_none())
            || value
                .is_some_and(|v| self.min.is_none_or(|m| v >= m) && self.max.is_none_or(|m| v <= m))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModPolicy {
    #[default]
    Exact,
    Contains,
    Exclude,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cleared {
    #[default]
    Show,
    Same,
    Any,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Advanced {
    pub from: String,
    pub to: String,
    pub misses: String,
    pub imperfect: String,
    pub mods: String,
    pub exclude: String,
    pub policy: ModPolicy,
    pub best: bool,
    pub cleared: Cleared,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub preset: Preset,
    pub mode: Option<u8>,
    #[serde(skip)]
    pub account: Option<usize>,
    pub extra: Advanced,
    pub stable: bool,
    pub lazer: bool,
    pub search: String,
    pub sort: Sort,
    pub ascending: bool,
    pub stars: Range,
    pub pp: Range,
    pub accuracy: Range,
}
impl Filter {
    pub fn has_criteria(&self) -> bool {
        self.extra != Advanced::default()
            || self.stars != Range::default()
            || self.pp != Range::default()
            || self.accuracy != Range::default()
            || !self.stable
            || !self.lazer
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            preset: Preset::All,
            mode: Some(0),
            account: None,
            extra: Advanced::default(),
            stable: true,
            lazer: true,
            sort: Sort::Pp,
            ascending: false,
            search: String::new(),
            stars: Range::default(),
            pp: Range::default(),
            accuracy: Range::default(),
        }
    }
}

fn limit(text: &str, label: &str) -> Result<Option<u64>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    text.trim()
        .parse()
        .ok()
        .filter(|v| *v > 0)
        .map(Some)
        .ok_or_else(|| format!("Enter a positive whole number for {label}."))
}

fn tokens(raw: &str) -> Result<Vec<String>, String> {
    let text = raw.to_ascii_uppercase().replace([',', ' ', '+'], "");
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Use two-character mods such as HD, HR or DT.".to_owned());
    }
    Ok((0..text.len())
        .step_by(2)
        .map(|i| text[i..i + 2].to_owned())
        .collect())
}

fn validate_dates(f: &Advanced) -> Result<(), String> {
    for date in [&f.from, &f.to] {
        if !date.is_empty()
            && (date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err())
        {
            return Err("Use a UTC date in YYYY-MM-DD format.".into());
        }
    }
    if !f.to.is_empty() && f.from > f.to {
        return Err("The start date is after the end date.".into());
    }
    Ok(())
}

#[derive(Default)]
pub struct Order {
    sorted_by: Option<(Sort, bool)>,
    indices: Vec<usize>,
}

impl Order {
    /// Keep one ordering per library, independent of the currently visible subset.
    pub fn matching(&mut self, data: &Catalog, f: &Filter) -> Result<Vec<usize>, String> {
        let mut stars = f.stars.parse("stars", f64::MAX)?;
        if stars.min == Some(0.) {
            stars.min = None;
        }
        let extra = &f.extra;
        validate_dates(extra)?;
        let misses = limit(&extra.misses, "maximum misses")?;
        let imperfect = limit(&extra.imperfect, "maximum non-300s")?;
        let want = tokens(&extra.mods)?;
        let exclude = tokens(&extra.exclude)?;
        let allowed: Vec<bool> = data
            .rules
            .iter()
            .map(|rule| {
                let has = |name: &String| {
                    if name == "NM" {
                        rule.names.is_empty()
                    } else {
                        rule.names.contains(name)
                    }
                };
                if exclude.iter().any(has) {
                    return false;
                }
                if want.is_empty() {
                    return true;
                }
                match extra.policy {
                    ModPolicy::Exact => {
                        want.iter().all(has) && (want[0] == "NM" || want.len() == rule.names.len())
                    }
                    ModPolicy::Contains => want.iter().all(has),
                    ModPolicy::Exclude => !want.iter().any(has),
                }
            })
            .collect();
        let mut clears = HashMap::new();
        if extra.cleared != Cleared::Show {
            for (i, p) in data.plays.iter().enumerate().filter(|(_, p)| p.fc) {
                let date = p.date.as_ref();
                let key = data.attempt(i, extra.cleared == Cleared::Any);
                let latest = clears.entry(key).or_insert(date);
                *latest = (*latest).max(date);
            }
        }
        let pp = f.pp.parse("PP", f64::MAX)?;
        let accuracy = f.accuracy.parse("accuracy", 100.0)?;
        if !f.stable && !f.lazer {
            return Err("Select stable or lazer.".into());
        }
        if self.sorted_by != Some((f.sort, f.ascending)) {
            self.indices.clear();
            self.indices.extend(0..data.plays.len());
            let orient = |o: Ordering| if f.ascending { o } else { o.reverse() };
            self.indices.sort_unstable_by(|&a, &b| {
                let (x, y) = (&data.plays[a], &data.plays[b]);
                let order = if f.sort == Sort::Date {
                    orient(x.date.cmp(&y.date))
                } else {
                    match (f.sort.value(x), f.sort.value(y)) {
                        (Some(l), Some(r)) => orient(l.total_cmp(&r)),
                        (Some(_), None) => Ordering::Less,
                        (None, Some(_)) => Ordering::Greater,
                        (None, None) => Ordering::Equal,
                    }
                };
                // The shared projection is already in ID order.
                order
                    .then_with(|| y.date.cmp(&x.date))
                    .then_with(|| a.cmp(&b))
            });
            self.sorted_by = Some((f.sort, f.ascending));
        }
        let needles = f.search.to_lowercase();
        let terms: Vec<_> = needles.split_whitespace().collect();
        let mut songs = Vec::new();
        if !terms.is_empty() {
            songs.extend(
                data.songs
                    .iter()
                    .map(|s| terms.iter().all(|word| s.search.contains(word))),
            );
        }
        let mut rows: Vec<_> = self
            .indices
            .iter()
            .copied()
            .filter(|&id| {
                let p = &data.plays[id];
                (f.mode.is_none_or(|m| m == p.mode))
                    && (f.account.is_none_or(|i| i == p.account))
                    && ((f.stable && p.stable) || (f.lazer && p.lazer))
                    && (songs.is_empty() || songs[p.song])
                    && f.preset.accepts(p, imperfect)
                    && allowed[p.rules]
                    && misses.is_none_or(|max| (1..=max).contains(&u64::from(p.misses)))
                    && imperfect.is_none_or(|max| !p.ss && (1..=max).contains(&p.imperfect()))
                    && (extra.from.is_empty()
                        || p.date
                            .get(..10)
                            .is_some_and(|date| date >= extra.from.as_str()))
                    && (extra.to.is_empty()
                        || p.date
                            .get(..10)
                            .is_some_and(|date| date <= extra.to.as_str()))
                    && (p.fc
                        || clears.is_empty()
                        || clears
                            .get(&data.attempt(id, extra.cleared == Cleared::Any))
                            .is_none_or(|date| *date <= p.date.as_ref()))
                    && stars.contains(p.stars)
                    && pp.contains(p.pp)
                    && accuracy.contains(p.accuracy)
            })
            .collect();
        if extra.best {
            // Select the strongest result even with the display order reversed.
            let mut best = HashMap::new();
            for &i in &rows {
                let target = best.entry(data.attempt(i, true)).or_insert(i);
                if data.better(i, *target, f.sort) {
                    *target = i;
                }
            }
            rows.retain(|&i| best.get(&data.attempt(i, true)) == Some(&i));
        }
        Ok(rows)
    }
}
