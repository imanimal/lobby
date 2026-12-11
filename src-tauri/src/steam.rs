//! Steam: libraries, installed games, accounts, what each account played, appinfo.vdf (names, types, icons, art
//! paths), non-Steam shortcuts, starting games and switching accounts.
//!
//! Switching works like signing in by hand with "Remember me" ticked: Steam is told which saved account to sign in
//! with next (AutoLoginUser in the registry, the account marked most recent in loginusers.vdf), then restarted.
//! signin.rs gets the account's sign-in ready first, and an account with none gets Steam's own sign-in box.

use crate::model::Status;
use crate::vdf::{self, Bin, Vdf};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

pub const STEAM_KEY: &str = r"Software\Valve\Steam";
const ID64_BASE: u64 = 76_561_197_960_265_728;
/// Apps that are part of Steam itself, never games.
const NOT_GAMES: &[u32] = &[228980, 1070560, 1391110, 1628350, 1493710, 2180100, 1826330, 961940, 1161040, 1580130, 1887720, 2348590, 2805730];

pub fn root() -> Option<PathBuf> {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(k) = hk.open_subkey(STEAM_KEY) {
        if let Ok(p) = k.get_value::<String, _>("SteamPath") {
            let p = PathBuf::from(p.replace('/', "\\"));
            if p.join("steam.exe").exists() {
                return Some(p);
            }
        }
    }
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    for k in [r"SOFTWARE\WOW6432Node\Valve\Steam", r"SOFTWARE\Valve\Steam"] {
        if let Ok(p) = lm.open_subkey(k).and_then(|k| k.get_value::<String, _>("InstallPath")) {
            let p = PathBuf::from(p);
            if p.join("steam.exe").exists() {
                return Some(p);
            }
        }
    }
    None
}

pub fn exe(root: &Path) -> PathBuf {
    root.join("steam.exe")
}

pub fn id32_of(id64: &str) -> Option<u32> {
    id64.parse::<u64>().ok().and_then(|v| v.checked_sub(ID64_BASE)).map(|v| v as u32)
}

pub fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.to_path_buf()];
    if let Some(v) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")).ok().and_then(|t| vdf::parse(&t)) {
        if let Some(lf) = v.get("libraryfolders") {
            for (_, e) in lf.entries() {
                if let Some(p) = e.str("path") {
                    let p = PathBuf::from(p.replace("\\\\", "\\"));
                    if !out.iter().any(|o| same_path(o, &p)) && p.exists() {
                        out.push(p);
                    }
                }
            }
        }
    }
    out
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

// ── installed games ──

#[derive(Debug, Clone)]
pub struct Manifest {
    pub appid: u32,
    pub name: String,
    pub dir: PathBuf,
    pub flags: u32,
    pub size: u64,
    pub owner: Option<String>,
    pub to_download: u64,
    pub downloaded: u64,
    pub to_stage: u64,
    pub staged: u64,
    pub last_played: Option<i64>,
    /// The beta branch it's on ("" for the main one).
    pub beta: String,
}

pub fn manifests(libs: &[PathBuf]) -> Vec<Manifest> {
    let mut out = Vec::new();
    for lib in libs {
        let apps = lib.join("steamapps");
        let Ok(rd) = std::fs::read_dir(&apps) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.starts_with("appmanifest_") && n.ends_with(".acf") {
                if let Some(m) = read_manifest(&e.path(), lib) {
                    out.push(m);
                }
            }
        }
    }
    out
}

pub fn read_manifest(path: &Path, lib: &Path) -> Option<Manifest> {
    let text = std::fs::read_to_string(path).ok()?;
    let v = vdf::parse(&text)?;
    let s = v.get("AppState")?;
    let appid: u32 = s.num("appid")?;
    let installdir = s.str("installdir").unwrap_or_default();
    Some(Manifest {
        appid,
        name: s.str("name").unwrap_or_default().to_string(),
        dir: lib.join("steamapps").join("common").join(installdir),
        flags: s.num("StateFlags").unwrap_or(0),
        size: s.num("SizeOnDisk").unwrap_or(0),
        owner: s.str("LastOwner").filter(|o| *o != "0").map(str::to_string),
        to_download: s.num("BytesToDownload").unwrap_or(0),
        downloaded: s.num("BytesDownloaded").unwrap_or(0),
        to_stage: s.num("BytesToStage").unwrap_or(0),
        staged: s.num("BytesStaged").unwrap_or(0),
        last_played: s.num::<i64>("LastPlayed").filter(|&t| t > 0),
        beta: s.path(&["UserConfig", "BetaKey"]).or_else(|| s.path(&["MountedConfig", "BetaKey"])).and_then(Vdf::as_str).unwrap_or_default().to_string(),
    })
}

