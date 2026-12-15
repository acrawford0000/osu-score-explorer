use crate::{
    preferences::Search,
    query::{Advanced, Cleared, Filter, ModPolicy, Preset, Range, Sort},
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Fields {
    search: String,
    preset: String,
    sort: String,
    player: String,
    mode: String,
    min_stars: Option<f64>,
    max_stars: Option<f64>,
    max_misses: Option<u32>,
    max_non300: Option<u64>,
    #[serde(rename = "mod")]
    mods: String,
    mod_match: String,
    excluded_mods: Vec<String>,
    ascending: bool,
    best_per_map: bool,
    hide_cleared: String,
    min_pp: Option<f64>,
    max_pp: Option<f64>,
    min_accuracy: Option<f64>,
    max_accuracy: Option<f64>,
    from: String,
    to: String,
    include_stable: bool,
    include_lazer: bool,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            search: String::new(),
            preset: "all".into(),
            sort: "pp".into(),
            player: String::new(),
            mode: "0".into(),
            min_stars: None,
            max_stars: None,
            max_misses: None,
            max_non300: None,
            mods: String::new(),
            mod_match: "exact".into(),
            excluded_mods: Vec::new(),
            ascending: false,
            best_per_map: false,
            hide_cleared: String::new(),
            min_pp: None,
            max_pp: None,
            min_accuracy: None,
            max_accuracy: None,
            from: String::new(),
            to: String::new(),
            include_stable: true,
            include_lazer: true,
        }
    }
}

fn bounds(min: Option<f64>, max: Option<f64>) -> Range {
    Range {
        min: min.map(|v| v.to_string()).unwrap_or_default(),
        max: max.map(|v| v.to_string()).unwrap_or_default(),
    }
}

fn mods(text: &str) -> Option<String> {
    let raw = text.to_ascii_uppercase();
    if !raw.is_ascii() || !raw.len().is_multiple_of(2) {
        return None;
    }
    Some(
        raw.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| match pair {
                [b'K', number @ b'1'..=b'9'] => format!("{}K", char::from(*number)),
                _ => String::from_utf8_lossy(pair).into_owned(),
            })
            .collect(),
    )
}

pub(super) fn parse(value: Value) -> Option<Search> {
    if !value.is_object() {
        return None;
    }
    let f: Fields = serde_json::from_value(value).ok()?;
    let account = (!f.player.trim().is_empty()).then_some(f.player);
    let filter = Filter {
        preset: match f.preset.as_str() {
            "oneMiss" => Preset::OneMiss,
            "ssChoke" => Preset::AlmostSs,
            "comboChoke" => Preset::Combo,
            "fc" => Preset::Fc,
            "ss" => Preset::Ss,
            "all" => Preset::All,
            _ => return None,
        },
        mode: match f.mode.as_str() {
            "" => None,
            "0" | "1" | "2" | "3" => Some(f.mode.parse().ok()?),
            _ => return None,
        },
        sort: match f.sort.as_str() {
            "pp" => Sort::Pp,
            "fcPp" => Sort::FcPp,
            "gain" => Sort::Gain,
            "date" => Sort::Date,
            "stars" => Sort::Stars,
            "accuracy" => Sort::Accuracy,
            _ => return None,
        },
        account: None,
        stable: f.include_stable,
        lazer: f.include_lazer,
        search: f.search,
        stars: bounds(f.min_stars.filter(|s| *s != 0.), f.max_stars),
        pp: bounds(f.min_pp, f.max_pp),
        accuracy: bounds(f.min_accuracy, f.max_accuracy),
        ascending: f.ascending,
        extra: Advanced {
            from: f.from,
            to: f.to,
            misses: f.max_misses.map(|x| x.to_string()).unwrap_or_default(),
            imperfect: f.max_non300.map(|x| x.to_string()).unwrap_or_default(),
            mods: mods(&f.mods)?,
            exclude: f
                .excluded_mods
                .iter()
                .map(|s| mods(s))
                .collect::<Option<Vec<_>>>()?
                .join(","),
            best: f.best_per_map,
            policy: match f.mod_match.as_str() {
                "exact" => ModPolicy::Exact,
                "contains" => ModPolicy::Contains,
                "exclude" => ModPolicy::Exclude,
                _ => return None,
            },
            cleared: match f.hide_cleared.as_str() {
                "same" => Cleared::Same,
                "any" => Cleared::Any,
                "" => Cleared::Show,
                _ => return None,
            },
        },
    };
    Some(Search {
        filter,
        account,
        ..Default::default()
    })
}
