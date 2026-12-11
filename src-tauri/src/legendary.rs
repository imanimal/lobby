//! Epic games without the Epic launcher, through legendary (https://github.com/legendary-gl/legendary, GPL-3.0).
//!
//! nogames doesn't ship legendary. The first sign-in downloads its official Windows build from GitHub, checks it
//! against the SHA-256 below, and keeps it in %LOCALAPPDATA%\nogames\legendary. Every run gets a settings folder of
//! its own (LEGENDARY_CONFIG_PATH), so a copy of legendary set up by hand stays as it was, and starts with no console
//! window. Updates report their progress from legendary's log as it prints it.
//!
//! The Epic launcher's files stay as they are. legendary reads and writes them under %ProgramData% (its uninstall
//! deletes the launcher's record of a game it took in), so every run gets %ProgramData% pointed at a folder of
//! nogames' own. To take in the games the launcher installed, that folder holds copies of the launcher's files for the
//! games legendary doesn't have yet, with MainGameAppName filled in (`egl-sync` skips a game whose file leaves it
//! blank, and Fortnite's does). A game egl-sync still leaves out comes in with `import`, which works without the
//! launcher's file but makes legendary check every file before its first update.
//!
//! Every game the account owns shows in the library (`list --json`, kept in owned.json). One that isn't installed
//! installs with `install`, in the same one-at-a-time queue as updates.

use crate::library::App;
use crate::model::Status;
use crate::sources::{self, Found, Launch};
use crate::win;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// The legendary build nogames uses, and the SHA-256 GitHub lists for it.
pub const VERSION: &str = "0.21.1";
const URL: &str = "https://github.com/legendary-gl/legendary/releases/download/0.21.1/legendary_windows_x64.exe";
const SHA256: &str = "6be77857dc0a6dd33ea7442ce8b5291944ec6da53757f81ca95b57ce794baf5b";

/// Epic's sign-in page, which then opens the page that hands out an authorization code for the client id legendary
/// uses (legendary.gl/epiclogin redirects to this same address).
const LOGIN_URL: &str = "https://www.epicgames.com/id/login?redirectUrl=https%3A%2F%2Fwww.epicgames.com%2Fid%2Fapi%2Fredirect%3FclientId%3D34a02cf8f4414e29b15921876da36f9a%26responseType%3Dcode";
const LOGIN_WINDOW: &str = "epic-login";
/// The sign-in window hands the code back by going to this address, which nogames stops before it loads.
const SENTINEL: &str = "nogames.invalid";
/// Runs on Epic's code page (plain JSON): reads the code and goes to the sentinel address with it.
const READ_CODE: &str = r#"(() => {
  let code = "";
  try { code = JSON.parse(document.body.innerText).authorizationCode || ""; } catch (e) {}
  location.replace("https://nogames.invalid/epic?code=" + encodeURIComponent(code));
})();"#;

/// legendary lets one run at a time change its list of installed games (sign-in, taking games in, updates).
static WRITE: Mutex<()> = Mutex::new(());
static REFRESHING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct State {
    account: Option<String>,
    busy: Option<&'static str>,
    /// legendary's installed games (no DLC), by app name.
    installed: HashMap<String, Inst>,
    /// Every game the account owns, from the last `list --json`.
    owned: Vec<Owned>,
    /// Games with a newer version on Epic.
    updates: HashSet<String>,
    /// Updates waiting or running, with how far they are.
    jobs: HashMap<String, Status>,
    /// Installs waiting in the queue, with the folder each goes in.
    installs: HashMap<String, PathBuf>,
    queue: VecDeque<String>,
    working: bool,
}

/// A game in legendary's installed.json.
#[derive(Clone, PartialEq)]
struct Inst {
    version: String,
    title: String,
    dir: PathBuf,
    exe: String,
    size: u64,
}

/// A game the Epic account owns, with its pictures by type.
#[derive(Clone, Serialize, Deserialize)]
struct Owned {
    app: String,
    title: String,
    images: Vec<(String, String)>,
}

/// The Epic account as the Accounts page shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub signed_in: bool,
    pub name: Option<String>,
    /// "download" (getting legendary), "web" (Epic's sign-in window is open), "signin", "adopt" (taking in the Epic
    /// launcher's games), "check" (looking for updates).
    pub busy: Option<String>,
    /// Library ids of the Epic games legendary updates and starts.
    pub games: Vec<String>,
    /// How many games the account owns.
    pub owned: usize,
    pub version: String,
}

fn home() -> PathBuf {
    sources::local_app_data().join("nogames").join("legendary")
}

fn exe_path() -> PathBuf {
    home().join("legendary.exe")
}

fn config_dir() -> PathBuf {
    home().join("config")
}

/// What legendary sees as %ProgramData%, so it never writes the Epic launcher's own files.
fn egl_root() -> PathBuf {
    home().join("egl")
}

// ── getting legendary ──