/// What a manifest's state flags say, for the downloads list.
pub fn status(m: &Manifest, updating_now: bool) -> Option<Status> {
    let f = m.flags;
    let (done, total) = if m.to_stage > 0 && m.downloaded >= m.to_download && f & (2_097_152 | 4_194_304) != 0 {
        (m.staged, m.to_stage)
    } else {
        (m.downloaded, m.to_download)
    };
    let sized = |state: &str| Status { state: state.into(), done: Some(done), total: (total > 0).then_some(total), note: None, part: None };
    if f & 2048 != 0 {
        return Some(Status { state: "uninstalling".into(), ..Default::default() });
    }
    if f & 131_072 != 0 {
        return Some(Status { state: "verifying".into(), ..Default::default() });
    }
    if f & 512 != 0 {
        return Some(sized("paused"));
    }
    if f & (2_097_152 | 4_194_304) != 0 {
        return Some(sized("installing"));
    }
    if f & (1_048_576 | 256) != 0 || updating_now {
        return Some(sized("downloading"));
    }
    if f & 1024 != 0 {
        return Some(sized("queued"));
    }
    if f & 2 != 0 {
        return Some(sized("update"));
    }
    if f & (32 | 128) != 0 {
        return Some(Status { state: "broken".into(), note: Some("Files are missing or damaged. Verify the files to fix it.".into()), ..Default::default() });
    }
    None
}

// ── accounts ──

#[derive(Debug, Clone)]
pub struct Account {
    pub id64: String,
    pub id32: u32,
    pub account_name: String,
    pub persona: String,
    /// Steam can sign in to it without asking for the password: it's remembered and Steam still has its sign-in.
    pub remembered: bool,
    pub timestamp: Option<i64>,
}

pub fn accounts(root: &Path) -> Vec<Account> {
    let mut out = Vec::new();
    let Some(v) = std::fs::read_to_string(root.join("config").join("loginusers.vdf")).ok().and_then(|t| vdf::parse(&t)) else { return out };
    let Some(users) = v.get("users") else { return out };
    let names: Vec<&str> = users.entries().iter().filter_map(|(_, u)| u.str("AccountName")).collect();
    let live = crate::signin::steam_keeps(&names);
    for (id64, u) in users.entries() {
        let Some(id32) = id32_of(id64) else { continue };
        let account_name = u.str("AccountName").unwrap_or_default().to_string();
        out.push(Account {
            id64: id64.clone(),
            id32,
            remembered: u.str("RememberPassword") == Some("1") && live.contains(&account_name.to_lowercase()),
            account_name,
            persona: u.str("PersonaName").unwrap_or_default().to_string(),
            timestamp: u.num("Timestamp").or_else(|| u.num("timestamp")),
        });
    }
    out
}

pub fn avatar(root: &Path, id64: &str) -> Option<PathBuf> {
    let p = root.join("config").join("avatarcache").join(format!("{id64}.png"));
    p.exists().then_some(p)
}

fn reg_u32(key: &str, name: &str) -> u32 {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(key).and_then(|k| k.get_value::<u32, _>(name)).unwrap_or(0)
}

/// The account Steam has signed in now (account id, 0 when none) and Steam's process id.
pub fn active() -> (u32, u32) {
    let key = format!(r"{STEAM_KEY}\ActiveProcess");
    (reg_u32(&key, "ActiveUser"), reg_u32(&key, "pid"))
}

pub fn steam_running() -> bool {
    let (_, pid) = active();
    if pid != 0 && crate::win::process_path(pid).is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("steam.exe"))) {
        return true;
    }
    crate::win::running("steam.exe").is_some()
}

pub fn signed_in_as() -> Option<u32> {
    let (user, _) = active();
    (user != 0 && steam_running()).then_some(user)
}

/// The app Steam runs now (0 when none).
pub fn running_app() -> u32 {
    reg_u32(STEAM_KEY, "RunningAppID")
}

/// Apps Steam marks as updating in the registry right now.
pub fn updating_apps() -> Vec<u32> {
    let Ok(apps) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!(r"{STEAM_KEY}\Apps")) else { return Vec::new() };
    apps.enum_keys()
        .flatten()
        .filter_map(|k| {
            let id: u32 = k.parse().ok()?;
            let sub = apps.open_subkey(&k).ok()?;
            (sub.get_value::<u32, _>("Updating").unwrap_or(0) == 1).then_some(id)
        })
        .collect()
}

pub fn auto_login_user() -> String {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(STEAM_KEY).and_then(|k| k.get_value::<String, _>("AutoLoginUser")).unwrap_or_default()
}

// ── what each account played ──

#[derive(Debug, Clone, Default)]
pub struct Played {
    pub last: Option<i64>,
    pub minutes: u64,
    /// The launch options set in Steam (Properties › Launch options).
    pub args: String,
}

