use crate::catalog::{Catalog, Play};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        Self::Combo,
        Self::Fc,
        Self::Ss,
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
    fn accepts(self, p: &Play) -> bool {
        match self {
            Self::All => true,
            Self::OneMiss => p.misses == 1,
            Self::AlmostSs => !p.ss && p.imperfect() == 1,
            Self::Combo => !p.fc && p.misses == 0 && p.max_combo.is_some_and(|max| p.combo < max),
            Self::Fc => p.fc,
            Self::Ss => p.ss,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    fn value(self, p: &Play) -> Option<f64> {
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub preset: Preset,
    pub mode: Option<u8>,
    pub account: Option<usize>,
    pub stable: bool,
    pub lazer: bool,
    pub search: String,
    pub sort: Sort,
    pub ascending: bool,
    pub stars: Range,
    pub pp: Range,
    pub accuracy: Range,
}
impl Default for Filter {
    fn default() -> Self {
        Self {
            preset: Preset::All,
            mode: Some(0),
            account: None,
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

#[derive(Default)]
pub struct Order {
    sorted_by: Option<(Sort, bool)>,
    indices: Vec<usize>,
}

impl Order {
    /// Keep one ordering per library, independent of the currently visible subset.
    pub fn matching(&mut self, data: &Catalog, f: &Filter) -> Result<Vec<usize>, String> {
        let stars = f.stars.parse("stars", f64::MAX)?;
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
        Ok(self
            .indices
            .iter()
            .copied()
            .filter(|&id| {
                let p = &data.plays[id];
                (f.mode.is_none_or(|m| m == p.mode))
                    && (f.account.is_none_or(|i| i == p.account))
                    && ((f.stable && p.stable) || (f.lazer && p.lazer))
                    && (songs.is_empty() || songs[p.song])
                    && f.preset.accepts(p)
                    && stars.contains(p.stars)
                    && pp.contains(p.pp)
                    && accuracy.contains(p.accuracy)
            })
            .collect())
    }
}
