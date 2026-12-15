use crate::{catalog::Catalog, query::Filter};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Search {
    pub filter: Filter,
    pub account: Option<String>,
}
impl Search {
    pub fn capture(filter: &Filter, data: &Catalog) -> Self {
        Self {
            filter: filter.clone(),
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
            let Some(i) = data.players.iter().position(|p| &p.key == key) else {
                return Err("This search belongs to a player outside this library.".into());
            };
            f.account = Some(i);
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
            path: None,
        }
    }
}
impl Preferences {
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