pub fn played(root: &Path, id32: u32) -> HashMap<u32, Played> {
    let mut out = HashMap::new();
    let path = root.join("userdata").join(id32.to_string()).join("config").join("localconfig.vdf");
    let Some(v) = std::fs::read_to_string(path).ok().and_then(|t| vdf::parse(&t)) else { return out };
    let Some(apps) = v.path(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]) else { return out };
    for (id, a) in apps.entries() {
        let Ok(id) = id.parse::<u32>() else { continue };
        out.insert(id, Played {
            last: a.num::<i64>("LastPlayed").filter(|&t| t > 0),
            minutes: a.num("Playtime").unwrap_or(0),
            args: a.str("LaunchOptions").unwrap_or_default().trim().to_string(),
        });
    }
    out
}

// ── appinfo.vdf ──

#[derive(Debug, Clone, Default)]
pub struct AppInfo {
    pub name: String,
    /// game, application, tool, demo, dlc, music, config, video, beta
    pub kind: String,
    /// The client icon's hash (Steam\steam\games\<hash>.ico).
    pub icon: Option<String>,
    /// capsule, hero, logo, header: path under store_item_assets/steam/apps/<appid>/
    pub assets: HashMap<String, String>,
    pub developer: Option<String>,
    /// Every launch entry the developer set, before choices() picks the ones that apply here.
    pub launch: Vec<LaunchCfg>,
}

/// One of the ways a developer set for starting a game: what Steam's "choose how to launch" box lists.
#[derive(Debug, Clone, Default)]
pub struct LaunchCfg {
    pub key: String,
    /// default, option1 to option3, vr, othervr, openxr, safemode, server, editor, benchmark, none
    pub kind: String,
    pub description: String,
    /// Relative to the install folder.
    pub exe: String,
    pub args: String,
    pub dir: String,
    pub oslist: String,
    pub osarch: String,
    /// Shown only on this beta branch.
    pub beta: String,
    /// Shown only to owners of a DLC.
    pub dlc: bool,
}

impl LaunchCfg {
    pub fn is_vr(&self) -> bool {
        matches!(self.kind.as_str(), "vr" | "othervr" | "openxr" | "openvroverlay" | "osvr")
    }
    /// What the menus call it: the developer's description, else what its type or program says.
    pub fn label(&self) -> String {
        let d = self.description.trim();
        if !d.is_empty() {
            return d.to_string();
        }
        match self.kind.as_str() {
            "vr" | "openxr" | "osvr" => "In VR".into(),
            "othervr" => "In VR (other headsets)".into(),
            "safemode" => "Safe mode".into(),
            "server" => "Server".into(),
            "editor" => "Editor".into(),
            "benchmark" => "Benchmark".into(),
            _ => {
                let exe = Path::new(&self.exe.replace('/', "\\")).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                format!("{exe} {}", self.args.trim()).trim().to_string()
            }
        }
    }
    /// A word or two for the Play button.
    pub fn tag(&self) -> String {
        if self.is_vr() {
            return "VR".into();
        }
        let l = self.label().to_lowercase();
        let words = [("desktop", "Desktop"), ("safe mode", "Safe mode"), ("32-bit", "32-bit"), ("dx12", "DX12"), ("directx 12", "DX12"), ("dx11", "DX11"), ("directx 11", "DX11"), ("vulkan", "Vulkan"), ("benchmark", "Benchmark"), ("editor", "Editor"), ("server", "Server")];
        if let Some((_, t)) = words.iter().find(|(w, _)| l.contains(w)) {
            return (*t).into();
        }
        match self.kind.as_str() {
            "safemode" => "Safe mode",
            "default" => "Default",
            _ => "Other",
        }
        .into()
    }
}

/// The launch choices that apply on this PC: Windows ones, on the beta branch it's on, 64-bit over 32-bit, without
/// the DLC-only ones. Empty unless there are at least two to pick from.
pub fn choices(info: Option<&AppInfo>, beta: &str) -> Vec<LaunchCfg> {
    let Some(info) = info else { return Vec::new() };
    let mut out: Vec<LaunchCfg> = info
        .launch
        .iter()
        .filter(|c| c.oslist.is_empty() || c.oslist.to_lowercase().contains("windows"))
        .filter(|c| !c.dlc && (c.beta.is_empty() || c.beta.eq_ignore_ascii_case(beta)))
        .filter(|c| !c.exe.trim().is_empty() || c.is_vr())
        .cloned()
        .collect();
    if out.iter().any(|c| c.osarch == "64") {
        out.retain(|c| c.osarch != "32");
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert((c.exe.to_lowercase(), c.args.trim().to_lowercase(), c.is_vr())));
    if out.len() < 2 {
        out.clear();
    }
    out
}

