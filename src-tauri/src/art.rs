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

/// Changes when icons are made differently, so the window asks for them again instead of keeping old ones.
pub const ICON_REV: u32 = 2;
/// The cached icon's file name. Icons cached before ICON_REV 2 were Explorer's, padded out to a big square.
const ICON_FILE: &str = "icon-2.png";

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(15)).user_agent("nogames game launcher").build().unwrap_or_default())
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

fn is_picture(b: &[u8]) -> bool {
    b.starts_with(&[0xFF, 0xD8, 0xFF]) || sniff(b) != "image/jpeg"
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
        return icon_png(&p, &app.cache_dir.join("art").join(safe(id)).join(ICON_FILE)).await;
    };
    let cache = app.cache_dir.join("art").join(safe(id));
    // Modrinth instances are all Minecraft: past an instance's own icon they share Minecraft's art, looked up once
    let mc = found.source == "modrinth";
    let online = if mc { app.cache_dir.join("art").join("minecraft") } else { cache.clone() };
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
            return icon_png(&p, &cache.join(ICON_FILE)).await;
        }
        if let Ok(b) = std::fs::read(&p) {
            return Some((b, mime(&p)));
        }
    }
    // cached from before
    for ext in ["jpg", "png", "webp"] {
        let p = online.join(format!("{kind}.{ext}"));
        if let Ok(b) = std::fs::read(&p) {
            return Some((b, mime(&p)));
        }
    }
    // online: the stores' own pictures first (Steam, Epic, HoYoPlay), then SteamGridDB, which has art for nearly every
    // PC game. A miss is remembered for three days, so a game added later gets looked up again.
    let settings = app.store.settings();
    let _ = std::fs::remove_file(online.join(format!("{kind}.none")));
    let miss = online.join(format!("{kind}.miss"));
    let recent_miss = std::fs::metadata(&miss).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(3 * 86400));
    if settings.fetch_art && !recent_miss && kind != "icon" {
        let mut urls: Vec<String> = Vec::new();
        // the name the user gave it, when they renamed it, finds art the found name doesn't
        let name = if mc { "Minecraft".to_string() } else { user.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&found.name).to_string() };
        let steam_app = match found.steam_app {
            Some(a) => Some(a),
            None if !mc => match_steam(&app.cache_dir, &name).await,
            None => None,
        };
        if let Some(a) = steam_app {
            urls.extend(steam_asset_urls(&app.cache_dir, a, kind).await);
            urls.extend(steam::cdn_urls(a, kind, info.as_ref()));
        }
        if let Some(biz) = id.strip_prefix("hoyo:") {
            urls.extend(hoyo_art(&app.cache_dir, biz, kind).await);
        }
        if let Some(u) = found.art_urls.get(kind) {
            urls.push(u.clone());
        }
        let grid = if settings.steamgriddb_key.is_empty() { griddb_public(&name, kind).await } else { griddb(&settings.steamgriddb_key, &name, steam_app, kind).await };
        urls.extend(grid);
        let mut seen = std::collections::HashSet::new();
        for u in urls.iter().filter(|u| seen.insert(u.as_str())) {
            if let Some(b) = get(u).await {
                let ty = sniff(&b);
                let ext = match ty {
                    "image/png" => "png",
                    "image/webp" => "webp",
                    _ => "jpg",
                };
                let _ = std::fs::create_dir_all(&online);
                let _ = std::fs::write(online.join(format!("{kind}.{ext}")), &b);
                return Some((b, ty));
            }
        }
        let _ = std::fs::create_dir_all(&online);
        let _ = std::fs::write(&miss, b"");
    }
    // the program's own icon
    if kind == "icon" {
        let exe = found.exe.clone().or_else(|| match &found.launch {
            Some(crate::sources::Launch::Shell { target, .. }) => Some(PathBuf::from(target)).filter(|p| p.is_absolute() && p.exists()),
            _ => None,
        });
        if let Some(e) = exe {
            return icon_png(&e, &cache.join(ICON_FILE)).await;
        }
    }
    None
}

