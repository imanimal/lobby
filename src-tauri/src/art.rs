//! Game art for the window, served at http://art.localhost/<kind>/<game id> (kinds: cover, hero, logo, header,
//! icon; also avatar/<SteamID64>).
//!
//! Looked for in this order: art the user picked, art on disk (Steam's own library cache and custom grid art, the
//! launcher's icon), Lobby's cache, then online (Steam's store for Steam games and for other games that are on
//! Steam's store too, HoYoPlay's game list, SteamGridDB with the user's key). Icons fall back to the program's own.
//! A miss online is remembered for a week so the same lookup isn't repeated on every start.

use crate::library::App;
use crate::steam;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::http::{Request, Response};

pub const KINDS: &[&str] = &["cover", "hero", "logo", "header", "icon"];

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(15)).user_agent("Lobby game launcher").build().unwrap_or_default())
}

pub fn safe(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn mime(p: &Path) -> &'static str {
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        _ => "image/jpeg",
    }
}

fn sniff(b: &[u8]) -> &'static str {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if b.len() > 12 && &b[8..12] == b"WEBP" {
        "image/webp"
    } else if b.starts_with(b"GIF") {
        "image/gif"
    } else {
        "image/jpeg"
    }
}

pub async fn respond(app: Arc<App>, req: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = req.uri().path().trim_start_matches('/').to_string();
    let (kind, id) = path.split_once('/').unwrap_or(("", ""));
    let id = url::form_urlencoded::parse(format!("x={id}").as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or_default();
    let kind = kind.to_string();
    match find(&app, &kind, &id).await {
        Some((bytes, ty)) => Response::builder()
            .header("Content-Type", ty)
            .header("Cache-Control", "max-age=31536000")
            .header("Access-Control-Allow-Origin", "*")
            .body(bytes)
            .unwrap_or_default(),
        None => Response::builder().status(404).header("Access-Control-Allow-Origin", "*").body(Vec::new()).unwrap_or_default(),
    }
}

async fn find(app: &Arc<App>, kind: &str, id: &str) -> Option<(Vec<u8>, &'static str)> {
    if kind == "avatar" {
        let root = app.scan.read().unwrap().steam_root.clone()?;
        let p = steam::avatar(&root, id)?;
        return Some((std::fs::read(&p).ok()?, "image/png"));
    }
    if !KINDS.contains(&kind) {
        return None;
    }
    // what the user picked
    let user = app.store.user(id);
    if let Some(file) = user.art.get(kind) {
        let p = app.data_dir.join("art").join(file);
        if let Ok(b) = std::fs::read(&p) {
            return Some((b, mime(&p)));
        }
    }
    let Some(found) = app.found.read().unwrap().get(id).cloned() else {
        // a shortcut offered in Add games: its icon
        if kind != "icon" {
            return None;
        }
        let c = app.scan.read().unwrap().candidates.iter().find(|c| c.id == id).cloned()?;
        let src = if c.icon.is_empty() { c.target.clone() } else { c.icon.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).map(|(p, _)| p.to_string()).unwrap_or(c.icon.clone()) };
        let p = PathBuf::from(crate::win::expand_env(&src));
        return icon_png(&p, &app.cache_dir.join("art").join(safe(id)).join("icon.png")).await;
    };
    let cache = app.cache_dir.join("art").join(safe(id));
    // on disk
    let mut local: Option<PathBuf> = found.art.get(kind).cloned();
    let (root, ids32, info) = {
        let scan = app.scan.read().unwrap();
        (scan.steam_root.clone(), scan.accounts.iter().map(|a| a.id32).collect::<Vec<_>>(), found.steam_app.and_then(|a| scan.appinfo.get(&a).cloned()))
    };
    if local.is_none() {
        if let (Some(root), Some(appid)) = (&root, found.steam_app) {
            local = steam::local_art(root, &ids32, appid, kind);
            if local.is_none() && kind == "icon" {
                local = info.as_ref().and_then(|i| i.icon.as_deref()).and_then(|h| steam::client_icon(root, h));
            }
        }
    }
    if let Some(p) = local {
        if is_icon_file(&p) {
            return icon_png(&p, &cache.join("icon.png")).await;
        }
        if let Ok(b) = std::fs::read(&p) {
            return Some((b, mime(&p)));
        }
    }
    // cached from before
    for ext in ["jpg", "png", "webp"] {
        let p = cache.join(format!("{kind}.{ext}"));
        if let Ok(b) = std::fs::read(&p) {
            return Some((b, mime(&p)));
        }
    }
    // online
    let settings = app.store.settings();
    let miss = cache.join(format!("{kind}.none"));
    let recent_miss = std::fs::metadata(&miss).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(7 * 86400));
    if settings.fetch_art && !recent_miss && kind != "icon" {
        let mut urls: Vec<String> = Vec::new();
        let steam_app = match found.steam_app {
            Some(a) => Some(a),
            None if found.source != "modrinth" => match_steam(app, &found.name).await,
            None => None,
        };
        if let Some(a) = steam_app {
            urls.extend(steam::cdn_urls(a, kind, info.as_ref()));
        }
        if let Some(biz) = id.strip_prefix("hoyo:") {
            urls.extend(hoyo_art(app, biz, kind).await);
        }
        if let Some(u) = found.art_urls.get(kind) {
            urls.push(u.clone());
        }
        for u in &urls {
            if let Some(b) = get(u).await {
                let ty = sniff(&b);
                let ext = match ty {
                    "image/png" => "png",
                    "image/webp" => "webp",
                    _ => "jpg",
                };
                let _ = std::fs::create_dir_all(&cache);
                let _ = std::fs::write(cache.join(format!("{kind}.{ext}")), &b);
                return Some((b, ty));
            }
        }
        if !settings.steamgriddb_key.is_empty() && found.source != "modrinth" {
            if let Some(b) = griddb(&settings.steamgriddb_key, &found.name, steam_app, kind).await {
                let ty = sniff(&b);
                let _ = std::fs::create_dir_all(&cache);
                let _ = std::fs::write(cache.join(format!("{kind}.{}", if ty == "image/png" { "png" } else { "jpg" })), &b);
                return Some((b, ty));
            }
        }
        let _ = std::fs::create_dir_all(&cache);
        let _ = std::fs::write(&miss, b"");
    }
    // the program's own icon
    if kind == "icon" {
        let exe = found.exe.clone().or_else(|| match &found.launch {
            Some(crate::sources::Launch::Shell { target, .. }) => Some(PathBuf::from(target)).filter(|p| p.is_absolute() && p.exists()),
            _ => None,
        });
        if let Some(e) = exe {
            return icon_png(&e, &cache.join("icon.png")).await;
        }
    }
    None
}

