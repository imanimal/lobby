//! Storage: each drive's space, which games sit on it and how big they are, and the extra data launchers keep
//! beside games (Steam's shader caches, Workshop items, half-finished downloads, launcher web caches).

use crate::library::App;
use crate::model::now;
use crate::win;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveUse {
    pub root: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
    /// Bytes the library's games take on this drive.
    pub games: u64,
    pub game_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraData {
    pub id: String,
    pub label: String,
    pub group: String,
    pub path: String,
    pub bytes: u64,
    pub game: Option<String>,
    /// Safe to empty: the launcher makes it again when needed.
    pub clearable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    pub drives: Vec<DriveUse>,
    pub extras: Vec<ExtraData>,
}

fn drive_of(p: &str) -> String {
    p.get(..3).unwrap_or("").to_uppercase()
}

/// Measures the folders of games whose launcher doesn't say how big they are, once a day at most. True when a size
/// changed, so the library needs putting together again.
pub fn measure_games(app: &Arc<App>) -> bool {
    let games = app.games.read().unwrap().clone();
    let mut measured = false;
    for g in &games {
        if !g.installed || g.source == "steam" || g.source == "epic" {
            continue;
        }
        let Some(dir) = &g.install_dir else { continue };
        let key = dir.to_lowercase();
        let fresh = app.store.read(|d| d.sizes.get(&key).is_some_and(|(_, t)| now() - t < 86_400));
        // a shortcut into Windows' own folders isn't a game folder worth adding up
        if fresh || !Path::new(dir).is_dir() || dir.len() < 4 || key.contains(r"\windows\") {
            continue;
        }
        let bytes = win::dir_size(Path::new(dir));
        app.store.edit(|d| d.sizes.insert(key, (bytes, now())));
        measured = true;
    }
    measured
}

/// Measures what isn't known yet (folders of games outside Steam and Epic, caches) and adds it all up.
pub fn scan(app: &Arc<App>) -> Storage {
    if measure_games(app) {
        app.assemble();
    }
    let games = app.games.read().unwrap().clone();
    let mut drives: Vec<DriveUse> = win::drives()
        .into_iter()
        .map(|d| DriveUse { root: d.root.to_uppercase(), label: d.label, total: d.total, free: d.free, removable: d.removable, games: 0, game_ids: Vec::new() })
        .collect();
    // one install folder counts once (Fortnite and its add-ons share one)
    let mut counted = std::collections::HashSet::new();
    let mut sized: Vec<&crate::model::Game> = games.iter().filter(|g| g.installed && g.install_dir.is_some()).collect();
    sized.sort_by_key(|g| std::cmp::Reverse(g.size.unwrap_or(0)));
    for g in sized {
        let dir = g.install_dir.as_deref().unwrap_or("");
        let root = drive_of(dir);
        if let Some(d) = drives.iter_mut().find(|d| d.root == root) {
            d.game_ids.push(g.id.clone());
            if counted.insert(dir.to_lowercase()) {
                d.games += g.size.unwrap_or(0);
            }
        }
    }

    let mut extras = Vec::new();
    let (libs, root) = {
        let s = app.scan.read().unwrap();
        (s.steam_libs.clone(), s.steam_root.clone())
    };
    let name_of = |appid: &str| games.iter().find(|g| g.id == format!("steam:{appid}")).map(|g| g.name.clone());
    for lib in &libs {
        let apps = lib.join("steamapps");
        for (sub, label, group, clearable) in [("shadercache", "Shader cache", "Steam shader caches", true), ("workshop/content", "Workshop items", "Steam Workshop", false)] {
            let Ok(rd) = std::fs::read_dir(apps.join(sub)) else { continue };
            for e in rd.flatten() {
                let appid = e.file_name().to_string_lossy().into_owned();
                let bytes = win::dir_size(&e.path());
                if bytes < 1024 * 1024 {
                    continue;
                }
                extras.push(ExtraData {
                    id: format!("{sub}:{}", e.path().display()),
                    label: format!("{label}: {}", name_of(&appid).unwrap_or_else(|| format!("app {appid}"))),
                    group: group.into(),
                    path: e.path().to_string_lossy().into(),
                    bytes,
                    game: name_of(&appid).map(|_| format!("steam:{appid}")),
                    clearable,
                });
            }
        }
        for (sub, label, clearable) in [("downloading", "Unfinished downloads", false), ("temp", "Temporary files", true)] {
            let p = apps.join(sub);
            let bytes = win::dir_size(&p);
            if bytes > 0 {
                extras.push(ExtraData { id: format!("{sub}:{}", p.display()), label: format!("{label} ({})", lib.display()), group: "Steam".into(), path: p.to_string_lossy().into(), bytes, game: None, clearable });
            }
        }
    }
    let mut caches: Vec<(String, PathBuf)> = Vec::new();
    if let Some(r) = &root {
        caches.push(("Steam web cache".into(), r.join("appcache").join("httpcache")));
        caches.push(("Steam store page cache".into(), r.join("config").join("htmlcache")));
    }
    let local = crate::sources::local_app_data();
    if let Ok(rd) = std::fs::read_dir(local.join(r"EpicGamesLauncher\Saved")) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("webcache") {
                caches.push(("Epic Games web cache".into(), e.path()));
            }
        }
    }
    caches.push(("HoYoPlay cache".into(), crate::sources::app_data().join(r"Cognosphere\HYP\1_0\cache")));
    caches.push(("Lobby's art cache".into(), app.cache_dir.join("art")));
    for (label, p) in caches {
        let bytes = win::dir_size(&p);
        if bytes > 0 {
            extras.push(ExtraData { id: format!("cache:{}", p.display()), label, group: "Launcher caches".into(), path: p.to_string_lossy().into(), bytes, game: None, clearable: true });
        }
    }
    extras.sort_by_key(|e| std::cmp::Reverse(e.bytes));
    let s = Storage { drives, extras };
    *LAST.lock().unwrap() = Some(s.clone());
    s
}

static LAST: std::sync::Mutex<Option<Storage>> = std::sync::Mutex::new(None);

/// Empties a cache folder from the last scan (only ones marked safe to clear).
pub fn clear(path: &str) -> Result<u64, String> {
    let ok = LAST.lock().unwrap().as_ref().is_some_and(|s| s.extras.iter().any(|e| e.clearable && e.path == path));
    if !ok {
        return Err("That folder isn't one Lobby can clear.".into());
    }
    let p = Path::new(path);
    let before = win::dir_size(p);
    let rd = std::fs::read_dir(p).map_err(|e| e.to_string())?;
    for e in rd.flatten() {
        let ep = e.path();
        let _ = if ep.is_dir() { std::fs::remove_dir_all(&ep) } else { std::fs::remove_file(&ep) };
    }
    Ok(before.saturating_sub(win::dir_size(p)))
}
