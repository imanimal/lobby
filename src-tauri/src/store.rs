//! What Lobby keeps between runs: settings, each game's own settings, programs the user added. One JSON file in
//! the app's data folder, written whole (temp file, then rename) after every change.

use crate::model::{Added, GameUser, Settings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub settings: Settings,
    pub games: BTreeMap<String, GameUser>,
    pub added: Vec<Added>,
    /// Shortcuts the user took out of the library or skipped, so the scan doesn't offer them again.
    pub dismissed: Vec<String>,
    /// Collection names in the user's order.
    pub collections: Vec<String>,
    /// Measured folder sizes: install folder to (bytes, when measured).
    pub sizes: BTreeMap<String, (u64, i64)>,
    pub next_id: u64,
}

pub struct Store {
    path: PathBuf,
    data: Mutex<Saved>,
}

impl Store {
    pub fn load(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("lobby.json");
        let data = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { path, data: Mutex::new(data) }
    }

    pub fn read<R>(&self, f: impl FnOnce(&Saved) -> R) -> R {
        f(&self.data.lock().unwrap())
    }

    pub fn edit<R>(&self, f: impl FnOnce(&mut Saved) -> R) -> R {
        let mut d = self.data.lock().unwrap();
        let r = f(&mut d);
        if let Ok(text) = serde_json::to_string_pretty(&*d) {
            let tmp = self.path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
        r
    }

    pub fn settings(&self) -> Settings {
        self.read(|d| d.settings.clone())
    }

    pub fn user(&self, id: &str) -> GameUser {
        self.read(|d| d.games.get(id).cloned().unwrap_or_default())
    }

    pub fn edit_user<R>(&self, id: &str, f: impl FnOnce(&mut GameUser) -> R) -> R {
        self.edit(|d| f(d.games.entry(id.to_string()).or_default()))
    }
}
