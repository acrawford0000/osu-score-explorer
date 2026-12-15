//! Compact, read-only projection for the native browser. The shared backend
//! owns source reconciliation, player identity and calculation validity.
use score_explorer::library::{self, Library, Score};
use std::{collections::HashMap, path::Path, sync::Arc};

pub const MODES: [&str; 4] = ["osu!standard", "osu!taiko", "osu!catch", "osu!mania"];

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Song {
    pub hash: Box<str>,
    pub artist: String,
    pub title: String,
    pub roman_artist: Option<String>,
    pub roman_title: Option<String>,
    pub difficulty: String,
    pub mapper: String,
    pub search: String,
}

impl Song {
    pub fn names(&self, romanize: bool) -> (&str, &str) {
        fn display<'a>(original: &'a str, alternate: Option<&'a str>, romanize: bool) -> &'a str {
            alternate
                .filter(|s| !s.trim().is_empty() && (romanize || original.trim().is_empty()))
                .unwrap_or(original)
        }
        (
            display(&self.artist, self.roman_artist.as_deref(), romanize),
            display(&self.title, self.roman_title.as_deref(), romanize),
        )
    }
}

#[derive(Debug, PartialEq)]
pub struct Play {
    pub id: Box<str>,
    pub rules: usize,
    pub song: usize,
    pub account: usize,
    pub player: Arc<str>,
    pub date: Box<str>,
    pub mods: Arc<str>,
    pub status: Arc<str>,
    pub mode: u8,
    pub stable: bool,
    pub lazer: bool,
    pub fc: bool,
    pub ss: bool,
    pub misses: u32,
    pub combo: u32,
    pub max_combo: Option<u32>,
    pub score: u32,
    pub hits: [u32; 5],
    pub stars: Option<f64>,
    pub accuracy: Option<f64>,
    pub pp: Option<f64>,
    pub fc_pp: Option<f64>,
}

impl Play {
    pub fn imperfect(&self) -> u64 {
        let [_, _, katu, good, meh] = self.hits.map(u64::from);
        u64::from(self.misses)
            + match self.mode {
                1 => good,
                2 => katu,
                3 => good + meh + katu,
                _ => good + meh,
            }
    }

    pub fn source(&self) -> &'static str {
        match (self.stable, self.lazer) {
            (true, true) => "stable + lazer",
            (true, false) => "stable",
            (false, true) => "lazer",
            (false, false) => "Unknown",
        }
    }

    pub fn gain(&self) -> Option<f64> {
        Some(self.fc_pp? - self.pp?)
    }
}

#[derive(Debug, PartialEq)]
pub struct Player {
    pub name: String,
    pub key: String,
    pub search: String,
}

#[derive(Debug, PartialEq)]
pub struct Rules {
    pub bits: u32,
    pub json: Box<str>,
    pub gameplay_lazer: bool,
    pub canonical: Box<str>,
    pub names: Vec<String>,
}

fn acronym(name: &str) -> String {
    let s = name.to_ascii_uppercase();
    if let [b'K', k @ b'1'..=b'9'] = s.as_bytes() {
        format!("{}K", char::from(*k))
    } else {
        s
    }
}

/// Match JSON.stringify's integer-valued numbers even when lazer wrote 1.0.
/// Normalize only mod settings, never score IDs or other user data.
pub(crate) fn canonical_rules(mods: &mut [(String, serde_json::Value)]) -> String {
    use serde_json::Value;
    fn normalize(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.sort_keys();
                map.values_mut().for_each(normalize);
            }
            Value::Array(items) => items.iter_mut().for_each(normalize),
            Value::Number(n) if n.is_f64() => {
                if let Some(float) = n.as_f64()
                    && float.fract() == 0.
                    && float.abs() <= 9_007_199_254_740_991.0
                {
                    *value = Value::from(float as i64);
                }
            }
            _ => {}
        }
    }
    mods.sort_by(|a, b| a.0.cmp(&b.0));
    for (_, v) in mods.iter_mut() {
        normalize(v);
    }
    serde_json::to_string(mods).expect("JSON mod settings are serializable")
}

