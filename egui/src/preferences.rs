use crate::{catalog::Catalog, query::Filter};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Search {
    pub filter: Filter,
    pub account: Option<String>,
    pub default_player: bool,
    pub linked_from: Option<String>,
}
impl Search {
    pub fn capture(filter: &Filter, data: &Catalog) -> Self {
        Self {
            filter: filter.clone(),
            default_player: false,
            linked_from: None,
            account: filter
                .account
                .and_then(|i| data.players.get(i))
                .map(|p| p.key.clone()),
        }
    }
    pub fn apply(&self, data: &Catalog) -> Result<Filter, String> {
        let mut f = self.filter.clone();
        if f.mode.is_some_and(|m| m > 3) {
            return Err("Invalid game mode in this saved search.".into());
        }
        if let Some(key) = &self.account {
            let Some(i) = data.account_for(key).or_else(|| {
                self.linked_from
                    .as_deref()
                    .and_then(|k| data.account_for(k))
            }) else {
                return Err("This search belongs to a player outside this library.".into());
            };
            f.account = Some(i);
        } else if self.default_player {
            f.account = data.default_player;
        }
        Ok(f)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub current: Option<Search>,
    pub saved: BTreeMap<String, Search>,
    pub romanized: bool,
    pub cards: bool,
    pub native: bool,
    pub theme: usize,
    pub metric: crate::query::Sort,
    pub recovery_folder: String,
    pub recovery_suggested: bool,
    pub migration: Option<crate::migration::Report>,
    #[serde(skip)]
    pub path: Option<PathBuf>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            current: None,
            saved: BTreeMap::new(),
            romanized: true,
            cards: false,
            native: false,
            theme: 0,
            metric: crate::query::Sort::Stars,
            recovery_folder: String::new(),
            recovery_suggested: false,
            migration: None,
            path: None,
        }
    }
}
impl Preferences {
    pub fn keep_unavailable(&mut self, search: Search) -> String {
        let key = search.account.as_deref().unwrap_or("unknown");
        let base = format!("Unavailable player ({key})");
        let mut name = base.clone();
        let mut n = 1;
        while let Some(existing) = self.saved.get(&name) {
            if *existing == search {
                return name;
            }
            n += 1;
            name = format!("{base} {n}");
        }
        self.saved.insert(name.clone(), search);
        name
    }

    pub fn home() -> Option<PathBuf> {
        directories::BaseDirs::new().map(|d| d.data_local_dir().join("dev.score-explorer.egui"))
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut prefs: Self = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| format!("Could not read preferences. Original file preserved. {e}"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.to_string()),
        };
        prefs.path = Some(path.to_owned());
        if let Some(saved) = &mut prefs.current
            && saved.filter.mode.is_some_and(|m| m > 3)
        {
            saved.filter.mode = Some(0);
        }
        Ok(prefs)
    }
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        let parent = path.parent().ok_or("Preferences folder is missing")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let mut out = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut out, self).map_err(|e| e.to_string())?;
        out.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }
}