pub fn appinfo(root: &Path) -> HashMap<u32, AppInfo> {
    let Ok(bytes) = std::fs::read(root.join("appcache").join("appinfo.vdf")) else { return HashMap::new() };
    vdf::parse_appinfo(&bytes)
        .into_iter()
        .filter_map(|(id, tree)| {
            let common = tree.get("common")?;
            let name = common.get("name")?.text()?;
            let kind = common.get("type").and_then(Bin::text).unwrap_or_default().to_lowercase();
            let mut assets = HashMap::new();
            if let Some(full) = common.get("library_assets_full") {
                for (want, key) in [("capsule", "library_capsule"), ("hero", "library_hero"), ("logo", "library_logo"), ("header", "library_header")] {
                    let img = full.get(key);
                    let path = img
                        .and_then(|i| i.path(&["image2x", "english"]).or_else(|| i.path(&["image", "english"])))
                        .and_then(Bin::text);
                    if let Some(p) = path {
                        assets.insert(want.to_string(), p);
                    }
                }
            }
            let developer = tree.path(&["extended", "developer"]).and_then(Bin::text);
            let launch = tree.path(&["config", "launch"]).map(|l| l.entries().iter().map(|(key, c)| launch_cfg(key, c)).collect()).unwrap_or_default();
            Some((id, AppInfo { name, kind, icon: common.get("clienticon").and_then(Bin::text).filter(|s| !s.is_empty()), assets, developer, launch }))
        })
        .collect()
}

fn launch_cfg(key: &str, c: &Bin) -> LaunchCfg {
    let text = |k: &str| c.get(k).and_then(Bin::text).unwrap_or_default();
    let conf = |k: &str| c.path(&["config", k]).and_then(Bin::text).unwrap_or_default();
    let description = Some(text("description")).filter(|d| !d.trim().is_empty()).or_else(|| c.path(&["description_loc", "english"]).and_then(Bin::text)).unwrap_or_default();
    LaunchCfg {
        key: key.to_string(),
        kind: text("type").to_lowercase(),
        description,
        exe: text("executable"),
        args: text("arguments"),
        dir: text("workingdir"),
        oslist: conf("oslist"),
        osarch: conf("osarch"),
        beta: conf("BetaKey"),
        dlc: !conf("ownsdlc").is_empty(),
    }
}

pub fn is_game_kind(kind: &str) -> bool {
    matches!(kind, "game" | "demo" | "beta" | "mod" | "")
}

pub fn not_a_game(appid: u32) -> bool {
    NOT_GAMES.contains(&appid)
}

// ── non-Steam games added to Steam ──

#[derive(Debug, Clone)]
pub struct Shortcut {
    pub appid: u32,
    pub name: String,
    pub exe: String,
    pub dir: String,
    pub icon: String,
    pub args: String,
    pub last_played: Option<i64>,
}

pub fn shortcuts(root: &Path, id32: u32) -> Vec<Shortcut> {
    let path = root.join("userdata").join(id32.to_string()).join("config").join("shortcuts.vdf");
    let Some(tree) = std::fs::read(path).ok().and_then(|b| vdf::parse_shortcuts(&b)) else { return Vec::new() };
    let Some(list) = tree.get("shortcuts") else { return Vec::new() };
    let clean = |s: Option<String>| s.unwrap_or_default().trim().trim_matches('"').to_string();
    list.entries()
        .iter()
        .filter_map(|(_, s)| {
            let name = clean(s.get("AppName").or_else(|| s.get("appname")).and_then(Bin::text));
            let exe = clean(s.get("Exe").or_else(|| s.get("exe")).and_then(Bin::text));
            if name.is_empty() || exe.is_empty() {
                return None;
            }
            Some(Shortcut {
                appid: s.get("appid").and_then(Bin::int).unwrap_or(0) as u32,
                name,
                exe,
                dir: clean(s.get("StartDir").and_then(Bin::text)),
                icon: clean(s.get("icon").and_then(Bin::text)),
                args: s.get("LaunchOptions").and_then(Bin::text).unwrap_or_default(),
                last_played: s.get("LastPlayTime").and_then(Bin::int).filter(|&t| t > 0),
            })
        })
        .collect()
}

// ── art on disk ──