impl Rules {
    fn new(bits: u32, json: &str, gameplay_lazer: bool, display: &str) -> Self {
        let mut mods: Vec<(String, serde_json::Value)> = Vec::new();
        if !json.is_empty() {
            match serde_json::from_str::<Vec<serde_json::Value>>(json) {
                Ok(items) => {
                    for item in items {
                        let settings = item
                            .get("settings")
                            .filter(|v| !v.is_null())
                            .cloned()
                            .unwrap_or_else(|| serde_json::json!({}));
                        mods.push((acronym(item["acronym"].as_str().unwrap_or("??")), settings));
                    }
                }
                Err(_) => mods.push(("??".into(), serde_json::Value::String(json.to_owned()))),
            }
        }
        if mods.is_empty() && display != "NM" {
            for name in display.as_bytes().chunks(2) {
                mods.push((
                    acronym(std::str::from_utf8(name).unwrap_or("??")),
                    serde_json::json!({}),
                ));
            }
        }
        let names = mods.iter().map(|(name, _)| name.clone()).collect();
        let canonical = canonical_rules(&mut mods).into();
        Self {
            bits,
            json: json.into(),
            gameplay_lazer,
            canonical,
            names,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Catalog {
    pub rules: Vec<Rules>,
    pub plays: Vec<Play>,
    pub songs: Vec<Song>,
    pub players: Vec<Player>,
    pub player_order: Vec<usize>,
    pub default_player: Option<usize>,
    pub engine: String,
    pub imported: Option<String>,
    pub sources: Vec<score_explorer::sources::GameSource>,
    pub warnings: Vec<String>,
    pub counts: [usize; 4],
    pub calculator: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target<'a> {
    pub mode: u8,
    hash: &'a str,
    settings: Option<(bool, &'a str)>,
}

impl Catalog {
    pub fn account_for(&self, key: &str) -> Option<usize> {
        if let Some(index) = self.players.iter().position(|p| p.key == key) {
            return Some(index);
        }
        if key.starts_with("id:") {
            return None;
        }
        // A formerly unlinked player may now have an ID in the native copy.
        // Use only complete, unambiguous aliases for filters. Transferring a
        // pinned goal requires its exact original score and rules instead.
        let needle = key
            .strip_prefix("name:")
            .unwrap_or(key)
            .trim()
            .to_lowercase();
        if needle.is_empty() {
            return None;
        }
        let mut matches = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| p.search.lines().any(|a| a == needle))
            .map(|(i, _)| i);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub fn target(&self, index: usize, any: bool) -> Target<'_> {
        let p = &self.plays[index];
        let hash = &self.songs[p.song].hash;
        let r = &self.rules[p.rules];
        Target {
            mode: p.mode,
            hash: if hash.is_empty() { &p.id } else { hash },
            settings: (!any).then_some((r.gameplay_lazer, &r.canonical)),
        }
    }
    pub fn attempt(&self, index: usize, any: bool) -> (usize, Target<'_>) {
        (self.plays[index].account, self.target(index, any))
    }
    pub fn better(&self, a: usize, b: usize, sort: crate::query::Sort) -> bool {
        let (x, y) = (&self.plays[a], &self.plays[b]);
        let (left, right) = (sort.value(x), sort.value(y));
        left > right || (left == right && (x.date > y.date || (x.date == y.date && a < b)))
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Err("No saved library found. Open an existing library.sqlite or import your scores in Score Explorer first.".into());
        }
        library::load_browser_read_only(path).map(Self::from_library)
    }

    pub(crate) fn from_library(lib: Library) -> Self {
        let names: HashMap<_, _> = lib.player_accounts.into_iter().map(|a| (a.id, a)).collect();
        let default_name = lib.default_player.map(|s| s.trim().to_lowercase());
        let mut players = Vec::new();
        let mut candidates = Vec::new();
        let mut accounts = HashMap::new();
        let mut songs = HashMap::new();
        let mut rules = Vec::new();
        let mut rule_ids = HashMap::new();
        let mut strings = std::collections::HashSet::<Arc<str>>::new();
        let mut intern = |s: &str| {
            if let Some(existing) = strings.get(s) {
                return Arc::clone(existing);
            }
            let value: Arc<str> = s.into();
            strings.insert(Arc::clone(&value));
            value
        };
        let mut plays = Vec::with_capacity(lib.scores.len());
        // Consume the full imported records, retaining only fields used by the browser.
        // Metadata repeats across attempts, even when the score and mods differ.
        for s in lib.scores {
            let key = s.player_id.map_or_else(
                || format!("name:{}", s.player.trim().to_lowercase()),
                |id| format!("id:{id}"),
            );
            let account = *accounts.entry(key).or_insert_with_key(|key| {
                let info = s.player_id.and_then(|id| names.get(&id));
                let name = info
                    .map(|a| &a.name)
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or(&s.player);
                let aliases: Vec<_> = info
                    .into_iter()
                    .flat_map(|a| a.aliases.iter())
                    .chain([name, &s.player])
                    .map(|v| v.trim().to_lowercase())
                    .collect();
                if default_name
                    .as_ref()
                    .is_some_and(|own| aliases.contains(own))
                {
                    candidates.push(players.len());
                }
                players.push(Player {
                    name: if name.trim().is_empty() {
                        "Unnamed player".into()
                    } else {
                        name.clone()
                    },
                    key: key.clone(),
                    search: aliases.join("\n"),
                });
                players.len() - 1
            });
            let mods = mods_for(&s);
            let rule = *rule_ids
                .entry((s.mods, s.mods_json.clone(), s.gameplay_lazer, mods.clone()))
                .or_insert_with(|| {
                    rules.push(Rules::new(s.mods, &s.mods_json, s.gameplay_lazer, &mods));
                    rules.len() - 1
                });
            let search = [
                &s.artist,
                &s.title,
                s.artist_romanized.as_deref().unwrap_or_default(),
                s.title_romanized.as_deref().unwrap_or_default(),
                &s.difficulty,
                &s.mapper,
                &s.map_hash,
            ]
            .join(" ")
            .to_lowercase();
            let next = songs.len();
            let song = *songs
                .entry(Song {
                    hash: s.map_hash.to_ascii_lowercase().into(),
                    artist: s.artist,
                    title: s.title,
                    roman_title: s.title_romanized,
                    roman_artist: s.artist_romanized,
                    difficulty: s.difficulty,
                    mapper: s.mapper,
                    search,
                })
                .or_insert(next);
            plays.push(Play {
                id: s.id.into(),
                rules: rule,
                song,
                account,
                player: intern(&s.player),
                date: utc(s.date),
                status: intern(&s.status),
                mods: intern(&mods),
                mode: s.mode,
                stable: s.sources.iter().any(|v| v == "stable"),
                lazer: s.sources.iter().any(|v| v == "lazer"),
                fc: s.fc,
                ss: s.ss,
                misses: s.misses,
                combo: s.combo,
                max_combo: s.max_combo,
                score: s.raw_score,
                hits: [s.n_geki, s.n300, s.n_katu, s.n100, s.n50],
                stars: s.stars,
                accuracy: s.accuracy,
                pp: s.pp,
                fc_pp: s.fc_pp,
            });
        }
        let mut songs: Vec<_> = songs.into_iter().collect();
        songs.sort_unstable_by_key(|(_, idx)| *idx);
        let mut labels = HashMap::new();
        for p in &players {
            *labels.entry(p.name.to_lowercase()).or_insert(0) += 1;
        }
        for p in &mut players {
            if labels[&p.name.to_lowercase()] > 1 {
                let suffix = p.key.strip_prefix("id:").unwrap_or("unlinked");
                p.name.push_str(&format!(" ({suffix})"));
            }
        }
        // A reused name alone must never choose between two different IDs.
        let default_player = match candidates.as_slice() {
            [index] => Some(*index),
            _ => None,
        };
        let mut player_order: Vec<_> = (0..players.len()).collect();
        player_order
            .sort_by_cached_key(|&i| (Some(i) != default_player, players[i].name.to_lowercase()));
        Self {
            plays,
            rules,
            player_order,
            default_player,
            songs: songs.into_iter().map(|(s, _)| s).collect(),
            players,
            engine: lib.engine,
            imported: lib.imported_at,
            sources: lib.game_sources,
            warnings: lib.warnings,
            counts: [
                lib.stable_scores,
                lib.lazer_scores,
                lib.native_lazer_scores,
                lib.merged_duplicates,
            ],
            calculator: lib.calculator,
        }
    }
}

// Chronological sorting must compare instants even when one client uses Z
// and the other writes +00:00. Fixed precision also orders subsecond attempts.
fn utc(raw: String) -> Box<str> {
    match chrono::DateTime::parse_from_rfc3339(&raw) {
        Ok(time) => time
            .to_utc()
            .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true)
            .into(),
        Err(_) => raw.into(),
    }
}

fn mods_for(s: &Score) -> String {
    if !s.mods_json.is_empty() {
        let Ok(mods) = serde_json::from_str::<Vec<serde_json::Value>>(&s.mods_json) else {
            return "??".into();
        };
        if !mods.is_empty() {
            return mods
                .iter()
                .map(|m| acronym(m["acronym"].as_str().unwrap_or("??")))
                .collect::<String>()
                .to_uppercase();
        }
    }
    if !s.mods_display.is_empty() && s.mods_display != "NM" {
        return s.mods_display.clone();
    }
    const MODS: [&str; 32] = [
        "NF", "EZ", "TD", "HD", "HR", "SD", "DT", "RX", "HT", "NC", "FL", "AT", "SO", "AP", "PF",
        "4K", "5K", "6K", "7K", "8K", "FI", "RD", "CN", "TP", "9K", "CO", "1K", "3K", "2K", "V2",
        "MR", "??",
    ];
    let mut text = String::new();
    for (bit, name) in MODS.iter().enumerate() {
        if (bit == 6 && s.mods & 512 != 0) || (bit == 5 && s.mods & 16384 != 0) {
            continue;
        }
        if s.mods & (1 << bit) != 0 {
            text.push_str(name);
        }
    }
    if text.is_empty() {
        text.push_str("NM");
    }
    text
}