/// Downloads legendary.exe the first time it's needed, and checks the copy on disk once per run.
async fn ensure(app: &App) -> Result<(), String> {
    static CHECKED: OnceLock<tokio::sync::Mutex<bool>> = OnceLock::new();
    let mut checked = CHECKED.get_or_init(|| tokio::sync::Mutex::new(false)).lock().await;
    let exe = exe_path();
    if *checked && exe.exists() {
        return Ok(());
    }
    if sha256(&exe).as_deref() != Some(SHA256) {
        set_busy(app, Some("download"));
        let r = download(&exe).await;
        set_busy(app, None);
        r?;
    }
    *checked = true;
    Ok(())
}

async fn download(to: &Path) -> Result<(), String> {
    let dir = home();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    let client = reqwest::Client::builder().user_agent("nogames").timeout(Duration::from_secs(600)).build().map_err(|e| e.to_string())?;
    let res = client.get(URL).send().await.map_err(|e| format!("Couldn't download legendary: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("GitHub answered {} when nogames asked for legendary.", res.status()));
    }
    let bytes = res.bytes().await.map_err(|e| format!("Couldn't download legendary: {e}"))?;
    let part = dir.join("legendary.exe.part");
    std::fs::write(&part, &bytes).map_err(|e| format!("Couldn't save legendary: {e}"))?;
    if sha256(&part).as_deref() != Some(SHA256) {
        let _ = std::fs::remove_file(&part);
        return Err("The legendary download didn't match the copy nogames expects, so it wasn't kept. Try again later.".into());
    }
    std::fs::rename(&part, to).map_err(|e| format!("Couldn't put legendary in place: {e}"))
}

fn sha256(p: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(p).ok()?;
    Some(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

// ── running it ──

fn legendary<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>) -> Command {
    let mut c = Command::new(exe_path());
    c.args(args)
        .env("LEGENDARY_CONFIG_PATH", config_dir())
        .env("ProgramData", egl_root())
        .current_dir(home())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    c
}

struct Ran {
    ok: bool,
    out: String,
    log: String,
}

fn run<S: AsRef<OsStr>>(args: impl IntoIterator<Item = S>) -> Result<Ran, String> {
    let o = legendary(args).output().map_err(|e| format!("Couldn't start legendary: {e}"))?;
    Ok(Ran { ok: o.status.success(), out: String::from_utf8_lossy(&o.stdout).into_owned(), log: String::from_utf8_lossy(&o.stderr).into_owned() })
}

/// Runs legendary and hands each line it prints (log and output, split at line ends and carriage returns) to `each`
/// as it comes. True when legendary ended without an error code.
fn stream(args: &[&str], mut each: impl FnMut(&str)) -> Result<bool, String> {
    let mut child = legendary(args).spawn().map_err(|e| format!("Couldn't start legendary: {e}"))?;
    let (tx, rx) = mpsc::channel();
    if let Some(o) = child.stdout.take() {
        lines_of(o, tx.clone());
    }
    if let Some(e) = child.stderr.take() {
        lines_of(e, tx.clone());
    }
    drop(tx);
    for line in rx {
        each(&line);
    }
    Ok(child.wait().map(|s| s.success()).unwrap_or(false))
}

fn lines_of(mut pipe: impl Read + Send + 'static, tx: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        loop {
            let n = match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for &b in &buf[..n] {
                if b == b'\n' || b == b'\r' {
                    if !line.is_empty() {
                        let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    }
                } else {
                    line.push(b);
                }
            }
        }
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });
}

/// What went wrong, in legendary's words: its last error, or the last line of a crash.
fn complaint(log: &str) -> Option<String> {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines
        .iter()
        .rev()
        .find_map(|l| ["] ERROR: ", "] CRITICAL: "].iter().find_map(|m| l.split_once(m).map(|(_, t)| t.to_string())))
        .or_else(|| lines.iter().any(|l| l.starts_with("Traceback")).then(|| lines.last().map(|l| l.to_string())).flatten())
}

// ── what legendary knows ──

fn read_json(name: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(config_dir().join(name)).ok()?).ok()
}

fn read_account() -> Option<String> {
    read_json("user.json")?.get("displayName")?.as_str().map(str::to_string)
}

fn read_installed() -> HashMap<String, Inst> {
    let Some(serde_json::Value::Object(games)) = read_json("installed.json") else { return HashMap::new() };
    games
        .into_iter()
        .filter(|(_, g)| g.get("is_dlc").and_then(|d| d.as_bool()) != Some(true))
        .map(|(name, g)| {
            let s = |k: &str| g.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let size = g.get("install_size").and_then(|v| v.as_u64()).unwrap_or(0);
            (name, Inst { version: s("version"), title: s("title"), dir: PathBuf::from(s("install_path")), exe: s("executable"), size })
        })
        .collect()
}

fn version_of(installed: &HashMap<String, Inst>, name: &str) -> Option<String> {
    installed.get(name).map(|i| i.version.clone())
}

fn owned_path() -> PathBuf {
    home().join("owned.json")
}

