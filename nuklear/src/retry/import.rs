use super::{Goal, Lists, Pin, Preferences, scope};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyPin {
    key: String,
    score_id: String,
    title: String,
    title_romanized: Option<String>,
    difficulty: String,
    date: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    done: bool,
}

fn attempt(raw: &str, owner: &str, mode: u8) -> Option<String> {
    let (player, comparison): (String, String) = serde_json::from_str(raw).ok()?;
    let (prefix, map) = comparison.split_once(':')?;
    (player == owner && prefix.parse::<u8>().ok()? == mode && !map.is_empty())
        .then(|| map.to_owned())
}

fn pin(value: Value, owner: &str, mode: u8) -> Option<Pin> {
    let p: LegacyPin = serde_json::from_value(value).ok()?;
    if p.score_id.is_empty() {
        return None;
    }
    let key = attempt(&p.key, owner, mode)?;
    // A missing hash uses the original score ID, which can contain colons.
    // Split before the mod array rather than splitting JSON settings on ':'.
    let (goal, json) = key.split_once(":[")?;
    let (map, kind) = goal.rsplit_once(':')?;
    if map.is_empty() {
        return None;
    }
    let gameplay_lazer = match kind {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let mut mods: Vec<(String, Value)> = serde_json::from_str(&format!("[{json}")).ok()?;
    let rules = crate::catalog::canonical_rules(&mut mods);
    Some(Pin {
        goal: Goal {
            map: map.to_owned(),
            gameplay_lazer,
            rules,
        },
        score_id: p.score_id,
        title: p.title,
        romanized: p.title_romanized,
        difficulty: p.difficulty,
        date: p.date,
        note: p.note,
        done: p.done,
    })
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct LegacyList {
    pins: Vec<Value>,
    dismissed: Vec<String>,
    any_mods: bool,
    max_stars: Option<f64>,
}

pub fn import(raw: &str) -> Result<Lists, String> {
    let mut result = Lists::new();
    let lists: BTreeMap<String, Value> = serde_json::from_str(raw)
        .map_err(|_| "The installed retry lists could not be understood.")?;
    for (key, raw_list) in lists {
        let Ok((sample, mode, owner)) = serde_json::from_str::<(bool, String, String)>(&key) else {
            return Err("A retry list could not be decoded.".into());
        };
        if sample {
            continue;
        }
        let Some(mode) = mode.parse::<u8>().ok().filter(|m| *m < 4) else {
            return Err("A retry list could not be decoded.".into());
        };
        if !(owner
            .strip_prefix("id:")
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|id| id > 1)
            || owner
                .strip_prefix("name:")
                .is_some_and(|n| !n.trim().is_empty()))
        {
            return Err("A retry list could not be decoded.".into());
        }
        let Ok(source) = serde_json::from_value::<LegacyList>(raw_list) else {
            return Err("A retry list could not be decoded.".into());
        };
        let dest = result
            .entry(scope(&owner, mode))
            .or_insert_with(|| Preferences {
                max_stars: source.max_stars.filter(|v| v.is_finite() && *v > 0.),
                any_mods: source.any_mods,
                ..Default::default()
            });
        for value in source.pins {
            let item = pin(value, &owner, mode).ok_or("A retry goal could not be decoded.")?;
            if !dest.pins.iter().any(|p| p.goal == item.goal) {
                dest.pins.push(item);
            }
        }
        for key in source.dismissed {
            let map = attempt(&key, &owner, mode).ok_or("A dismissal could not be decoded.")?;
            if !dest.dismissed.contains(&map) {
                dest.dismissed.push(map);
            }
        }
    }
    Ok(result)
}
