//! The companion browser: a window of tabs with a game's pages (build planners, maps, wikis) that opens along with
//! the game. Lobby's own tab bar sits on top (the main page, in a web view labelled browser-bar) and each tab is a web view under it.
//! Pages from the web get no access to Lobby's commands. Also reads bookmark folders from installed browsers, so a
//! folder of links can become a game's pages.

use crate::library::App;
use crate::model::{BookmarkFolder, Link};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::window::WindowBuilder;
use tauri::{Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WindowEvent};

const BAR: f64 = 46.0;
const WINDOW: &str = "browser";

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub label: String,
    pub url: String,
    pub title: String,
    pub loading: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BrowserState {
    pub game: String,
    pub game_name: String,
    pub tabs: Vec<Tab>,
    pub active: usize,
}

static STATE: Mutex<Option<BrowserState>> = Mutex::new(None);
static NEXT: Mutex<u32> = Mutex::new(0);

pub fn state() -> BrowserState {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

fn send(app: &tauri::AppHandle) {
    let _ = app.emit_to(tauri::EventTarget::webview("browser-bar"), "browser", state());
}

fn page_bounds(win: &tauri::Window) -> (LogicalSize<f64>, LogicalSize<f64>) {
    let scale = win.scale_factor().unwrap_or(1.0);
    let size = win.inner_size().map(|s| s.to_logical::<f64>(scale)).unwrap_or(LogicalSize::new(1200.0, 820.0));
    (LogicalSize::new(size.width, BAR), LogicalSize::new(size.width, (size.height - BAR).max(1.0)))
}

/// Opens (or refills) the browser with a game's pages.
pub fn open(app: &Arc<App>, id: &str) -> Result<(), String> {
    let user = app.store.user(id);
    let name = app.game(id).map(|g| g.name).unwrap_or_default();
    if user.links.is_empty() {
        return Err("This game has no pages yet. Add some under Pages on its page.".into());
    }
    let handle = app.handle.clone();
    let win = match handle.get_window(WINDOW) {
        Some(w) => w,
        None => {
            let w = WindowBuilder::new(&handle, WINDOW)
                .title(format!("{name} · nogames"))
                .inner_size(1240.0, 860.0)
                .min_inner_size(520.0, 360.0)
                .build()
                .map_err(|e| e.to_string())?;
            let (bar, _) = page_bounds(&w);
            w.add_child(WebviewBuilder::new("browser-bar", WebviewUrl::default()), LogicalPosition::new(0.0, 0.0), bar).map_err(|e| e.to_string())?;
            let h2 = handle.clone();
            w.on_window_event(move |e| match e {
                WindowEvent::Resized(_) => relayout(&h2),
                WindowEvent::Destroyed => {
                    *STATE.lock().unwrap() = None;
                }
                _ => {}
            });
            w
        }
    };
    // a different game's pages replace what's open
    let old = STATE.lock().unwrap().take();
    if let Some(old) = old {
        for t in old.tabs {
            if let Some(v) = handle.get_webview(&t.label) {
                let _ = v.close();
            }
        }
    }
    *STATE.lock().unwrap() = Some(BrowserState { game: id.to_string(), game_name: name.clone(), tabs: Vec::new(), active: 0 });
    let _ = win.set_title(&format!("{name} · nogames"));
    for l in &user.links {
        add_tab(&handle, &l.url, &l.title)?;
    }
    activate(&handle, 0);
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    Ok(())
}

pub fn add_tab(handle: &tauri::AppHandle, url: &str, title: &str) -> Result<usize, String> {
    let win = handle.get_window(WINDOW).ok_or("The browser isn't open.")?;
    let parsed: url::Url = url.parse().map_err(|_| format!("{url} isn't a web address."))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only web pages open here.".into());
    }
    let label = {
        let mut n = NEXT.lock().unwrap();
        *n += 1;
        format!("browser-page-{}", *n)
    };
    let (_, page) = page_bounds(&win);
    let h_title = handle.clone();
    let h_load = handle.clone();
    let h_new = handle.clone();
    let l_title = label.clone();
    let l_load = label.clone();
    let builder = WebviewBuilder::new(&label, WebviewUrl::External(parsed))
        .on_document_title_changed(move |_, t| {
            if let Some(s) = STATE.lock().unwrap().as_mut() {
                if let Some(tab) = s.tabs.iter_mut().find(|x| x.label == l_title) {
                    tab.title = t;
                }
            }
            send(&h_title);
        })
        .on_page_load(move |_, p| {
            if let Some(s) = STATE.lock().unwrap().as_mut() {
                if let Some(tab) = s.tabs.iter_mut().find(|x| x.label == l_load) {
                    tab.url = p.url().to_string();
                    tab.loading = matches!(p.event(), PageLoadEvent::Started);
                }
            }
            send(&h_load);
        })
        .on_new_window(move |u, _| {
            // links that open a new window open as a tab here
            let h = h_new.clone();
            let url = u.to_string();
            let _ = h.clone().run_on_main_thread(move || {
                if let Ok(i) = add_tab(&h, &url, "") {
                    activate(&h, i);
                }
            });
            NewWindowResponse::Deny
        });
    let v = win.add_child(builder, LogicalPosition::new(0.0, BAR), page).map_err(|e| e.to_string())?;
    let _ = v.hide();
    let mut st = STATE.lock().unwrap();
    let s = st.get_or_insert_with(BrowserState::default);
    s.tabs.push(Tab { label, url: url.to_string(), title: title.to_string(), loading: true });
    let i = s.tabs.len() - 1;
    drop(st);
    send(handle);
    Ok(i)
}