/// Art the user set in Steam (Steam\userdata\<account>\config\grid), else what Steam cached for its library.
pub fn local_art(root: &Path, accounts: &[u32], appid: u32, kind: &str) -> Option<PathBuf> {
    let grid_names: &[&str] = match kind {
        "cover" => &["p"],
        "hero" => &["_hero"],
        "logo" => &["_logo"],
        "header" => &[""],
        "icon" => &["_icon"],
        _ => &[],
    };
    for id in accounts {
        let grid = root.join("userdata").join(id.to_string()).join("config").join("grid");
        for suffix in grid_names {
            for ext in ["png", "jpg", "jpeg", "webp"] {
                let p = grid.join(format!("{appid}{suffix}.{ext}"));
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    let dir = root.join("appcache").join("librarycache");
    let names: &[&str] = match kind {
        "cover" => &["library_600x900_2x.jpg", "library_600x900.jpg", "library_capsule.jpg"],
        "hero" => &["library_hero.jpg"],
        "logo" => &["logo.png"],
        "header" => &["library_header.jpg", "header.jpg"],
        _ => &[],
    };
    // newer Steam: librarycache\<appid>\[<hash>\]<name>; older: librarycache\<appid>_<name>
    let app_dir = dir.join(appid.to_string());
    if app_dir.is_dir() {
        let mut files = Vec::new();
        collect_files(&app_dir, 2, &mut files);
        for n in names {
            if let Some(p) = files.iter().find(|p| p.file_name().is_some_and(|f| f.eq_ignore_ascii_case(n))) {
                return Some(p.clone());
            }
        }
        if kind == "icon" {
            // the client icon as a jpg named by its hash, straight in the app's folder
            if let Some(p) = files.iter().find(|p| p.parent().is_some_and(|d| d == app_dir) && p.extension().is_some_and(|e| e == "jpg") && p.file_stem().is_some_and(|s| s.len() == 40)) {
                return Some(p.clone());
            }
        }
    }
    for n in names {
        let p = dir.join(format!("{appid}_{n}"));
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn collect_files(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 1 {
                collect_files(&p, depth - 1, out);
            }
        } else {
            out.push(p);
        }
    }
}

pub fn client_icon(root: &Path, hash: &str) -> Option<PathBuf> {
    let p = root.join("steam").join("games").join(format!("{hash}.ico"));
    p.exists().then_some(p)
}

/// Where Steam's store keeps an app's art.
pub fn cdn_urls(appid: u32, kind: &str, info: Option<&AppInfo>) -> Vec<String> {
    let base = format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{appid}");
    let mut out = Vec::new();
    let key = match kind {
        "cover" => "capsule",
        k => k,
    };
    if let Some(p) = info.and_then(|i| i.assets.get(key)) {
        out.push(format!("{base}/{p}"));
    }
    match kind {
        "cover" => {
            out.push(format!("{base}/library_600x900_2x.jpg"));
            out.push(format!("{base}/library_600x900.jpg"));
        }
        "hero" => out.push(format!("{base}/library_hero.jpg")),
        "logo" => out.push(format!("{base}/logo.png")),
        "header" => out.push(format!("{base}/header.jpg")),
        _ => {}
    }
    out
}

// ── starting and switching ──

/// Splits launch options the way a command line does ("a b" stays one argument).
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

pub fn open_url(url: &str) -> Result<(), String> {
    crate::win::shell_start(url, "", None).map(|_| ())
}

/// What goes on Steam's command line to start an app, with `args` for the game.
pub fn applaunch(appid: u32, args: &str) -> Vec<String> {
    let mut out = vec!["-applaunch".to_string(), appid.to_string()];
    out.extend(split_args(args));
    out
}

/// Starts an app. Steam starts first when it isn't running; `args` go to the game.
pub fn launch(root: &Path, appid: u32, args: &str) -> Result<(), String> {
    let cmd = applaunch(appid, args);
    if signed_in_as().is_some() {
        return Command::new(exe(root)).args(&cmd).spawn().map(|_| ()).map_err(|e| e.to_string());
    }
    if !steam_running() {
        // a Steam that starts with the game on its command line starts it as soon as it has signed in
        return start(root, &cmd).map(|_| ());
    }
    if args.trim().is_empty() {
        return open_url(&format!("steam://rungameid/{appid}"));
    }
    // a Steam that is still signing in drops -applaunch, so wait for the sign-in first
    signed_in(root)?;
    std::thread::sleep(Duration::from_secs(3));
    Command::new(exe(root)).args(&cmd).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Starts Steam when it isn't running, and waits until it has signed in to any account.
fn signed_in(root: &Path) -> Result<(), String> {
    let proc = if steam_running() { None } else { start(root, &[])? };
    match wait_sign_in(root, None, proc, None, false, Duration::from_secs(300)) {
        Wait::Signed => Ok(()),
        Wait::Closed => Err("Steam closed before it signed in, so the game didn't start. Press Play again to start Steam.".into()),
        _ => Err("Steam has been trying to sign in for five minutes. Its window may be asking for a password or a Steam Guard code: answer it there, then press Play again.".into()),
    }
}

/// The part of Steam's own launch options that is arguments for the game: what follows %command%, or all of it.
pub fn own_args(steam_args: &str) -> String {
    match steam_args.find("%command%") {
        Some(i) => steam_args[i + "%command%".len()..].trim().to_string(),
        None => steam_args.trim().to_string(),
    }
}

/// Starts one of a game's launch choices. Steam has no way to pick one by name except VR, so a VR choice goes through
/// steam://launch/<app>/vr, and any other starts its program straight from the install folder, with Steam told which
/// game it is (SteamAppId), the way Steam itself starts it. `args`: launch options to add. Returns the process when
/// nogames started it itself.
pub fn launch_choice(root: &Path, appid: u32, c: &LaunchCfg, install: &Path, args: &str) -> Result<Option<crate::win::ProcWait>, String> {
    if c.is_vr() {
        return open_url(&format!("steam://launch/{appid}/{}", c.kind)).map(|_| None);
    }
    // the game asks Steam who's signed in, so Steam has to be up first
    if signed_in_as().is_none() {
        signed_in(root)?;
    }
    let program = install.join(c.exe.replace('/', "\\"));
    if !program.exists() {
        return Err(format!("{} isn't in the install folder.", c.exe));
    }
    let dir = if c.dir.trim().is_empty() { program.parent().map(Path::to_path_buf).unwrap_or_else(|| install.to_path_buf()) } else { install.join(c.dir.replace('/', "\\")) };
    let all = [c.args.as_str(), args].iter().filter(|s| !s.trim().is_empty()).copied().collect::<Vec<_>>().join(" ");
    match Command::new(&program).args(split_args(&all)).current_dir(&dir).env("SteamAppId", appid.to_string()).env("SteamGameId", appid.to_string()).spawn() {
        Ok(child) => Ok(crate::win::ProcWait::open(child.id())),
        // a program that asks for admin can't start this way: the shell shows Windows' prompt for it
        Err(e) if e.raw_os_error() == Some(740) => crate::win::shell_start(&program.to_string_lossy(), &all, Some(&dir)),
        Err(e) => Err(format!("Couldn't start {}: {e}", c.exe)),
    }
}

/// How a wait for Steam's sign-in ended.
pub enum Wait {
    Signed,
    /// Steam closed. Closing Steam's sign-in box closes Steam too.
    Closed,
    Stopped,
    /// Steam opened its sign-in box: it had no sign-in for the account, or turned down the one it had. Steam's reason.
    Password(String),
    TimedOut,
}

fn is_steam(pid: u32) -> bool {
    pid != 0 && crate::win::process_path(pid).is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("steam.exe")))
}

fn steam_process() -> Option<crate::win::ProcWait> {
    let (_, pid) = active();
    if is_steam(pid) {
        if let Some(w) = crate::win::ProcWait::open(pid) {
            return Some(w);
        }
    }
    crate::win::running("steam.exe").and_then(crate::win::ProcWait::open)
}

/// Waits for Steam to sign in (`want`: to that account), woken only by events: Steam's registry key (who's signed
/// in), Steam's process ending, `stop`, and with `watch_box` its log folder, where steamui_login.txt says when Steam
/// opens its sign-in box. `proc`: the Steam that nogames just started, else the one running.
pub fn wait_sign_in(root: &Path, want: Option<u32>, proc: Option<crate::win::ProcWait>, stop: Option<&crate::win::Event>, watch_box: bool, limit: Duration) -> Wait {
    use crate::win::{wait_any, DirWatch, KeyWatch};
    let until = Instant::now() + limit;
    let reg = KeyWatch::open(STEAM_KEY);
    let logs = if watch_box { DirWatch::open(&root.join("logs")) } else { None };
    let log = root.join("logs").join("steamui_login.txt");
    let mut read = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
    let mut proc = proc.or_else(steam_process);
    loop {
        let (user, _) = active();
        if user != 0 && want.is_none_or(|w| w == user) && steam_running() {
            return Wait::Signed;
        }
        let Some(p) = proc.as_ref() else { return Wait::Closed };
        if stop.is_some_and(|s| s.is_set()) {
            return Wait::Stopped;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Wait::TimedOut;
        }
        let mut handles = vec![p.handle()];
        let mut slot = |h: Option<windows_sys::Win32::Foundation::HANDLE>| h.map(|h| {
            handles.push(h);
            handles.len() - 1
        });
        let at_stop = slot(stop.map(|s| s.handle()));
        let at_reg = slot(reg.as_ref().map(|r| r.handle()));
        let at_logs = slot(logs.as_ref().map(|l| l.handle()));
        // without the registry watch nothing says when Steam signs in, so it looks again each second
        let cap = if reg.is_some() { left } else { left.min(Duration::from_secs(1)) };
        match wait_any(&handles, Some(cap)) {
            // Steam ended. One that restarts itself to update comes back as a new process.
            Some(0) => proc = steam_process(),
            i if i.is_some() && i == at_stop => return Wait::Stopped,
            i if i.is_some() && i == at_reg => {
                if let Some(r) = &reg {
                    r.arm();
                }
            }
            i if i.is_some() && i == at_logs => {
                if let Some(l) = &logs {
                    l.arm();
                }
                if let Some(why) = login_box(&log, &mut read) {
                    return Wait::Password(why);
                }
            }
            _ => {}
        }
    }
}

/// Reads what Steam added to steamui_login.txt since `read`. When the newest sign-in state is WaitingForCredentials
/// (its sign-in box is up), returns Steam's reason for it.
fn login_box(log: &Path, read: &mut u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(log).ok()?;
    let len = f.metadata().ok()?.len();
    if len < *read {
        // Steam started a new log
        *read = 0;
    }
    f.seek(SeekFrom::Start(*read)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    // only whole lines: the rest is read once Steam finishes writing it
    let end = buf.iter().rposition(|&b| b == b'\n')? + 1;
    *read += end as u64;
    let text = String::from_utf8_lossy(&buf[..end]);
    let state = text.lines().filter_map(|l| l.split_once("SetLoginState: ").map(|(_, s)| s.trim().to_string())).last()?;
    let (name, why) = state.split_once(" - ").unwrap_or((state.as_str(), ""));
    (name == "WaitingForCredentials").then(|| why.to_string())
}

/// Starts Steam in the tray with no window, with `extra` on its command line (a game to start once it has signed
/// in). Returns Steam's process. A sign-in that stopped working shows Steam's sign-in box.
pub fn start(root: &Path, extra: &[String]) -> Result<Option<crate::win::ProcWait>, String> {
    if !steam_running() {
        skip_chooser(root);
        // left over when Steam was killed: it would read as signed in before Steam is
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(format!(r"{STEAM_KEY}\ActiveProcess"), winreg::enums::KEY_SET_VALUE) {
            let _ = k.set_value("ActiveUser", &0u32);
        }
    }
    let child = Command::new(exe(root)).arg("-silent").args(extra).spawn().map_err(|e| format!("Couldn't start Steam: {e}"))?;
    Ok(crate::win::ProcWait::open(child.id()))
}

pub fn start_hidden(root: &Path) -> Result<(), String> {
    start(root, &[]).map(|_| ())
}

/// Turns off Steam's "Ask which account to use each time Steam starts". With it on, every start shows an account
/// picker and ignores the account nogames chose. Steam rewrites config.vdf as it closes, so this runs while it's closed.
/// It edits the one line, leaving the rest of the file as Steam wrote it.
fn skip_chooser(root: &Path) {
    let path = root.join("config").join("config.vdf");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let Some(at) = text.find("\"AlwaysShowUserChooser\"") else { return };
    let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let line = &text[at..end];
    if line.contains("\"1\"") {
        let _ = std::fs::write(&path, format!("{}{}{}", &text[..at], line.replacen("\"1\"", "\"0\"", 1), &text[end..]));
    }
}

/// Sets games to update as soon as Steam starts. Steam puts off the update of a game not played lately, by hours or
/// days: the manifest's `ScheduledAutoUpdate` is the time it will start, and Steam starts it the moment that time has
/// passed. So this moves the time into the past. It also sets Steam's "High priority" (`AutoUpdateBehavior` 2), which
/// by itself only puts the game ahead of other downloads. Steam rewrites these files while it runs, so Steam has to
/// be closed. Returns how many games are set.
pub fn update_first(root: &Path, appids: &[u32]) -> usize {
    let due = (crate::model::now() - 600).to_string();
    let mut n = 0;
    for lib in libraries(root) {
        for a in appids {
            let path = lib.join("steamapps").join(format!("appmanifest_{a}.acf"));
            let Some(mut v) = std::fs::read_to_string(&path).ok().and_then(|t| vdf::parse(&t)) else { continue };
            let Some(state) = v.get_mut("AppState") else { continue };
            state.set("AutoUpdateBehavior", "2");
            state.set("ScheduledAutoUpdate", &due);
            if std::fs::write(&path, vdf::write(&v)).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Waits until Steam has started updating one of these games, or has already finished one. False when `limit` passes
/// first.
pub fn update_started(root: &Path, appids: &[u32], limit: Duration) -> bool {
    // update running or started, or no update needed any more
    wait_flags(root, appids, limit, |flags| flags.iter().any(|f| f.is_some_and(|f| f & (256 | 1024) != 0 || f & 2 == 0)))
}

/// Waits until none of these games has an update waiting or running (a game that's gone counts as done). False when
/// `limit` passes first.
pub fn updates_done(root: &Path, appids: &[u32], limit: Duration) -> bool {
    wait_flags(root, appids, limit, |flags| flags.iter().all(|f| f.map_or(true, |f| f & (2 | 256 | 1024) == 0)))
}

/// Waits until `ok` holds for these games' state flags (None: no manifest). Steam writes a game's manifest as its
/// update starts and as it ends, so this follows the library folders instead of asking on a timer.
fn wait_flags(root: &Path, appids: &[u32], limit: Duration, ok: impl Fn(&[Option<u32>]) -> bool) -> bool {
    use notify::{RecursiveMode, Watcher};
    let dirs: Vec<PathBuf> = libraries(root).into_iter().map(|l| l.join("steamapps")).collect();
    let now = || {
        let flags: Vec<Option<u32>> = appids
            .iter()
            .map(|a| {
                dirs.iter().find_map(|d| {
                    let text = std::fs::read_to_string(d.join(format!("appmanifest_{a}.acf"))).ok()?;
                    vdf::parse(&text)?.get("AppState")?.num("StateFlags")
                })
            })
            .collect();
        ok(&flags)
    };
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let Ok(mut watcher) = notify::recommended_watcher(move |_| {
        let _ = tx.send(());
    }) else {
        return now();
    };
    for d in &dirs {
        let _ = watcher.watch(d, RecursiveMode::NonRecursive);
    }
    let end = Instant::now() + limit;
    loop {
        if now() {
            return true;
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || rx.recv_timeout(left).is_err() {
            return now();
        }
    }
}

/// Tells Steam which saved account to sign in with when it next starts.
pub fn sign_in_next(root: &Path, acct: &Account) -> Result<(), String> {
    if acct.account_name.is_empty() {
        return Err("Steam has no saved sign-in for that account.".into());
    }
    let path = root.join("config").join("loginusers.vdf");
    if let Some(mut v) = std::fs::read_to_string(&path).ok().and_then(|t| vdf::parse(&t)) {
        if let Some(users) = v.get_mut("users") {
            let keys_in_use: Vec<&str> = ["MostRecent", "AllowAutoLogin", "AutoLogin"]
                .into_iter()
                .filter(|k| users.entries().iter().any(|(_, u)| u.get(k).is_some()))
                .collect();
            let keys: Vec<&str> = if keys_in_use.is_empty() { vec!["MostRecent", "AllowAutoLogin"] } else { keys_in_use };
            if let Vdf::Map(m) = users {
                for (id, u) in m.iter_mut() {
                    let me = *id == acct.id64;
                    for k in &keys {
                        if me || u.get(k).is_some() {
                            u.set(k, if me { "1" } else { "0" });
                        }
                    }
                }
            }
        }
        let _ = std::fs::write(&path, vdf::write(&v));
    }
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let (k, _) = hk.create_subkey(STEAM_KEY).map_err(|e| e.to_string())?;
    k.set_value("AutoLoginUser", &acct.account_name).map_err(|e| e.to_string())?;
    k.set_value("RememberPassword", &1u32).map_err(|e| e.to_string())
}

/// Closes Steam the way its own Exit does, so it saves its files and finishes a cloud sync first, and waits on the
/// process handles of Steam and its web helpers until they end. Kills Steam if it hasn't gone after 30 seconds.
pub fn close(root: &Path) {
    let (_, pid) = active();
    let pid = if is_steam(pid) { Some(pid) } else { crate::win::running("steam.exe") };
    let Some(pid) = pid else { return };
    let Some(wait) = crate::win::ProcWait::open(pid) else { return };
    let helpers: Vec<_> = crate::win::processes().into_iter().filter(|p| p.name.eq_ignore_ascii_case("steamwebhelper.exe")).filter_map(|p| crate::win::ProcWait::open(p.pid)).collect();
    let _ = Command::new(exe(root)).arg("-shutdown").spawn();
    if !wait.wait(Some(Duration::from_secs(30))) {
        crate::win::kill(pid);
        wait.wait(Some(Duration::from_secs(5)));
    }
    // the helpers end a moment after Steam
    let handles: Vec<_> = helpers.iter().map(|h| h.handle()).collect();
    crate::win::wait_all(&handles, Duration::from_secs(3));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_choices() {
        let cfg = |key: &str, kind: &str, exe: &str, args: &str, arch: &str, beta: &str| LaunchCfg { key: key.into(), kind: kind.into(), exe: exe.into(), args: args.into(), osarch: arch.into(), beta: beta.into(), ..Default::default() };
        let info = |launch: Vec<LaunchCfg>| AppInfo { launch, ..Default::default() };
        // one program built twice (64 and 32-bit) is no choice
        assert!(choices(Some(&info(vec![cfg("0", "", "tf_win64.exe", "-steam", "64", ""), cfg("6", "", "tf.exe", "-steam", "32", "")])), "").is_empty());
        // a beta's entry shows only on that beta
        let cp = info(vec![cfg("1", "default", "redprelauncher.exe", "", "", ""), cfg("2", "default", "bin/x64/Cyberpunk2077.exe", "", "", "pc_preview_a")]);
        assert!(choices(Some(&cp), "").is_empty());
        assert_eq!(choices(Some(&cp), "pc_preview_a").len(), 2);
        // VR and desktop
        let vrc = choices(Some(&info(vec![cfg("0", "vr", "VRChat.exe", "", "", ""), cfg("1", "option1", "VRChat.exe", "--no-vr", "", "")])), "");
        assert_eq!(vrc.iter().map(LaunchCfg::tag).collect::<Vec<_>>(), ["VR", "Other"]);
        assert_eq!(vrc[1].label(), "VRChat.exe --no-vr");
        assert_eq!(own_args("-novid -high"), "-novid -high");
        assert_eq!(own_args("PROTON_LOG=1 %command% -dx11"), "-dx11");
    }

    #[test]
    fn args() {
        assert_eq!(split_args(r#"--launcher-skip -skipStartScreen "a b""#), vec!["--launcher-skip", "-skipStartScreen", "a b"]);
        assert!(split_args("  ").is_empty());
    }

    #[test]
    fn ids() {
        assert_eq!(id32_of("76561199001548588"), Some(1041282860));
    }
}