fn is_icon_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["ico", "exe", "lnk", "dll"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A program's or .ico's icon as a PNG, kept in the cache: its largest picture, with no empty border.
async fn icon_png(src: &Path, cached: &Path) -> Option<(Vec<u8>, &'static str)> {
    if let Ok(b) = std::fs::read(cached) {
        return Some((b, "image/png"));
    }
    let src = src.to_path_buf();
    let png = tauri::async_runtime::spawn_blocking(move || crate::win::icon_image(&src, 0)).await.ok()??;
    if let Some(d) = cached.parent() {
        let _ = std::fs::create_dir_all(d);
        let _ = std::fs::remove_file(d.join("icon.png"));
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

/// A name's words, lower case, with roman numerals as digits and filler words left out.
fn words(s: &str) -> std::collections::HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| !w.is_empty() && !["the", "a", "an", "of", "and", "tm", "edition"].contains(&w.as_str()))
        .map(|w| match w.as_str() {
            "ii" => "2".into(),
            "iii" => "3".into(),
            "iv" => "4".into(),
            "v" => "5".into(),
            "vi" => "6".into(),
            "vii" => "7".into(),
            "viii" => "8".into(),
            "ix" => "9".into(),
            "x" => "10".into(),
            _ => w,
        })
        .collect()
}

/// Whether two names are the same game: "Call of Duty - Modern Warfare 4" and "Call of Duty®: Modern Warfare® 4", or
/// "osu!(lazer)" and "osu!" (a note in brackets doesn't count), but not "Fortnite" and "Fortnite Festival".
fn same_game(a: &str, b: &str) -> bool {
    let bare = |s: &str| norm(s.split(['(', '[']).next().unwrap_or(s));
    if (!norm(a).is_empty() && norm(a) == norm(b)) || (!bare(a).is_empty() && bare(a) == bare(b)) {
        return true;
    }
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() || wb.is_empty() {
        return false;
    }
    wa.intersection(&wb).count() as f32 / wa.union(&wb).count() as f32 >= 0.75
}

/// The Steam app with this name, when the game is on Steam's store too (its art is the best there is). Tries the name,
/// then the part before a bracket, dash, or colon ("osu!(lazer)" finds osu!).
async fn match_steam(cache: &Path, name: &str) -> Option<u32> {
    let want = norm(name);
    if want.is_empty() {
        return None;
    }
    let file = cache.join("steam-names.json");
    let _ = std::fs::remove_file(cache.join("steam-match.json"));
    let mut map: std::collections::HashMap<String, Option<u32>> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if let Some(v) = map.get(&want) {
        return *v;
    }
    let short = name.split(['(', '[', ':', '-', '\u{2013}']).next().unwrap_or(name).trim().to_string();
    let mut terms = vec![name.to_string()];
    if !short.is_empty() && short != name {
        terms.push(short);
    }
    let mut hit = None;
    let mut asked = false;
    for term in terms {
        let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", url::form_urlencoded::byte_serialize(term.as_bytes()).collect::<String>());
        let Some(j) = (async { client().get(&url).send().await.ok()?.error_for_status().ok()?.json::<serde_json::Value>().await.ok() }).await else { continue };
        asked = true;
        hit = j.get("items").and_then(|i| i.as_array()).and_then(|items| {
            items.iter().find_map(|it| {
                let n = it.get("name")?.as_str()?;
                same_game(name, n).then(|| it.get("id")?.as_u64().map(|v| v as u32)).flatten()
            })
        });
        if hit.is_some() {
            break;
        }
    }
    if asked {
        map.insert(want, hit);
        let _ = std::fs::write(&file, serde_json::to_string(&map).unwrap_or_default());
    }
    hit
}

/// The addresses of a Steam game's pictures from Steam's store service. Games added to Steam lately keep them at hashed
/// addresses, which only this knows.
async fn steam_asset_urls(cache: &Path, appid: u32, kind: &str) -> Vec<String> {
    let file = cache.join("steam-assets").join(format!("{appid}.json"));
    let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(7 * 86400));
    let assets: Option<serde_json::Value> = if fresh {
        std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok())
    } else {
        let input = serde_json::json!({ "ids": [{ "appid": appid }], "context": { "language": "english", "country_code": "US" }, "data_request": { "include_assets": true } });
        let url = format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", url::form_urlencoded::byte_serialize(input.to_string().as_bytes()).collect::<String>());
        let got = async { client().get(&url).send().await.ok()?.error_for_status().ok()?.json::<serde_json::Value>().await.ok() }.await;
        let a = got.as_ref().and_then(|j| j.pointer("/response/store_items/0/assets")).cloned();
        if let Some(a) = &a {
            let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
            let _ = std::fs::write(&file, a.to_string());
        }
        a
    };
    let Some(a) = assets else { return Vec::new() };
    let Some(fmt) = a.get("asset_url_format").and_then(|f| f.as_str()) else { return Vec::new() };
    let keys: &[&str] = match kind {
        "cover" => &["library_capsule_2x", "library_capsule"],
        "hero" => &["library_hero", "library_hero_2x"],
        "logo" => &["library_logo", "library_logo_2x"],
        "header" => &["header", "header_2x"],
        _ => &[],
    };
    keys.iter()
        .filter_map(|k| a.get(*k).and_then(|v| v.as_str()))
        .map(|f| format!("https://shared.steamstatic.com/store_item_assets/{}", fmt.replace("${FILENAME}", f)))
        .collect()
}