fn read_owned() -> Vec<Owned> {
    std::fs::read_to_string(owned_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Asks Epic for every game the account owns (`list --json` leaves out DLC, Unreal Engine, and games that activate in
/// another store). It also brings legendary's own list of the account's games up to date, which egl-sync reads.
fn fetch_owned(app: &App) {
    let Ok(r) = run(["list", "--json"]) else { return };
    let text = r.out.trim();
    let Some(list) = text.find('[').and_then(|i| serde_json::from_str::<Vec<serde_json::Value>>(&text[i..]).ok()) else { return };
    let owned: Vec<Owned> = list
        .iter()
        .filter_map(|g| {
            let images = g
                .pointer("/metadata/keyImages")
                .and_then(|k| k.as_array())
                .map(|a| a.iter().filter_map(|k| Some((k.get("type")?.as_str()?.to_string(), k.get("url")?.as_str()?.to_string()))).collect())
                .unwrap_or_default();
            Some(Owned { app: g.get("app_name")?.as_str()?.to_string(), title: g.get("app_title")?.as_str()?.to_string(), images })
        })
        .collect();
    let _ = std::fs::write(owned_path(), serde_json::to_string(&owned).unwrap_or_default());
    app.epic.lock().unwrap().owned = owned;
}

/// A game the Epic launcher installed, from its manifest.
struct EglGame {
    /// The launcher's .item file.
    item: PathBuf,
    app: String,
    version: String,
    dir: PathBuf,
    incomplete: bool,
}

fn egl_games() -> Vec<EglGame> {
    let Ok(rd) = std::fs::read_dir(sources::epic_manifests()) else { return Vec::new() };
    rd.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item")))
        .filter_map(|e| {
            let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?;
            let s = |k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let (app, main) = (s("AppName"), s("MainGameAppName"));
            // add-ons and DLC live in their game's folder and have no program of their own
            if app.is_empty() || (!main.is_empty() && main != app) || s("LaunchExecutable").is_empty() {
                return None;
            }
            let incomplete = j.get("bIsIncompleteInstall").and_then(|v| v.as_bool()) == Some(true);
            Some(EglGame { item: e.path(), version: s("AppVersionString"), dir: PathBuf::from(s("InstallLocation")), incomplete, app })
        })
        .collect()
}

/// The Epic launcher's version of each game when legendary last agreed with it or last updated the game. When the
/// launcher's version moves on from this, the launcher changed the game's files itself.
fn read_seen() -> HashMap<String, String> {
    std::fs::read_to_string(home().join("egl-versions.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn write_seen(seen: &HashMap<String, String>) {
    let _ = std::fs::write(home().join("egl-versions.json"), serde_json::to_string_pretty(seen).unwrap_or_default());
}

// ── state and events ──

pub fn account(app: &App) -> Account {
    let s = app.epic.lock().unwrap();
    let mut games: Vec<String> = if s.account.is_some() { s.installed.keys().map(|n| format!("epic:{n}")).collect() } else { Vec::new() };
    games.sort();
    let owned = if s.account.is_some() { s.owned.len() } else { 0 };
    Account { signed_in: s.account.is_some(), name: s.account.clone(), busy: s.busy.map(str::to_string), games, owned, version: VERSION.into() }
}

fn send(app: &App) {
    app.emit("epic", account(app));
}

fn set_busy(app: &App, busy: Option<&'static str>) {
    app.epic.lock().unwrap().busy = busy;
    send(app);
}

/// Reads what legendary already knows, before the library is first put together.
pub fn load(app: &App) {
    if !exe_path().exists() {
        return;
    }
    let mut s = app.epic.lock().unwrap();
    s.account = read_account();
    s.installed = read_installed();
    s.owned = read_owned();
}

/// Takes in new installs and looks for updates when nogames starts, then every six hours, since nothing tells nogames
/// when Epic publishes an update.
pub fn start(app: Arc<App>) {
    std::thread::spawn(move || loop {
        if app.epic.lock().unwrap().account.is_some() {
            if let Err(e) = refresh(&app) {
                app.emit("notice", e);
            }
        }
        std::thread::sleep(Duration::from_secs(6 * 60 * 60));
    });
}

/// The library id's app name, when legendary is signed in and has that game.
pub fn manages(app: &App, id: &str) -> Option<String> {
    let name = id.strip_prefix("epic:")?;
    let s = app.epic.lock().unwrap();
    (s.account.is_some() && s.installed.contains_key(name)).then(|| name.to_string())
}

/// Puts legendary's view of the Epic games into the library: the games it installed itself, the account's games that
/// aren't installed, and each game's running update, waiting one, or the version it has.
pub fn overlay(app: &App, all: &mut Vec<Found>) {
    let s = app.epic.lock().unwrap();
    if s.account.is_some() {
        let ids: HashSet<String> = all.iter().map(|f| f.id.clone()).collect();
        // the same game installed through its own launcher (Star Rail through HoYoPlay) needs no second card
        let names: HashSet<String> = all.iter().filter(|f| f.installed).map(|f| crate::library::name_key(&f.name)).collect();
        let art = |name: &str| s.owned.iter().find(|o| o.app == name).map(|o| sources::epic_art(&o.images)).unwrap_or_default();
        // a game whose folder is gone was removed some other way (the Epic launcher uninstalled one legendary took in)
        let present = |name: &str| s.installed.get(name).is_some_and(|i| i.dir.is_dir());
        // installed through legendary, so the Epic launcher has no file for them, and legendary removes them
        for (name, i) in s.installed.iter().filter(|(n, _)| !ids.contains(&format!("epic:{n}")) && present(n)) {
            let mut f = Found::new(format!("epic:{name}"), "epic", i.title.clone());
            let exe = i.dir.join(i.exe.trim_start_matches('/').replace('/', "\\"));
            f.exe = exe.exists().then(|| exe.clone());
            f.launch = Some(Launch::Shell { target: exe.to_string_lossy().into_owned(), args: String::new(), dir: Some(i.dir.clone()) });
            f.dir = Some(i.dir.clone());
            f.size = Some(i.size).filter(|n| *n > 0);
            f.launcher = Some("Epic Games".into());
            f.detail = Some(format!("Version {}", i.version));
            f.art_urls = art(name);
            f.uninstall = Some(sources::Uninstall::Legendary);
            all.push(f);
        }
        for o in &s.owned {
            let id = format!("epic:{}", o.app);
            if ids.contains(&id) || present(&o.app) || names.contains(&crate::library::name_key(&o.title)) {
                continue;
            }
            let mut f = Found::new(id, "epic", o.title.clone());
            f.installed = false;
            f.launcher = Some("Epic Games".into());
            f.art_urls = sources::epic_art(&o.images);
            all.push(f);
        }
    }
    for f in all.iter_mut().filter(|f| f.source == "epic") {
        let Some(name) = f.id.strip_prefix("epic:") else { continue };
        if let Some(job) = s.jobs.get(name) {
            f.status = Some(job.clone());
        }
        if s.account.is_none() {
            continue;
        }
        // the Epic launcher installing it comes first
        if f.status.is_none() && s.updates.contains(name) {
            f.status = Some(Status { state: "update".into(), ..Default::default() });
        }
        if let Some(v) = s.installed.get(name).map(|i| &i.version).filter(|v| !v.is_empty()) {
            f.detail = Some(format!("Version {v}"));
        }
    }
}

// ── signing in and out ──

/// Signs in with the Epic launcher's saved sign-in. The launcher is signed out afterwards: Epic's refresh tokens
/// work once.
pub async fn sign_in_import(app: Arc<App>) -> Result<Account, String> {
    ensure(&app).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let r = {
            let _w = WRITE.lock().unwrap();
            set_busy(&app, Some("signin"));
            run(["auth", "--import"])
        };
        let none = r.as_ref().is_ok_and(|r| r.log.contains("No EGS login session") || r.log.contains("no longer be valid"));
        signed_in(&app, r).map_err(|e| if none { "The Epic launcher isn't signed in on this PC. Use Sign in to Epic instead.".into() } else { e })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens Epic's sign-in page in a window of its own. It has no access to nogames; once Epic shows the code, the page
/// is sent to the sentinel address, and nogames takes the code from there and closes the window.
pub async fn sign_in_web(app: Arc<App>) -> Result<(), String> {
    ensure(&app).await?;
    if let Some(w) = app.handle.get_webview_window(LOGIN_WINDOW) {
        let _ = w.set_focus();
        return Ok(());
    }
    let url: url::Url = LOGIN_URL.parse().map_err(|_| "Epic's sign-in address is broken.")?;
    let a = app.clone();
    let w = WebviewWindowBuilder::new(&app.handle, LOGIN_WINDOW, WebviewUrl::External(url))
        .title("Sign in to Epic Games")
        .inner_size(520.0, 780.0)
        .center()
        // a fresh session each time, so signing in again can pick another account
        .incognito(true)
        .on_navigation(move |u| {
            if u.host_str() != Some(SENTINEL) {
                return true;
            }
            let code = u.query_pairs().find(|(k, _)| k == "code").map(|(_, v)| v.into_owned()).filter(|c| !c.is_empty());
            let a = a.clone();
            std::thread::spawn(move || finish_web(&a, code));
            false
        })
        .on_page_load(|w, p| {
            if matches!(p.event(), PageLoadEvent::Finished) && p.url().host_str() == Some("www.epicgames.com") && p.url().path() == "/id/api/redirect" {
                let _ = w.eval(READ_CODE);
            }
        })
        .build()
        .map_err(|e| format!("Couldn't open Epic's sign-in page: {e}"))?;
    let a = app.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::Destroyed = e {
            let mut s = a.epic.lock().unwrap();
            if s.busy == Some("web") {
                s.busy = None;
                drop(s);
                send(&a);
            }
        }
    });
    set_busy(&app, Some("web"));
    Ok(())
}

fn finish_web(app: &Arc<App>, code: Option<String>) {
    if let Some(w) = app.handle.get_webview_window(LOGIN_WINDOW) {
        let _ = w.close();
    }
    let Some(code) = code else {
        set_busy(app, None);
        app.emit("notice", "Epic didn't hand over a sign-in code. Try again.");
        return;
    };
    let r = {
        let _w = WRITE.lock().unwrap();
        set_busy(app, Some("signin"));
        run(["auth", "--code", code.as_str()])
    };
    if let Err(e) = signed_in(app, r) {
        app.emit("notice", e);
    }
}

/// After `auth`: who legendary signed in as, then (in the background) the games to take in and their updates.
fn signed_in(app: &Arc<App>, r: Result<Ran, String>) -> Result<Account, String> {
    let name = read_account();
    {
        let mut s = app.epic.lock().unwrap();
        s.account = name.clone();
        s.busy = None;
    }
    send(app);
    if name.is_none() {
        let r = r?;
        return Err(complaint(&r.log).unwrap_or_else(|| "Epic didn't accept the sign-in. Try again.".into()));
    }
    let a = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = refresh(&a) {
            a.emit("notice", e);
        }
    });
    Ok(account(app))
}

pub fn sign_out(app: &Arc<App>) -> Result<Account, String> {
    if !app.epic.lock().unwrap().jobs.is_empty() {
        return Err("An Epic game is updating, and signing out would stop it. Sign out once Downloads shows it's done.".into());
    }
    let r = {
        let _w = WRITE.lock().unwrap();
        run(["auth", "--delete"])?
    };
    let left = read_account();
    if left.is_none() {
        let _ = std::fs::remove_file(owned_path());
    }
    {
        let mut s = app.epic.lock().unwrap();
        s.account = left.clone();
        s.updates.clear();
        if left.is_none() {
            s.owned.clear();
        }
    }
    send(app);
    app.assemble();
    if left.is_some() {
        return Err(complaint(&r.log).unwrap_or_else(|| "legendary couldn't sign out.".into()));
    }
    Ok(account(app))
}

// ── taking games in and looking for updates ──

/// Reads the account's games, takes in new installs, then looks for updates. Says how many games have one, or None
/// when a look is already under way.
pub fn refresh(app: &Arc<App>) -> Result<Option<usize>, String> {
    if REFRESHING.swap(true, Ordering::SeqCst) {
        return Ok(None);
    }
    fetch_owned(app);
    adopt(app);
    let r = check(app);
    REFRESHING.store(false, Ordering::SeqCst);
    r.map(Some)
}

/// Takes in the games the Epic launcher installed that legendary doesn't have yet. Nothing downloads or moves, and the
/// launcher's own files aren't written.
fn adopt(app: &App) {
    let known = read_installed();
    let missing: Vec<EglGame> = egl_games().into_iter().filter(|g| !g.incomplete && !known.contains_key(&g.app) && g.dir.exists()).collect();
    if missing.is_empty() {
        return;
    }
    let _w = WRITE.lock().unwrap();
    set_busy(app, Some("adopt"));
    if copy_manifests(&egl_root(), &missing).is_ok() {
        let _ = run(["-y", "egl-sync", "--import-only", "--one-shot"]);
    }
    let _ = std::fs::remove_dir_all(egl_root());
    // what egl-sync left out comes in from its own folder
    let took = read_installed();
    for g in missing.iter().filter(|g| !took.contains_key(&g.app)) {
        let _ = run([OsStr::new("-y"), OsStr::new("import"), OsStr::new(&g.app), g.dir.as_os_str(), OsStr::new("--skip-dlcs")]);
    }
    let now = read_installed();
    let mut seen = read_seen();
    for g in &missing {
        if version_of(&now, &g.app).as_ref() == Some(&g.version) {
            seen.insert(g.app.clone(), g.version.clone());
        }
    }
    write_seen(&seen);
    {
        let mut s = app.epic.lock().unwrap();
        s.installed = now;
        s.busy = None;
    }
    send(app);
}

/// Copies of the Epic launcher's files for these games, laid out the way egl-sync looks for them under %ProgramData%,
/// with MainGameAppName filled in where the launcher left it blank. Anything legendary left there before goes first.
fn copy_manifests(root: &Path, games: &[EglGame]) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(root);
    let dir = root.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    std::fs::create_dir_all(&dir)?;
    for g in games {
        let text = std::fs::read_to_string(&g.item)?;
        let mut j: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(std::io::Error::other)?;
        if j.get("MainGameAppName").and_then(|v| v.as_str()).unwrap_or_default().is_empty() {
            j["MainGameAppName"] = serde_json::Value::String(g.app.clone());
        }
        let name = g.item.file_name().ok_or_else(|| std::io::Error::other("no file name"))?;
        std::fs::write(dir.join(name), serde_json::to_vec_pretty(&j).map_err(std::io::Error::other)?)?;
    }
    Ok(())
}

/// Asks Epic for the latest version of every game legendary has (`list-installed --check-updates`; its CSV has an
/// "Update available" column, its JSON doesn't).
fn check(app: &App) -> Result<usize, String> {
    set_busy(app, Some("check"));
    let r = run(["list-installed", "--check-updates", "--csv"]);
    let account = read_account();
    let installed = read_installed();
    let mut ups = HashSet::new();
    if let Ok(r) = &r {
        for row in csv(&r.out) {
            if row.len() >= 5 && row[4] == "True" && installed.contains_key(&row[0]) {
                ups.insert(row[0].clone());
            }
        }
    }
    let mut seen = read_seen();
    let mut changed = false;
    for g in egl_games() {
        if version_of(&installed, &g.app).as_ref() == Some(&g.version) && seen.get(&g.app) != Some(&g.version) {
            seen.insert(g.app, g.version);
            changed = true;
        }
    }
    if changed {
        write_seen(&seen);
    }
    let count = ups.len();
    let was = {
        let mut s = app.epic.lock().unwrap();
        let was = s.account.is_some();
        s.account = account.clone();
        s.installed = installed;
        s.updates = if account.is_some() { ups } else { HashSet::new() };
        s.busy = None;
        was
    };
    send(app);
    app.assemble();
    if was && account.is_none() {
        return Err("Epic ended nogames' sign-in. Sign in to Epic again on the Accounts page.".into());
    }
    let r = r?;
    if !r.ok {
        return Err(complaint(&r.log).unwrap_or_else(|| "legendary couldn't look for updates.".into()));
    }
    Ok(count)
}

/// Rows of CSV as Python's csv module writes them (quoted fields, doubled quotes).
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut field)),
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (false, '\r') => {}
            (false, c) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