fn is_icon_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["ico", "exe", "lnk", "dll"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A program's or .ico's icon as a PNG, kept in the cache.
async fn icon_png(src: &Path, cached: &Path) -> Option<(Vec<u8>, &'static str)> {
    if let Ok(b) = std::fs::read(cached) {
        return Some((b, "image/png"));
    }
    let src = src.to_path_buf();
    let png = tauri::async_runtime::spawn_blocking(move || crate::win::file_icon_png(&src, 256)).await.ok()??;
    if let Some(d) = cached.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(cached, &png);
    Some((png, "image/png"))
}

async fn get(url: &str) -> Option<Vec<u8>> {
    let r = client().get(url).send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    let ty = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if !ty.starts_with("image/") && !ty.is_empty() && !ty.contains("octet-stream") {
        return None;
    }
    let b = r.bytes().await.ok()?;
    (b.len() > 64).then(|| b.to_vec())
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The Steam app with this name, when the game is on Steam's store too (its art is the best there is).
pub async fn match_steam(app: &App, name: &str) -> Option<u32> {
    let want = norm(name);
    if want.is_empty() {
        return None;
    }
    let file = app.cache_dir.join("steam-match.json");
    let mut map: std::collections::HashMap<String, Option<u32>> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some(v) = map.get(&want) {
        return *v;
    }
    let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>());
    let r = client().get(&url).send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    let j: serde_json::Value = r.json().await.ok()?;
    let hit = j.get("items").and_then(|i| i.as_array()).and_then(|items| {
        items.iter().find_map(|it| {
            let n = it.get("name")?.as_str()?;
            (norm(n) == want).then(|| it.get("id")?.as_u64().map(|v| v as u32)).flatten()
        })
    });
    map.insert(want, hit);
    let _ = std::fs::write(&file, serde_json::to_string(&map).unwrap_or_default());
    hit
}

/// Art from HoYoPlay's own game list.
async fn hoyo_art(app: &App, biz: &str, kind: &str) -> Vec<String> {
    let file = app.cache_dir.join("hoyo-games.json");
    let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(86400));
    let json: Option<serde_json::Value> = if fresh {
        std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok())
    } else {
        let mut got = None;
        for url in [
            "https://sg-hyp-api.hoyoverse.com/hyp/hyp-connect/api/getGames?launcher_id=VYTpXlbWo8&language=en-us",
            "https://hyp-api.mihoyo.com/hyp/hyp-connect/api/getGames?launcher_id=jGHBHlcOq1&language=zh-cn",
        ] {
            if let Ok(r) = client().get(url).send().await {
                if let Ok(j) = r.json::<serde_json::Value>().await {
                    if j.pointer("/data/games").is_some() {
                        let _ = std::fs::write(&file, j.to_string());
                        got = Some(j);
                        break;
                    }
                }
            }
        }
        got
    };
    let Some(json) = json else { return Vec::new() };
    let Some(games) = json.pointer("/data/games").and_then(|g| g.as_array()) else { return Vec::new() };
    let Some(g) = games.iter().find(|g| g.get("biz").and_then(|b| b.as_str()) == Some(biz)) else { return Vec::new() };
    let pick = |k: &str| g.pointer(&format!("/display/{k}/url")).and_then(|u| u.as_str()).filter(|u| !u.is_empty()).map(str::to_string);
    match kind {
        "cover" | "hero" | "header" => pick("background").into_iter().chain(pick("thumbnail")).collect(),
        "logo" => pick("logo").into_iter().collect(),
        _ => Vec::new(),
    }
}