pub fn activate(handle: &tauri::AppHandle, i: usize) {
    let tabs = {
        let mut st = STATE.lock().unwrap();
        let Some(s) = st.as_mut() else { return };
        if i >= s.tabs.len() {
            return;
        }
        s.active = i;
        s.tabs.clone()
    };
    for (n, t) in tabs.iter().enumerate() {
        if let Some(v) = handle.get_webview(&t.label) {
            let _ = if n == i { v.show() } else { v.hide() };
        }
    }
    relayout(handle);
    send(handle);
}

pub fn close_tab(handle: &tauri::AppHandle, i: usize) {
    let (label, left) = {
        let mut st = STATE.lock().unwrap();
        let Some(s) = st.as_mut() else { return };
        if i >= s.tabs.len() {
            return;
        }
        let t = s.tabs.remove(i);
        if s.active >= s.tabs.len() {
            s.active = s.tabs.len().saturating_sub(1);
        }
        (t.label, s.tabs.len())
    };
    if let Some(v) = handle.get_webview(&label) {
        let _ = v.close();
    }
    if left == 0 {
        if let Some(w) = handle.get_window(WINDOW) {
            let _ = w.close();
        }
        return;
    }
    let a = state().active;
    activate(handle, a);
}

/// back, forward, reload or external (opens the page in the default browser).
pub fn nav(handle: &tauri::AppHandle, what: &str) {
    let s = state();
    let Some(t) = s.tabs.get(s.active) else { return };
    let Some(v) = handle.get_webview(&t.label) else { return };
    match what {
        "back" => {
            let _ = v.eval("history.back()");
        }
        "forward" => {
            let _ = v.eval("history.forward()");
        }
        "reload" => {
            let _ = v.reload();
        }
        "external" => {
            let url = v.url().map(|u| u.to_string()).unwrap_or(t.url.clone());
            let _ = crate::win::shell_start(&url, "", None);
        }
        _ => {}
    }
}

fn relayout(handle: &tauri::AppHandle) {
    let Some(win) = handle.get_window(WINDOW) else { return };
    let (bar, page) = page_bounds(&win);
    if let Some(b) = handle.get_webview("browser-bar") {
        let _ = b.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = b.set_size(bar);
    }
    for t in state().tabs {
        if let Some(v) = handle.get_webview(&t.label) {
            let _ = v.set_position(LogicalPosition::new(0.0, BAR));
            let _ = v.set_size(page);
        }
    }
}

// ── bookmarks ──

