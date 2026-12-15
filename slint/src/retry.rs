use crate::catalog::{Catalog, Play};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
pub mod algorithm;
pub mod import;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Attempt<'a> {
    map: &'a str,
    rules: Option<(bool, &'a str)>,
}

impl<'a> Attempt<'a> {
    pub fn of(data: &'a Catalog, play: &'a Play) -> Self {
        let revision = &data.songs[play.song].hash;
        let rules = &data.rules[play.rules];
        Self {
            map: if revision.is_empty() {
                &play.id
            } else {
                revision
            },
            rules: Some((rules.gameplay_lazer, &rules.canonical)),
        }
    }

    fn for_completion(self, any_mods: bool) -> Self {
        if any_mods {
            Self {
                map: self.map,
                rules: None,
            }
        } else {
            self
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub struct Goal {
    map: String,
    gameplay_lazer: bool,
    #[serde(deserialize_with = "read_rules")]
    rules: String,
}

fn read_rules<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let text = String::deserialize(deserializer)?;
    let mut mods: Vec<(String, serde_json::Value)> =
        serde_json::from_str(&text).map_err(serde::de::Error::custom)?;
    Ok(crate::catalog::canonical_rules(&mut mods))
}

impl Goal {
    pub fn of(data: &Catalog, play: &Play) -> Self {
        let attempt = Attempt::of(data, play);
        let rules = &data.rules[play.rules];
        Self {
            map: attempt.map.to_owned(),
            gameplay_lazer: rules.gameplay_lazer,
            rules: rules.canonical.to_string(),
        }
    }

    fn borrow(&self) -> Attempt<'_> {
        Attempt {
            map: &self.map,
            rules: Some((self.gameplay_lazer, &self.rules)),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Pin {
    pub goal: Goal,
    pub score_id: String,
    pub title: String,
    pub romanized: Option<String>,
    pub difficulty: String,
    pub date: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub done: bool,
}

impl Pin {
    pub fn of(data: &Catalog, index: usize) -> Self {
        let play = &data.plays[index];
        let song = &data.songs[play.song];
        Self {
            goal: Goal::of(data, play),
            score_id: play.id.to_string(),
            title: song.title.clone(),
            romanized: song.roman_title.clone(),
            difficulty: song.difficulty.clone(),
            date: play.date.to_string(),
            note: String::new(),
            done: false,
        }
    }

    pub fn title(&self, romanized: bool) -> &str {
        self.romanized
            .as_deref()
            .filter(|s| !s.trim().is_empty() && (romanized || self.title.trim().is_empty()))
            .unwrap_or(&self.title)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub pins: Vec<Pin>,
    pub dismissed: Vec<String>,
    pub any_mods: bool,
    pub max_stars: Option<f64>,
}

pub fn scope(account: &str, mode: u8) -> String {
    format!("{mode}/{account}")
}

pub type Lists = HashMap<String, Preferences>;

/// A renamed account can inherit a pin only through the same original
/// score, revision, mode and rules. Never guess from a reused username.
pub fn relink(lists: &mut Lists, data: &Catalog) {
    let mut moves = Vec::new();
    for (owner, list) in lists.iter() {
        for pin in &list.pins {
            let Ok(i) = data
                .plays
                .binary_search_by(|p| p.id.as_ref().cmp(&pin.score_id))
            else {
                continue;
            };
            let play = &data.plays[i];
            let to = scope(&data.players[play.account].key, play.mode);
            let mode = owner
                .split_once('/')
                .and_then(|(s, _)| s.parse::<u8>().ok());
            if *owner != to
                && mode == Some(play.mode)
                && pin.goal.borrow() == Attempt::of(data, play)
            {
                moves.push((owner.clone(), to, pin.goal.clone()));
            }
        }
    }
    for (from, to, goal) in moves {
        if lists
            .get(&to)
            .is_some_and(|l| l.pins.iter().any(|p| p.goal == goal))
        {
            continue;
        }
        if let Some(list) = lists.get_mut(&from)
            && let Some(i) = list.pins.iter().position(|p| p.goal == goal)
        {
            let pin = list.pins.remove(i);
            lists.entry(to).or_default().pins.push(pin);
        }
    }
}