/// SteamGridDB, with the user's own key.
async fn griddb(key: &str, name: &str, steam_app: Option<u32>, kind: &str) -> Option<Vec<u8>> {
    let auth = format!("Bearer {key}");
    let gid = match steam_app {
        Some(a) => {
            let j: serde_json::Value = client().get(format!("https://www.steamgriddb.com/api/v2/games/steam/{a}")).header("Authorization", &auth).send().await.ok()?.json().await.ok()?;
            j.pointer("/data/id")?.as_u64()?
        }
        None => {
            let term = url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>();
            let j: serde_json::Value = client().get(format!("https://www.steamgriddb.com/api/v2/search/autocomplete/{term}")).header("Authorization", &auth).send().await.ok()?.json().await.ok()?;
            j.pointer("/data/0/id")?.as_u64()?
        }
    };
    let path = match kind {
        "cover" => format!("grids/game/{gid}?dimensions=600x900,342x482,660x930"),
        "hero" => format!("heroes/game/{gid}"),
        "logo" => format!("logos/game/{gid}"),
        "header" => format!("grids/game/{gid}?dimensions=460x215,920x430"),
        _ => return None,
    };
    let j: serde_json::Value = client().get(format!("https://www.steamgriddb.com/api/v2/{path}")).header("Authorization", &auth).send().await.ok()?.json().await.ok()?;
    let url = j.pointer("/data/0/url")?.as_str()?.to_string();
    get(&url).await
}

/// Saves art the user picked (a file or a web address) and returns the file name in the art folder.
pub async fn save_user_art(app: &App, id: &str, kind: &str, from: &str) -> Result<String, String> {
    if !KINDS.contains(&kind) {
        return Err("Unknown kind of art.".into());
    }
    let bytes = if from.starts_with("http://") || from.starts_with("https://") {
        get(from).await.ok_or("Couldn't download that picture.")?
    } else {
        std::fs::read(from).map_err(|e| format!("Couldn't read that file: {e}"))?
    };
    let ext = match sniff(&bytes) {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    };
    let dir = app.data_dir.join("art");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!("{}-{kind}-{}.{ext}", safe(id), crate::model::now());
    std::fs::write(dir.join(&name), &bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Forgets cached and missed art for a game, so the next look fetches it again.
pub fn forget(app: &App, id: &str) {
    let _ = std::fs::remove_dir_all(app.cache_dir.join("art").join(safe(id)));
}