// ── updates and installs ──

/// Updates the library's Epic games that legendary has, one after another. Says what it did.
pub fn update(app: &Arc<App>, ids: &[String]) -> Result<String, String> {
    let names: Vec<String> = ids.iter().filter_map(|id| manages(app, id)).collect();
    if names.is_empty() {
        return Err("legendary doesn't have these games. Sign in to Epic on the Accounts page first.".into());
    }
    Ok(match queue(app, names) {
        0 => "Those games are already updating.".into(),
        1 => "Updating 1 Epic game through legendary.".into(),
        n => format!("Updating {n} Epic games through legendary, one at a time."),
    })
}

/// Installs a game the account owns into `base` (legendary makes the game's own folder inside it), in the same queue
/// as updates. Says what it did.
pub fn install(app: &Arc<App>, id: &str, base: PathBuf) -> Result<String, String> {
    let name = id.strip_prefix("epic:").ok_or("Only Epic games install through legendary.")?.to_string();
    let title = app.game(id).map(|g| g.name).unwrap_or_else(|| name.clone());
    {
        let s = app.epic.lock().unwrap();
        if s.account.is_none() {
            return Err("Sign in to Epic on the Accounts page first.".into());
        }
        if s.installed.contains_key(&name) {
            return Err(format!("{title} is already installed."));
        }
        if s.jobs.contains_key(&name) {
            return Err(format!("{title} is already installing."));
        }
    }
    std::fs::create_dir_all(&base).map_err(|e| format!("Couldn't make the folder {}: {e}", base.display()))?;
    app.epic.lock().unwrap().installs.insert(name.clone(), base.clone());
    queue(app, vec![name]);
    Ok(format!("Installing {title} in {}.", base.display()))
}