/// Art from HoYoPlay's own game list.
async fn hoyo_art(cache: &Path, biz: &str, kind: &str) -> Vec<String> {
    let file = cache.join("hoyo-games.json");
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
async fn griddb(key: &str, name: &str, steam_app: Option<u32>, kind: &str) -> Option<String> {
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
    Some(j.pointer("/data/0/url")?.as_str()?.to_string())
}

/// SteamGridDB's public search, the one its own site uses, for games without a key set: the best voted picture of the
/// game whose name matches.
async fn griddb_public(name: &str, kind: &str) -> Option<String> {
    let (ty, dims): (&str, &[&str]) = match kind {
        "cover" => ("grid", &["600x900", "342x482", "660x930"]),
        "hero" => ("hero", &[]),
        "logo" => ("logo", &[]),
        "header" => ("grid", &["460x215", "920x430"]),
        _ => return None,
    };
    let term = url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>();
    let j: serde_json::Value = client().get(format!("https://www.steamgriddb.com/api/public/search/autocomplete?term={term}")).send().await.ok()?.json().await.ok()?;
    let gid = j.get("data")?.as_array()?.iter().find(|g| g.get("name").and_then(|n| n.as_str()).is_some_and(|n| same_game(name, n)))?.get("id")?.as_u64()?;
    let mut body = serde_json::json!({ "asset_type": ty, "game_id": [gid], "order": "score_desc", "page": 0, "limit": 1, "static": true, "animated": false, "nsfw": "false", "humor": "false", "epilepsy": "false" });
    if !dims.is_empty() {
        body["dimensions"] = serde_json::json!(dims);
    }
    let j: serde_json::Value = client().post("https://www.steamgriddb.com/api/public/search/assets").json(&body).send().await.ok()?.json().await.ok()?;
    Some(j.pointer("/data/assets/0/url")?.as_str()?.to_string())
}

/// Saves art the user picked (a file or a web address) and returns the file name in the art folder.
pub async fn save_user_art(app: &App, id: &str, kind: &str, from: &str) -> Result<String, String> {
    if !KINDS.contains(&kind) {
        return Err("Unknown kind of art.".into());
    }
    // a picture pasted or dropped into the window comes as a data: address
    let bytes = if let Some(data) = from.strip_prefix("data:") {
        use base64::Engine as _;
        let b64 = data.split_once(";base64,").map(|(_, b)| b).ok_or("Couldn't read that picture.")?;
        base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| "Couldn't read that picture.")?
    } else if from.starts_with("http://") || from.starts_with("https://") {
        get(from).await.ok_or("Couldn't download that picture.")?
    } else {
        std::fs::read(from).map_err(|e| format!("Couldn't read that file: {e}"))?
    };
    if !is_picture(&bytes) {
        return Err("That isn't a picture nogames can show. PNG, JPEG, WebP, and GIF work.".into());
    }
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

#[cfg(test)]
mod tests {
    use super::same_game;

    #[test]
    fn names_match() {
        assert!(same_game("Call of Duty - Modern Warfare 4", "Call of Duty®: Modern Warfare® 4"));
        assert!(same_game("Arknights: Endfield", "Arknights: Endfield"));
        assert!(same_game("osu!(lazer)", "osu!"));
        assert!(same_game("Grand Theft Auto V", "Grand Theft Auto 5"));
        assert!(!same_game("Fortnite", "Fortnite Festival"));
        assert!(!same_game("Fortnite", "Fortnite: The Rift Modded Server"));
        assert!(!same_game("Roblox Studio", "Studio Tycoon"));
    }
}