/// Every bookmark folder with links in it, from Firefox and Chromium browsers (Chrome, Edge, Brave, Vivaldi, Opera).
pub fn bookmark_folders(tmp: &Path) -> Vec<BookmarkFolder> {
    let mut out = Vec::new();
    firefox(tmp, &mut out);
    let local = crate::sources::local_app_data();
    let roaming = crate::sources::app_data();
    for (name, dir) in [
        ("Chrome", local.join(r"Google\Chrome\User Data")),
        ("Edge", local.join(r"Microsoft\Edge\User Data")),
        ("Brave", local.join(r"BraveSoftware\Brave-Browser\User Data")),
        ("Vivaldi", local.join(r"Vivaldi\User Data")),
        ("Opera", roaming.join(r"Opera Software\Opera Stable")),
        ("Opera GX", roaming.join(r"Opera Software\Opera GX Stable")),
    ] {
        let mut files: Vec<PathBuf> = vec![dir.join("Bookmarks")];
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n == "Default" || n.starts_with("Profile ") {
                    files.push(e.path().join("Bookmarks"));
                }
            }
        }
        for f in files {
            let Some(j) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
            let Some(roots) = j.get("roots").and_then(|r| r.as_object()) else { continue };
            for (key, node) in roots {
                let top = match key.as_str() {
                    "bookmark_bar" => "Bookmarks bar",
                    "other" => "Other bookmarks",
                    "synced" => "Mobile bookmarks",
                    _ => continue,
                };
                chromium_walk(name, top, node, &mut out);
            }
        }
    }
    out
}

fn chromium_walk(browser: &str, path: &str, node: &serde_json::Value, out: &mut Vec<BookmarkFolder>) {
    let Some(children) = node.get("children").and_then(|c| c.as_array()) else { return };
    let links: Vec<Link> = children
        .iter()
        .filter(|c| c.get("type").and_then(|t| t.as_str()) == Some("url"))
        .filter_map(|c| Some(Link { title: c.get("name")?.as_str()?.to_string(), url: c.get("url")?.as_str()?.to_string() }))
        .filter(|l| l.url.starts_with("http"))
        .collect();
    if !links.is_empty() {
        out.push(BookmarkFolder { browser: browser.into(), path: path.into(), links });
    }
    for c in children {
        if c.get("type").and_then(|t| t.as_str()) == Some("folder") {
            let name = c.get("name").and_then(|n| n.as_str()).unwrap_or("");
            chromium_walk(browser, &format!("{path} › {name}"), c, out);
        }
    }
}

fn firefox(tmp: &Path, out: &mut Vec<BookmarkFolder>) {
    let profiles = crate::sources::app_data().join(r"Mozilla\Firefox\Profiles");
    let Ok(rd) = std::fs::read_dir(&profiles) else { return };
    let _ = std::fs::create_dir_all(tmp);
    for (n, e) in rd.flatten().enumerate() {
        let places = e.path().join("places.sqlite");
        if !places.exists() {
            continue;
        }
        // Firefox keeps the database locked while it runs: read a copy
        let copy = tmp.join(format!("places-{n}.sqlite"));
        if std::fs::copy(&places, &copy).is_err() {
            continue;
        }
        let _ = std::fs::copy(e.path().join("places.sqlite-wal"), tmp.join(format!("places-{n}.sqlite-wal")));
        let Ok(db) = rusqlite::Connection::open(&copy) else { continue };
        let mut folders: std::collections::HashMap<i64, (String, i64)> = std::collections::HashMap::new();
        if let Ok(mut q) = db.prepare("SELECT id, IFNULL(title, ''), IFNULL(parent, 0) FROM moz_bookmarks WHERE type = 2") {
            if let Ok(rows) = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) {
                for (id, t, p) in rows.flatten() {
                    folders.insert(id, (t, p));
                }
            }
        }
        let mut by_folder: std::collections::BTreeMap<i64, Vec<Link>> = std::collections::BTreeMap::new();
        if let Ok(mut q) = db.prepare("SELECT b.parent, IFNULL(b.title, ''), p.url FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1 ORDER BY b.position") {
            if let Ok(rows) = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))) {
                for (parent, title, url) in rows.flatten() {
                    if url.starts_with("http") {
                        by_folder.entry(parent).or_default().push(Link { title, url });
                    }
                }
            }
        }
        let name_of = |id: i64| -> String {
            let mut parts = Vec::new();
            let mut cur = id;
            for _ in 0..16 {
                let Some((t, p)) = folders.get(&cur) else { break };
                let t = match t.as_str() {
                    "toolbar" => "Toolbar",
                    "menu" => "Menu",
                    "unfiled" => "Other bookmarks",
                    "mobile" => "Mobile bookmarks",
                    "" => break,
                    other => other,
                };
                parts.push(t.to_string());
                cur = *p;
            }
            parts.reverse();
            parts.join(" › ")
        };
        for (folder, links) in by_folder {
            out.push(BookmarkFolder { browser: "Firefox".into(), path: name_of(folder), links });
        }
    }
}
