//! Compact, read-only projection for the native browser. The shared backend
//! owns source reconciliation, player identity and calculation validity.
use score_explorer::library::{self, Library, Score};
use std::{collections::HashMap, path::Path};

pub const MODES: [&str; 4] = ["osu!standard", "osu!taiko", "osu!catch", "osu!mania"];

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Song {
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

#[derive(Debug)]
pub struct Play {
    pub song: usize,
    pub account: usize,
    pub player: Box<str>,
    pub date: Box<str>,
    pub mods: Box<str>,
    pub status: Box<str>,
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

#[derive(Debug)]
pub struct Player {
    pub name: String,
    pub key: String,
    pub search: String,
}

#[derive(Debug)]
pub struct Catalog {
    pub plays: Vec<Play>,
    pub songs: Vec<Song>,
    pub players: Vec<Player>,
    pub player_order: Vec<usize>,
    pub default_player: Option<usize>,
    pub engine: String,
    pub imported: Option<String>,
}

impl Catalog {
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Err("No saved library found. Import scores in Score Explorer 0.12, then reload here. You can also open an existing library.sqlite by passing its path to the preview.".into());
        }
        library::load_read_only(path).map(Self::from_library)
    }

    fn from_library(lib: Library) -> Self {
        let names: HashMap<_, _> = lib
            .player_accounts
            .into_iter()
            .map(|a| (a.id, a.name))
            .collect();
        let default_name = lib.default_player.map(|s| s.trim().to_lowercase());
        let mut players = Vec::new();
        let mut candidates = Vec::new();
        let mut accounts = HashMap::new();
        let mut songs = HashMap::new();
        let mut plays = Vec::with_capacity(lib.scores.len());
        // Consume the full imported records, retaining only fields used by the browser.
        // Metadata repeats across attempts, even when the score and mods differ.
        for s in lib.scores {
            let key = s.player_id.map_or_else(
                || format!("name:{}", s.player.trim().to_lowercase()),
                |id| format!("id:{id}"),
            );
            let account = *accounts.entry(key).or_insert_with_key(|key| {
                let name = s
                    .player_id
                    .and_then(|id| names.get(&id))
                    .unwrap_or(&s.player);
                let aliases: Vec<_> = s
                    .player_aliases
                    .iter()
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
                    name: name.clone(),
                    key: key.clone(),
                    search: aliases.join(" "),
                });
                players.len() - 1
            });
            let mods = mods_for(&s);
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
                song,
                account,
                player: s.player.into(),
                date: s.date.into(),
                status: s.status.into(),
                mods: mods.into(),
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
            player_order,
            default_player,
            songs: songs.into_iter().map(|(s, _)| s).collect(),
            players,
            engine: lib.engine,
            imported: lib.imported_at,
        }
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
                .map(|m| m["acronym"].as_str().unwrap_or("??"))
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