/// Removes a game legendary installed itself (`uninstall`), after the window asked. A game the Epic launcher installed
/// stays the launcher's to remove: legendary's %ProgramData% is a folder of nogames' own, so legendary would delete the
/// files and leave the launcher's record of the game behind. Says what it did.
pub fn uninstall(app: &Arc<App>, id: &str) -> Result<String, String> {
    let name = manages(app, id).ok_or("legendary doesn't have this game.")?;
    let title = title_of(app, &name);
    if egl_games().iter().any(|g| g.app == name) {
        return Err(format!("The Epic launcher installed {title}. Uninstall it there."));
    }
    if app.epic.lock().unwrap().jobs.contains_key(&name) {
        return Err(format!("{title} is updating. Uninstall it once that's done."));
    }
    let a = app.clone();
    std::thread::spawn(move || {
        let _w = WRITE.lock().unwrap();
        show(&a, &name, Status { state: "uninstalling".into(), ..Default::default() });
        let r = run(["-y", "uninstall", name.as_str()]);
        let installed = read_installed();
        let gone = !installed.contains_key(&name);
        {
            let mut s = a.epic.lock().unwrap();
            s.jobs.remove(&name);
            s.installed = installed;
            s.updates.remove(&name);
        }
        if !gone {
            let why = match r {
                Err(e) => e,
                Ok(r) => complaint(&r.log).unwrap_or_else(|| "legendary stopped before it finished.".into()),
            };
            a.emit("notice", format!("{} wasn't uninstalled: {why}", title_of(&a, &name)));
        }
        send(&a);
        a.assemble();
    });
    Ok(format!("Uninstalling {title}."))
}

/// What Epic says a game downloads and takes on disk, from its newest manifest (`info --json`).
pub fn sizes(id: &str) -> Result<(Option<u64>, Option<u64>), String> {
    let name = id.strip_prefix("epic:").ok_or("Only Epic games install through legendary.")?;
    let r = run(["info", name, "--json"])?;
    let text = r.out.trim();
    let j: serde_json::Value = text
        .find('{')
        .and_then(|i| serde_json::from_str(&text[i..]).ok())
        .ok_or_else(|| complaint(&r.log).unwrap_or_else(|| "legendary couldn't say how big it is.".into()))?;
    let n = |k: &str| j.get("manifest").and_then(|m| m.get(k)).and_then(|v| v.as_u64());
    Ok((n("download_size"), n("disk_size")))
}

/// Where an install goes when no folder was picked: Epic Games on the drive with the most free space.
pub fn default_base() -> PathBuf {
    let best = win::drives().into_iter().filter(|d| !d.removable).max_by_key(|d| d.free);
    PathBuf::from(best.map(|d| d.root).unwrap_or_else(|| r"C:\".into())).join("Epic Games")
}

fn queue(app: &Arc<App>, names: Vec<String>) -> usize {
    let mut added = Vec::new();
    let start = {
        let mut s = app.epic.lock().unwrap();
        for n in names {
            if !s.jobs.contains_key(&n) {
                s.jobs.insert(n.clone(), Status { state: "queued".into(), ..Default::default() });
                s.queue.push_back(n.clone());
                added.push(n);
            }
        }
        let start = !s.working && !added.is_empty();
        s.working |= start;
        start
    };
    for n in &added {
        show(app, n, Status { state: "queued".into(), ..Default::default() });
    }
    if start {
        let a = app.clone();
        std::thread::spawn(move || loop {
            let next = {
                let mut s = a.epic.lock().unwrap();
                let next = s.queue.pop_front();
                s.working = next.is_some();
                next
            };
            let Some(n) = next else { break };
            let base = a.epic.lock().unwrap().installs.remove(&n);
            match base {
                Some(b) => install_one(&a, &n, &b),
                None => update_one(&a, &n),
            }
        });
    }
    added.len()
}

/// A game's new status, straight to the window (the "status" event), without putting the library together again.
fn show(app: &App, name: &str, st: Status) {
    app.epic.lock().unwrap().jobs.insert(name.to_string(), st.clone());
    let id = format!("epic:{name}");
    if let Some(g) = app.games.write().unwrap().iter_mut().find(|g| g.id == id) {
        g.status = Some(st.clone());
    }
    app.emit("status", serde_json::json!({ "id": id, "status": st }));
}

/// Runs a legendary download, showing how far it is on the game as legendary prints it. Says how legendary ended, and
/// what it printed.
fn follow_job(app: &App, name: &str, args: &[&str], state: &str) -> (Result<bool, String>, String) {
    let mut st = Status { state: state.into(), ..Default::default() };
    show(app, name, st.clone());
    let mut total = None;
    let mut log = String::new();
    let ended = stream(args, |line| {
        if read_progress(line, &mut st, &mut total) {
            show(app, name, st.clone());
        }
        log.push_str(line);
        log.push('\n');
    });
    (ended, log)
}

fn title_of(app: &App, name: &str) -> String {
    app.game(&format!("epic:{name}")).map(|g| g.name).unwrap_or_else(|| name.to_string())
}

fn install_one(app: &Arc<App>, name: &str, base: &Path) {
    let _w = WRITE.lock().unwrap();
    let base = base.to_string_lossy().into_owned();
    // --skip-sdl takes only what the game needs where it offers optional parts, which legendary would ask about
    let (ended, log) = follow_job(app, name, &["install", name, "--base-path", &base, "--yes", "--skip-dlcs", "--skip-sdl"], "downloading");
    let installed = read_installed();
    let ok = matches!(ended, Ok(true)) && installed.contains_key(name);
    {
        let mut s = app.epic.lock().unwrap();
        s.jobs.remove(name);
        s.installed = installed;
    }
    if !ok {
        let why = match ended {
            Err(e) => e,
            Ok(_) => complaint(&log).unwrap_or_else(|| "legendary stopped before it finished.".into()),
        };
        app.emit("notice", format!("{} didn't install: {why}", title_of(app, name)));
    }
    send(app);
    app.assemble();
}

fn update_one(app: &Arc<App>, name: &str) {
    let _w = WRITE.lock().unwrap();
    let before = version_of(&read_installed(), name);
    let egl = egl_games().into_iter().find(|g| g.app == name).map(|g| g.version);
    let mut seen = read_seen();
    // the Epic launcher changed the files after legendary's record: check every file instead of patching blind
    let stale = matches!((&egl, &before), (Some(e), Some(l)) if e != l && seen.get(name) != Some(e));
    let mut args = vec!["update", name, "--yes", "--skip-dlcs"];
    if stale {
        args.extend(["--repair", "--repair-and-update"]);
    }
    let (ended, log) = follow_job(app, name, &args, if stale { "verifying" } else { "downloading" });
    let after = version_of(&read_installed(), name);
    let ok = matches!(ended, Ok(true))
        && !log.contains("Installation failed")
        && (after != before || log.contains("Download size is 0") || log.contains("Finished installation process"));
    {
        let mut s = app.epic.lock().unwrap();
        s.jobs.remove(name);
        s.installed = read_installed();
        if ok {
            s.updates.remove(name);
        }
    }
    if ok {
        if let Some(e) = egl {
            seen.insert(name.to_string(), e);
            write_seen(&seen);
        }
    } else {
        let why = match ended {
            Err(e) => e,
            Ok(_) if log.contains("EOFError") => "legendary wanted to ask which optional parts to download. Update it in the Epic launcher once.".into(),
            Ok(_) => complaint(&log).unwrap_or_else(|| "legendary stopped before it finished.".into()),
        };
        app.emit("notice", format!("{} didn't update: {why}", title_of(app, name)));
    }
    send(app);
    app.assemble();
    crate::updates::finished(&format!("epic:{name}"), ok);
}

/// Reads one line of legendary's output into the update's status. True when the status changed.
fn read_progress(line: &str, st: &mut Status, total: &mut Option<u64>) -> bool {
    let before = st.clone();
    if let Some(mib) = after(line, "Download size: ").and_then(number) {
        *total = Some((mib * 1024.0 * 1024.0) as u64).filter(|t| *t > 0);
    } else if let Some(pct) = after(line, "= Progress: ").and_then(number) {
        st.state = "downloading".into();
        st.note = None;
        st.total = *total;
        st.done = total.map(|t| (t as f64 * pct.min(100.0) / 100.0) as u64);
    } else if let Some(rest) = after(line, "Verification progress: ") {
        if let Some(pct) = rest.split_once('(').and_then(|(_, r)| number(r)) {
            st.state = "verifying".into();
            st.note = Some(format!("{}% of the files checked", pct as u32));
        }
    } else if line.contains("switching to repair mode") {
        st.state = "verifying".into();
    } else if line.contains("Waiting for installation to finish") {
        st.state = "installing".into();
        st.note = None;
    }
    *st != before
}

fn after<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    line.find(mark).map(|i| &line[i + mark.len()..])
}

fn number(t: &str) -> Option<f64> {
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    t[..end].parse().ok()
}

// ── starting games ──

/// What `launch --json` prints: legendary's LaunchParameters.
#[derive(Deserialize, Default)]
#[serde(default)]
struct LaunchParams {
    game_parameters: Vec<String>,
    game_executable: String,
    game_directory: String,
    egl_parameters: Vec<String>,
    launch_command: Vec<String>,
    working_directory: String,
    user_parameters: Vec<String>,
    environment: HashMap<String, String>,
}

/// Starts a game as the Epic launcher would. legendary signs in and gives the command line with a fresh game token
/// (`launch --json`); nogames starts it, so it can follow the game until it closes. Returns the game's folder and its
/// process.
/// What `launch` says when Epic has a newer version: Play updates it and tries again.
pub const OUT_OF_DATE: &str = "There's an update for it.";

pub fn launch(app: &App, name: &str, user_args: &str) -> Result<(PathBuf, Option<win::ProcWait>), String> {
    if app.epic.lock().unwrap().jobs.contains_key(name) {
        return Err("It's updating. Play it once the update is done.".into());
    }
    let mut r = run(["launch", name, "--json"])?;
    if !r.ok && r.log.contains("Login failed") {
        // no connection: start it the way legendary does offline
        r = run(["launch", name, "--json", "--offline"])?;
    }
    if !r.ok {
        if r.log.contains("out of date") {
            app.epic.lock().unwrap().updates.insert(name.to_string());
            app.assemble();
            return Err(OUT_OF_DATE.into());
        }
        return Err(complaint(&r.log).unwrap_or_else(|| "legendary couldn't start it.".into()));
    }
    let json = r.out.lines().rev().find(|l| l.trim_start().starts_with('{')).ok_or("legendary didn't say how to start it.")?;
    let p: LaunchParams = serde_json::from_str(json).map_err(|e| format!("Couldn't read legendary's answer: {e}"))?;
    let exe = Path::new(&p.game_directory).join(p.game_executable.replace('/', "\\"));
    // the same order legendary uses: launch command, wrapper, game, its own arguments, then Epic's
    let mut line: Vec<String> = p.launch_command.clone();
    if let Some(w) = p.environment.get("LEGENDARY_WRAPPER_EXE") {
        line.push(w.trim().to_string());
    }
    line.push(exe.to_string_lossy().into_owned());
    line.extend(p.game_parameters.iter().chain(&p.user_parameters).chain(&p.egl_parameters).cloned());
    let user_args = user_args.trim();
    let mut c = Command::new(&line[0]);
    c.args(&line[1..]).envs(&p.environment).current_dir(&p.working_directory).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if !user_args.is_empty() {
        c.raw_arg(user_args);
    }
    let dir = PathBuf::from(&p.game_directory);
    match c.spawn() {
        Ok(child) => Ok((dir, win::ProcWait::open(child.id()))),
        // a game that asks for admin rights starts through the shell, which shows Windows' prompt
        Err(e) if e.raw_os_error() == Some(740) => {
            let args = line[1..].iter().map(|a| quote(a)).chain((!user_args.is_empty()).then(|| user_args.to_string())).collect::<Vec<_>>().join(" ");
            let proc = win::shell_start(&line[0], &args, Some(Path::new(&p.working_directory)))?;
            Ok((dir, proc))
        }
        Err(e) => Err(format!("Couldn't start {}: {e}", exe.display())),
    }
}

fn quote(a: &str) -> String {
    if a.is_empty() || a.contains([' ', '\t']) {
        format!("\"{}\"", a.replace('"', "\\\""))
    } else {
        a.to_string()
    }
}
