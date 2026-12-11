//! Every launcher besides Steam: Epic, HoYoPlay, GRYPHLINK, Riot, Battle.net, Ubisoft Connect, GOG, the Modrinth
//! App, plus installed programs and shortcuts (desktop, Start menu) for everything that has no launcher.

use crate::model::{Candidate, Status};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

/// How a game starts.
#[derive(Debug, Clone)]
pub enum Launch {
    Steam(u32),
    /// A program, shortcut or link opened through the shell.
    Shell { target: String, args: String, dir: Option<PathBuf> },
}

/// A game (or app) a source found.
#[derive(Debug, Clone)]
pub struct Found {
    pub id: String,
    pub source: &'static str,
    pub kind: String,
    pub name: String,
    pub installed: bool,
    pub dir: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    pub size: Option<u64>,
    pub last_played: Option<i64>,
    pub playtime: Option<u64>,
    pub detail: Option<String>,
    pub launcher: Option<String>,
    pub launch: Option<Launch>,
    /// "Open in <launcher>": what to open.
    pub open_in: Option<Launch>,
    /// Art files on disk by kind (icon, cover, hero, logo).
    pub art: HashMap<String, PathBuf>,
    /// Art online by kind.
    pub art_urls: HashMap<String, String>,
    pub status: Option<Status>,
    pub store_url: Option<String>,
    pub steam_app: Option<u32>,
    pub owners: Vec<String>,
    /// The launch choices Steam offers for it (VR or desktop, safe mode), when it has more than one.
    pub choices: Vec<crate::steam::LaunchCfg>,
    /// How it's removed from the PC.
    pub uninstall: Option<Uninstall>,
    /// What the launcher says about the installed version, to look for an update.
    pub check: Option<crate::updates::Check>,
}

/// How a game is removed from the PC.
#[derive(Debug, Clone)]
pub enum Uninstall {
    /// Steam removes it, and asks first.
    Steam(u32),
    /// legendary removes a game it installed.
    Legendary,
    /// The uninstaller Windows lists for it, or its launcher's uninstall command.
    Run { target: String, args: String },
    /// Only its launcher removes it: opens the launcher on it.
    Launcher,
    /// Nothing removes it: its own folder goes to the Recycle Bin once the user agrees.
    Recycle(PathBuf),
    /// Nothing removes it and its folder holds other things too: opens the folder.
    Folder(PathBuf),
}

impl Uninstall {
    /// What the window shows: steam, legendary, program, launcher, recycle or folder.
    pub fn kind(&self) -> &'static str {
        match self {
            Uninstall::Steam(_) => "steam",
            Uninstall::Legendary => "legendary",
            Uninstall::Run { .. } => "program",
            Uninstall::Launcher => "launcher",
            Uninstall::Recycle(_) => "recycle",
            Uninstall::Folder(_) => "folder",
        }
    }

    /// An uninstall entry's command (the plain one, so the uninstaller shows and asks).
    fn of(p: &Program) -> Option<Self> {
        let cmd = if p.uninstall.is_empty() { &p.quiet } else { &p.uninstall };
        split_command(cmd).map(|(target, args)| Uninstall::Run { target, args })
    }
}

/// A command line split into its program and the rest. The program may be quoted or not, spaces and all
/// (`C:\Program Files\HoYoPlay\launcher.exe --uninstall_game=hk4e_global`).
pub fn split_command(cmd: &str) -> Option<(String, String)> {
    let c = cmd.trim();
    if c.is_empty() {
        return None;
    }
    if let Some(rest) = c.strip_prefix('"') {
        let (prog, args) = rest.split_once('"').unwrap_or((rest, ""));
        return Some((prog.to_string(), args.trim().to_string()));
    }
    // ASCII lower case keeps every byte where it was
    let end = c.to_ascii_lowercase().find(".exe").map(|i| i + 4).filter(|&e| c[e..].is_empty() || c[e..].starts_with(' '));
    let end = end.unwrap_or_else(|| c.find(' ').unwrap_or(c.len()));
    Some((c[..end].to_string(), c[end..].trim().to_string()))
}

impl Found {
    pub fn new(id: String, source: &'static str, name: String) -> Self {
        Found {
            id,
            source,
            kind: "game".into(),
            name,
            installed: true,
            dir: None,
            exe: None,
            size: None,
            last_played: None,
            playtime: None,
            detail: None,
            launcher: None,
            launch: None,
            open_in: None,
            art: HashMap::new(),
            art_urls: HashMap::new(),
            status: None,
            store_url: None,
            steam_app: None,
            owners: Vec::new(),
            choices: Vec::new(),
            uninstall: None,
            check: None,
        }
    }
}

fn exists(p: &Path) -> Option<PathBuf> {
    p.exists().then(|| p.to_path_buf())
}

fn reg_str(k: &RegKey, name: &str) -> Option<String> {
    k.get_value::<String, _>(name).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn program_data() -> PathBuf {
    std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}
pub fn app_data() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
}
pub fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default()
}

// ── installed programs (the registry's uninstall list) ──

#[derive(Debug, Clone)]
pub struct Program {
    pub key: String,
    pub name: String,
    pub publisher: String,
    pub dir: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    pub uninstall: String,
    pub quiet: String,
}

pub fn programs() -> Vec<Program> {
    let mut out = Vec::new();
    let places = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];
    for (hive, path) in places {
        let Ok(root) = RegKey::predef(hive).open_subkey(path) else { continue };
        for key in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey(&key) else { continue };
            let Some(name) = reg_str(&k, "DisplayName") else { continue };
            if k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
                continue;
            }
            let clean = |s: String| PathBuf::from(s.trim_matches('"').trim_end_matches(['\\', '/']).replace('/', "\\"));
            let icon = reg_str(&k, "DisplayIcon").map(|s| {
                let s = s.trim_matches('"').to_string();
                // "C:\x\game.exe,0"
                clean(s.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).map(|(p, _)| p.to_string()).unwrap_or(s))
            });
            out.push(Program {
                key,
                name,
                publisher: reg_str(&k, "Publisher").unwrap_or_default(),
                dir: reg_str(&k, "InstallLocation").map(clean).filter(|p| p.exists()),
                icon: icon.filter(|p| p.exists()),
                uninstall: reg_str(&k, "UninstallString").unwrap_or_default(),
                quiet: reg_str(&k, "QuietUninstallString").unwrap_or_default(),
            });
        }
    }
    out
}

/// A folder path for comparing: lower case, backslashes, no slash at the end.
pub fn dir_key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Whether `inner` is `outer` or inside it.
pub fn within(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (dir_key(inner), dir_key(outer));
    !o.is_empty() && (i == o || i.starts_with(&format!("{o}\\")))
}

/// Folders that hold many programs or a person's files, never one game's own folder: a drive, the user's folders,
/// Program Files, AppData, a launcher's games folder, the user's own game folders.
pub fn is_container(dir: &Path, roots: &[String]) -> bool {
    let key = dir_key(dir);
    if key.len() <= 3 || dir.parent().is_none() {
        return true;
    }
    let shared = ["USERPROFILE", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData", "APPDATA", "LOCALAPPDATA", "PUBLIC", "SystemRoot", "TEMP"];
    if shared.iter().filter_map(std::env::var_os).any(|v| dir_key(Path::new(&v)) == key) || roots.iter().any(|r| dir_key(Path::new(r)) == key) {
        return true;
    }
    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    // C:\Users\<name>
    if dir.parent().and_then(|p| p.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("users")) {
        return true;
    }
    [
        "games", "common", "steamapps", "steamlibrary", "desktop", "downloads", "documents", "my games", "programs", "users", "versions", "appdata",
        "local", "roaming", "locallow", "temp", "onedrive", "program files", "program files (x86)", "windows", "epic games", "riot games", "gog games",
        "gog galaxy", "ubisoft game launcher", "xboxgames",
    ]
    .contains(&name.as_str())
}

/// Folders inside a game's own that hold its program: bin\x64, Binaries\Win64, _retail_, osu!'s current.
const PROGRAM_SUBFOLDERS: &[&str] = &["bin", "bin64", "bin32", "binaries", "win64", "win32", "x64", "x86", "_retail_", "_classic_", "_classic_era_", "_ptr_", "current", "release", "shipping"];

/// The folder a game lives in, from its program (or a file inside it) and the folder its shortcut starts in. Walks up
/// past folders that only hold the program, and past an Unreal game's project folder to the one with Engine beside
/// it. An uninstall entry's folder above the program wins when its name matches the game. None when the program sits
/// right in a shared folder such as Downloads.
pub fn game_root(target: &Path, start_in: Option<&Path>, name: &str, progs: &[Program], roots: &[String]) -> Option<PathBuf> {
    let mut dir = if target.is_absolute() { target.parent()?.to_path_buf() } else { start_in?.to_path_buf() };
    while dir.file_name().is_some_and(|n| PROGRAM_SUBFOLDERS.contains(&n.to_string_lossy().to_lowercase().as_str())) {
        match dir.parent() {
            Some(p) if !is_container(p, roots) => dir = p.to_path_buf(),
            _ => break,
        }
    }
    if let Some(p) = dir.parent().filter(|p| p.join("Engine").is_dir() && !is_container(p, roots)) {
        if dir.join("Binaries").is_dir() || dir.join("Content").is_dir() {
            dir = p.to_path_buf();
        }
    }
    // a folder that holds nothing but the game's folder (an archive unpacked into a folder of its own) is the game's too
    while let Some(p) = dir.parent().filter(|p| !is_container(p, roots) && std::fs::read_dir(p).is_ok_and(|rd| rd.count() == 1)) {
        dir = p.to_path_buf();
    }
    let key = crate::library::name_key(name);
    let named = |p: &Program| {
        let k = crate::library::name_key(&p.name);
        !k.is_empty() && !key.is_empty() && (k.contains(&key) || key.contains(&k))
    };
    // the folder an installer put it in, up to three levels above
    let mut up = Some(dir.as_path());
    for _ in 0..4 {
        let Some(d) = up.filter(|d| !is_container(d, roots)) else { break };
        let k = dir_key(d);
        if progs.iter().any(|p| p.dir.as_ref().is_some_and(|pd| dir_key(pd) == k) && (d == dir || named(p))) {
            return Some(d.to_path_buf());
        }
        up = d.parent();
    }
    (!is_container(&dir, roots)).then_some(dir)
}

/// The uninstall entry Windows keeps for a game in `dir` called `name`: one for that very folder, one for a folder
/// above it with the game's name, or one with exactly the game's name and no folder of its own.
pub fn uninstall_entry<'a>(dir: Option<&Path>, name: &str, progs: &'a [Program], roots: &[String]) -> Option<&'a Program> {
    let key = crate::library::name_key(name);
    let has_cmd = |p: &&Program| !p.uninstall.is_empty() || !p.quiet.is_empty();
    if let Some(d) = dir {
        let k = dir_key(d);
        if let Some(p) = progs.iter().filter(has_cmd).find(|p| p.dir.as_ref().is_some_and(|pd| dir_key(pd) == k)) {
            return Some(p);
        }
        let named = progs.iter().filter(has_cmd).find(|p| {
            let pk = crate::library::name_key(&p.name);
            !key.is_empty() && (pk.contains(&key) || key.contains(&pk)) && pk.len() >= 3 && p.dir.as_ref().is_some_and(|pd| !is_container(pd, roots) && within(d, pd))
        });
        if named.is_some() {
            return named;
        }
    }
    progs.iter().filter(has_cmd).find(|p| p.dir.is_none() && !key.is_empty() && crate::library::name_key(&p.name) == key)
}

// ── Epic Games ──

/// Where the Epic launcher keeps a manifest (.item) for each game it installed.
pub fn epic_manifests() -> PathBuf {
    program_data().join(r"Epic\EpicGamesLauncher\Data\Manifests")
}

pub fn epic() -> Vec<Found> {
    let Ok(rd) = std::fs::read_dir(epic_manifests()) else { return Vec::new() };
    let catalog = epic_catalog();
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("item")) {
            continue;
        }
        let Some(j) = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
        let s = |k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let app = s("AppName");
        let main = s("MainGameAppName");
        let exe_rel = s("LaunchExecutable");
        // add-ons (LEGO Fortnite in Fortnite's folder) have no program of their own
        if app.is_empty() || exe_rel.is_empty() || (!main.is_empty() && main != app) {
            continue;
        }
        let loc = PathBuf::from(s("InstallLocation"));
        let mut f = Found::new(format!("epic:{app}"), "epic", s("DisplayName"));
        f.exe = exists(&loc.join(&exe_rel));
        f.dir = Some(loc);
        f.size = j.get("InstallSize").and_then(|v| v.as_u64());
        f.launcher = Some("Epic Games".into());
        let (ns, item) = (s("CatalogNamespace"), s("CatalogItemId"));
        if let Some(images) = catalog.get(&item) {
            f.art_urls = epic_art(images);
        }
        f.launch = Some(shell(&format!("com.epicgames.launcher://apps/{ns}%3A{item}%3A{app}?action=launch&silent=true")));
        f.open_in = Some(shell("com.epicgames.launcher://library"));
        // the launcher installed it and keeps its own record of it, so the launcher removes it
        f.uninstall = Some(Uninstall::Launcher);
        if j.get("bIsIncompleteInstall").and_then(|v| v.as_bool()) == Some(true) {
            f.status = Some(Status { state: "downloading".into(), note: Some("Installing in Epic Games".into()), ..Default::default() });
        }
        f.detail = Some(s("AppVersionString")).filter(|v| !v.is_empty()).map(|v| format!("Version {v}"));
        out.push(f);
    }
    out
}

/// An Epic game's pictures by kind, from its key images by type: tall box art, the wide key art, the logo.
pub fn epic_art(images: &[(String, String)]) -> HashMap<String, String> {
    let pick = |types: &[&str]| types.iter().find_map(|t| images.iter().find(|(ty, _)| ty == t).map(|(_, u)| u.clone()));
    let mut out = HashMap::new();
    for (kind, types) in [
        ("cover", &["DieselGameBoxTall", "OfferImageTall", "Thumbnail"][..]),
        ("hero", &["DieselGameBox", "OfferImageWide"][..]),
        ("header", &["DieselGameBox", "OfferImageWide"][..]),
        ("logo", &["DieselGameBoxLogo"][..]),
    ] {
        if let Some(u) = pick(types) {
            out.insert(kind.to_string(), u);
        }
    }
    out
}

/// Epic's catalog as the launcher keeps it on disk (base64 JSON): each item's pictures by type, by catalog item id.
fn epic_catalog() -> HashMap<String, Vec<(String, String)>> {
    use base64::Engine;
    let p = program_data().join(r"Epic\EpicGamesLauncher\Data\Catalog\catcache.bin");
    let Some(items) = std::fs::read(&p)
        .ok()
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b.trim_ascii()).ok())
        .and_then(|j| serde_json::from_slice::<Vec<serde_json::Value>>(&j).ok())
    else {
        return HashMap::new();
    };
    items
        .iter()
        .filter_map(|it| {
            let id = it.get("id")?.as_str()?.to_string();
            let images = it.get("keyImages")?.as_array()?.iter().filter_map(|k| Some((k.get("type")?.as_str()?.to_string(), k.get("url")?.as_str()?.to_string()))).collect();
            Some((id, images))
        })
        .collect()
}

fn shell(target: &str) -> Launch {
    Launch::Shell { target: target.into(), args: String::new(), dir: None }
}

// ── HoYoPlay ──

const HOYO: &[(&str, &str, &str)] = &[
    ("hk4e", "Genshin Impact", "GenshinImpact.exe"),
    ("hkrpg", "Honkai: Star Rail", "StarRail.exe"),
    ("nap", "Zenless Zone Zero", "ZenlessZoneZero.exe"),
    ("bh3", "Honkai Impact 3rd", "BH3.exe"),
    ("hyg", "Petit Planet", "PetitPlanet.exe"),
];

pub fn hoyoplay(progs: &[Program]) -> Vec<Found> {
    let mut out = Vec::new();
    for (root, cn) in [(r"Software\Cognosphere\HYP\1_0", false), (r"Software\miHoYo\HYP\1_1", true), (r"Software\miHoYo\HYP\1_0", true)] {
        let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(root) else { continue };
        let launcher = reg_str(&k, "InstallPath").map(|p| PathBuf::from(p).join("launcher.exe")).filter(|p| p.exists());
        for biz in k.enum_keys().flatten() {
            let Ok(g) = k.open_subkey(&biz) else { continue };
            let Some(dir) = reg_str(&g, "GameInstallPath").map(PathBuf::from).filter(|p| p.exists()) else { continue };
            // a download HoYoPlay hasn't finished still has a folder, and an uninstall entry, but no program yet
            if std::fs::read_dir(&dir).map_or(true, |mut d| d.next().is_none()) {
                continue;
            }
            let prefix = biz.split('_').next().unwrap_or(&biz);
            let known = HOYO.iter().find(|(p, _, _)| *p == prefix);
            let exe = known.and_then(|(_, _, e)| exists(&dir.join(e))).or_else(|| first_game_exe(&dir));
            let name = known
                .map(|(_, n, _)| n.to_string())
                .or_else(|| exe.as_ref().map(|e| e.file_stem().unwrap_or_default().to_string_lossy().into_owned()))
                .unwrap_or_else(|| biz.clone());
            let mut f = Found::new(format!("hoyo:{biz}"), "hoyoplay", name);
            f.installed = exe.is_some();
            f.launch = exe.as_ref().map(|e| Launch::Shell { target: e.to_string_lossy().into(), args: String::new(), dir: Some(dir.clone()) });
            if let Some(l) = &launcher {
                f.open_in = Some(Launch::Shell { target: l.to_string_lossy().into(), args: format!("--game={biz}"), dir: None });
            }
            let entry = progs.iter().find(|p| p.uninstall.contains(&format!("--uninstall_game={biz}")));
            f.uninstall = entry.and_then(Uninstall::of).or_else(|| {
                launcher.as_ref().map(|l| Uninstall::Run { target: l.to_string_lossy().into(), args: format!("--uninstall_game={biz}") })
            });
            let icon = reg_str(&g, "GameIconPath").map(PathBuf::from).filter(|p| p.exists()).or_else(|| entry.and_then(|p| p.icon.clone()));
            if let Some(icon) = icon {
                f.art.insert("icon".into(), icon);
            }
            if let Some(have) = ini_value(&dir.join("config.ini"), "game_version") {
                f.check = Some(crate::updates::Check::Hoyo { biz: biz.clone(), cn, have });
            }
            f.launcher = Some("HoYoPlay".into());
            f.exe = exe;
            f.dir = Some(dir);
            f.detail = Some(biz.clone());
            out.push(f);
        }
    }
    out
}

/// A `key=value` line's value in an .ini file.
pub fn ini_value(path: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim().to_string()).filter(|v| !v.is_empty())
    })
}

/// The game's program in its folder: the largest exe that isn't a crash reporter or helper.
fn first_game_exe(dir: &Path) -> Option<PathBuf> {
    let skip = ["unitycrashhandler", "crashreport", "uninstall", "unins", "platformprocess", "qtwebengine", "launcher", "updater", "vc_redist", "dxsetup", "setting", "config"];
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")))
        .filter(|p| {
            let n = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            !skip.iter().any(|s| n.contains(s))
        })
        .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
}

// ── GRYPHLINK (Hypergryph) ──

pub fn gryphlink(progs: &[Program]) -> Vec<Found> {
    let mut out = Vec::new();
    let Some(dir) = progs.iter().find(|p| p.name.eq_ignore_ascii_case("GRYPHLINK")).and_then(|p| p.dir.clone()) else { return out };
    let launcher = dir.join("Launcher.exe");
    let Ok(rd) = std::fs::read_dir(dir.join("games")) else { return out };
    for e in rd.flatten() {
        let gdir = e.path();
        if !gdir.is_dir() || std::fs::read_dir(&gdir).map_or(true, |mut d| d.next().is_none()) {
            continue;
        }
        // a download the launcher hasn't finished has a folder named after the game but no program yet
        let exe = first_game_exe(&gdir);
        let folder = gdir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let stem = exe.as_ref().map(|e| e.file_stem().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_else(|| folder.trim_end_matches(" Game").to_string());
        let (name, code) = match stem.to_lowercase().as_str() {
            "endfield" => ("Arknights: Endfield".to_string(), "EndField".to_string()),
            _ => (stem.clone(), stem.clone()),
        };
        let mut f = Found::new(format!("gryph:{code}"), "gryphline", name);
        f.installed = exe.is_some();
        f.launch = exe.as_ref().map(|e| Launch::Shell { target: e.to_string_lossy().into(), args: String::new(), dir: Some(gdir.clone()) });
        if launcher.exists() {
            f.open_in = Some(Launch::Shell { target: launcher.to_string_lossy().into(), args: format!("--game={code}"), dir: None });
            // the launcher has no uninstall command for a game, only a button on its page
            f.uninstall = Some(Uninstall::Launcher);
        }
        if let Some((appcode, channel)) = GRYPH.iter().find(|(c, _, _)| c.eq_ignore_ascii_case(&code)).map(|(_, a, ch)| (*a, *ch)) {
            if let Some(have) = std::fs::read(gdir.join("game_files")).ok().map(|b| crate::updates::md5_hex(&b)) {
                f.check = Some(crate::updates::Check::Gryph { appcode: appcode.into(), channel, have });
            }
        }
        // the launcher keeps the game's icon under %APPDATA%\Gryphline\<id>\icon\<game>.ico
        if let Ok(rd) = std::fs::read_dir(app_data().join("Gryphline")) {
            for d in rd.flatten() {
                let ico = d.path().join("icon").join(format!("{}.ico", stem.to_lowercase()));
                if ico.exists() {
                    f.art.insert("icon".into(), ico);
                    break;
                }
            }
        }
        f.launcher = Some("GRYPHLINK".into());
        f.exe = exe;
        f.dir = Some(gdir);
        out.push(f);
    }
    out
}

/// GRYPHLINK's games by the code its --game= takes, with the app code and channel its update service knows them by.
const GRYPH: &[(&str, &str, u32)] = &[("EndField", "YDUTE5gscDZ229CW", 6)];

// ── Riot ──

pub fn riot(progs: &[Program]) -> Vec<Found> {
    let mut out = Vec::new();
    let meta = program_data().join(r"Riot Games\Metadata");
    let client = std::fs::read_to_string(program_data().join(r"Riot Games\RiotClientInstalls.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j.get("rc_default").or_else(|| j.get("rc_live")).and_then(|v| v.as_str()).map(|s| PathBuf::from(s.replace('/', "\\"))))
        .filter(|p| p.exists());
    let Some(client) = client else { return out };
    let Ok(rd) = std::fs::read_dir(&meta) else { return out };
    for e in rd.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        let Some((product, line)) = id.split_once('.') else { continue };
        if line.contains('.') {
            continue; // league_of_legends.live.game_patch
        }
        let name = match product {
            "valorant" => "VALORANT",
            "league_of_legends" => "League of Legends",
            "bacon" => "Legends of Runeterra",
            "lion" => "2XKO",
            _ => continue, // Teamfight Tactics starts from League
        };
        let yaml = std::fs::read_to_string(e.path().join(format!("{id}.product_settings.yaml"))).unwrap_or_default();
        let dir = yaml
            .lines()
            .find_map(|l| l.trim().strip_prefix("product_install_full_path:"))
            .map(|v| PathBuf::from(v.trim().trim_matches('"').replace('/', "\\")))
            .filter(|p| p.exists());
        let Some(dir) = dir else { continue };
        let mut f = Found::new(format!("riot:{id}"), "riot", name.into());
        let args = format!("--launch-product={product} --launch-patchline={line}");
        f.launch = Some(Launch::Shell { target: client.to_string_lossy().into(), args: args.clone(), dir: None });
        f.open_in = Some(Launch::Shell { target: client.to_string_lossy().into(), args: String::new(), dir: None });
        if let Some(ico) = exists(&e.path().join(format!("{id}.ico"))) {
            f.art.insert("icon".into(), ico);
        }
        f.uninstall = progs.iter().find(|p| p.key.eq_ignore_ascii_case(&format!("Riot Game {id}"))).and_then(Uninstall::of).or_else(|| {
            Some(Uninstall::Run { target: client.to_string_lossy().into(), args: format!("--uninstall-product={product} --uninstall-patchline={line}") })
        });
        // the client's own verdict, and the release it has, to compare with the newest one
        let status = std::fs::read_to_string(e.path().join(format!("{id}.update-status.json"))).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        let flagged = status.as_ref().is_some_and(|j| ["updateAvailable", "updateRequired"].iter().any(|k| j.pointer(&format!("/status/{k}")).and_then(|v| v.as_bool()) == Some(true)));
        let ok = std::fs::read_to_string(e.path().join(format!("{id}.ok"))).unwrap_or_default();
        let lines: Vec<&str> = ok.lines().map(str::trim).collect();
        if let Some(have) = lines.first().filter(|l| l.starts_with("http")) {
            f.check = Some(crate::updates::Check::Riot {
                product: product.into(),
                line: line.into(),
                shard: lines.get(3).copied().unwrap_or("").to_string(),
                have: have.to_string(),
                flagged,
            });
        }
        f.launcher = Some("Riot Client".into());
        f.dir = Some(dir);
        out.push(f);
    }
    out
}

// ── Battle.net ──

/// Battle.net's install id to the code its --exec="launch <code>" takes.
const BNET: &[(&str, &str)] = &[
    ("prometheus", "Pro"),
    ("wow", "WoW"),
    ("wow_classic", "WoWC"),
    ("fenris", "Fen"),
    ("diablo3", "D3"),
    ("osi", "OSI"),
    ("hs_beta", "WTCG"),
    ("hero", "Hero"),
    ("s2", "S2"),
    ("s1", "S1"),
    ("w3", "W3"),
    ("odin", "ODIN"),
    ("lazarus", "LAZR"),
    ("viper", "VIPR"),
    ("zeus", "ZEUS"),
    ("fore", "FORE"),
    ("auks", "AUKS"),
    ("rtro", "RTRO"),
    ("wlby", "WLBY"),
    ("anbs", "ANBS"),
];

pub fn battlenet(progs: &[Program]) -> Vec<Found> {
    let mut out = Vec::new();
    let bnet = progs.iter().find(|p| p.uninstall.contains("--uid=battle.net")).and_then(|p| p.icon.clone()).or_else(|| {
        exists(Path::new(r"C:\Program Files (x86)\Battle.net\Battle.net.exe"))
    });
    for p in progs {
        let Some(uid) = p.uninstall.split("--uid=").nth(1).map(|s| s.split_whitespace().next().unwrap_or("").trim_matches('"').to_string()) else { continue };
        if uid == "battle.net" || !p.uninstall.contains("Blizzard") {
            continue;
        }
        let mut f = Found::new(format!("bnet:{uid}"), "battlenet", p.name.clone());
        let code = BNET.iter().find(|(u, _)| uid.starts_with(u)).map(|(_, c)| *c);
        match (&bnet, code) {
            (Some(b), Some(code)) => f.launch = Some(Launch::Shell { target: b.to_string_lossy().into(), args: format!("--exec=\"launch {code}\""), dir: None }),
            (_, _) => f.launch = p.icon.as_ref().map(|i| Launch::Shell { target: i.to_string_lossy().into(), args: String::new(), dir: p.dir.clone() }),
        }
        if let Some(b) = &bnet {
            f.open_in = Some(Launch::Shell { target: b.to_string_lossy().into(), args: String::new(), dir: None });
        }
        f.uninstall = Uninstall::of(p);
        if let Some((product, region, have)) = p.dir.as_ref().and_then(|d| build_info(&d.join(".build.info"))) {
            f.check = Some(crate::updates::Check::Bnet { product, region, have });
        }
        f.exe = p.icon.clone();
        f.dir = p.dir.clone();
        f.launcher = Some("Battle.net".into());
        out.push(f);
    }
    out
}

/// A Blizzard game's product, region, and version from its .build.info: a table split by |, whose header names each
/// column (Version!STRING:0). The active row counts.
pub fn build_info(path: &Path) -> Option<(String, String, String)> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut rows = text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split('|').map(str::trim).collect::<Vec<_>>());
    let head = rows.next()?;
    let col = |name: &str| head.iter().position(|h| h.split('!').next().is_some_and(|n| n.eq_ignore_ascii_case(name)));
    let (active, version, branch, product) = (col("Active"), col("Version"), col("Branch"), col("Product"));
    let r = rows.find(|r| active.and_then(|i| r.get(i)).is_none_or(|a| *a == "1"))?;
    let get = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.to_string()).filter(|s| !s.is_empty());
    Some((get(product)?, get(branch)?, get(version)?))
}

// ── Ubisoft Connect ──

pub fn ubisoft(progs: &[Program]) -> Vec<Found> {
    let mut out = Vec::new();
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs") else { return out };
    for id in k.enum_keys().flatten() {
        let Ok(g) = k.open_subkey(&id) else { continue };
        let Some(dir) = reg_str(&g, "InstallDir").map(|d| PathBuf::from(d.replace('/', "\\"))).filter(|p| p.exists()) else { continue };
        let entry = progs.iter().find(|p| p.key.eq_ignore_ascii_case(&format!("Uplay Install {id}")));
        let name = entry.map(|p| p.name.clone()).unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let mut f = Found::new(format!("ubi:{id}"), "ubisoft", name);
        f.launch = Some(shell(&format!("uplay://launch/{id}/0")));
        f.open_in = Some(shell("uplay://"));
        f.uninstall = entry.and_then(Uninstall::of).or(Some(Uninstall::Launcher));
        f.exe = first_game_exe(&dir);
        f.dir = Some(dir);
        f.launcher = Some("Ubisoft Connect".into());
        out.push(f);
    }
    out
}

// ── GOG ──

pub fn gog(progs: &[Program]) -> Vec<Found> {
    let mut out = Vec::new();
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\GOG.com\Games") else { return out };
    let galaxy = progs.iter().any(|p| p.name.to_lowercase().starts_with("gog galaxy"));
    for id in k.enum_keys().flatten() {
        let Ok(g) = k.open_subkey(&id) else { continue };
        let (Some(name), Some(exe)) = (reg_str(&g, "gameName"), reg_str(&g, "exe").map(PathBuf::from).filter(|p| p.exists())) else { continue };
        let dir = reg_str(&g, "path").map(PathBuf::from);
        let mut f = Found::new(format!("gog:{id}"), "gog", name);
        f.launch = Some(Launch::Shell {
            target: exe.to_string_lossy().into(),
            args: reg_str(&g, "launchParam").unwrap_or_default(),
            dir: reg_str(&g, "workingDir").map(PathBuf::from).or(dir.clone()),
        });
        if galaxy {
            f.open_in = Some(shell(&format!("goggalaxy://openGameView/{id}")));
        }
        // GOG's installers are Inno Setup ones, listed as <id>_is1
        f.uninstall = progs.iter().find(|p| p.key.eq_ignore_ascii_case(&format!("{id}_is1"))).and_then(Uninstall::of);
        // the build Galaxy installed, in goggame-<id>.info
        let build = dir
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join(format!("goggame-{id}.info"))).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
            .and_then(|j| j.get("buildId").and_then(|b| b.as_str().map(str::to_string).or_else(|| b.as_u64().map(|n| n.to_string()))));
        if let Some(have) = build {
            f.check = Some(crate::updates::Check::Gog { product: id.clone(), have });
        }
        f.exe = Some(exe);
        f.dir = dir;
        f.launcher = Some("GOG".into());
        out.push(f);
    }
    out
}

// ── Modrinth App ──

pub fn modrinth(progs: &[Program], tmp: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    let data = ["ModrinthApp", "com.modrinth.theseus"].iter().map(|d| app_data().join(d)).find(|d| d.join("app.db").exists());
    let Some(data) = data else { return out };
    let app = progs
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("Modrinth App"))
        .and_then(|p| p.dir.as_ref().map(|d| d.join("Modrinth App.exe")))
        .filter(|p| p.exists())
        .or_else(|| exists(&local_app_data().join(r"Modrinth App\Modrinth App.exe")));
    // the app keeps its database open: read a copy
    let _ = std::fs::create_dir_all(tmp);
    let db = tmp.join("modrinth.db");
    if std::fs::copy(data.join("app.db"), &db).is_err() {
        return out;
    }
    let _ = std::fs::copy(data.join("app.db-wal"), tmp.join("modrinth.db-wal"));
    let Ok(conn) = rusqlite::Connection::open(&db) else { return out };
    // the game and loader live on the instance's applied content set, the pack it follows on its link
    let Ok(mut q) = conn.prepare(
        "SELECT i.path, i.name, i.icon_path, s.game_version, s.loader, i.last_played, i.recent_time_played, i.submitted_time_played, i.install_stage, \
         l.modrinth_project_id, l.modrinth_version_id, i.update_channel, i.id, l.link_kind, \
         (SELECT count(*) FROM store_instance_files b JOIN instance_files sf ON sf.id = b.file_id WHERE sf.instance_id = i.id) \
         + (SELECT count(*) FROM instance_content_entries e WHERE e.instance_id = i.id) \
         FROM instances i LEFT JOIN instance_content_sets s ON s.id = i.applied_content_set_id LEFT JOIN instance_links l ON l.instance_id = i.id",
    ) else {
        return out;
    };
    let rows = q.query_map([], |r| {
        Ok((
            (r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get::<_, Option<String>>(4)?.unwrap_or_default()),
            (r.get::<_, Option<i64>>(5)?, r.get::<_, Option<i64>>(6)?.unwrap_or(0) + r.get::<_, Option<i64>>(7)?.unwrap_or(0), r.get::<_, Option<String>>(8)?.unwrap_or_default()),
            (r.get::<_, Option<String>>(9)?, r.get::<_, Option<String>>(10)?, r.get::<_, Option<String>>(11)?, r.get::<_, String>(12)?, r.get::<_, Option<String>>(13)?, r.get::<_, i64>(14)?),
        ))
    });
    let Ok(rows) = rows else { return out };
    for ((path, name, icon, version, loader), (last, secs, stage), (project, linked, channel, instance, link, stored)) in rows.flatten() {
        // "not_installed" is an instance that needs Minecraft installed again (after an update to a new game version,
        // or an install cut short); the app offers Repair on it. Ones still installing come with the next scan.
        if stage != "installed" && stage != "not_installed" {
            continue;
        }
        let dir = data.join("profiles").join(&path);
        let mut f = Found::new(format!("modrinth:{path}"), "modrinth", name);
        f.kind = "instance".into();
        if stage == "not_installed" {
            f.status = Some(Status { state: "broken".into(), note: Some("Minecraft isn't installed for it yet. Choose Repair on it in the Modrinth App.".into()), ..Default::default() });
        }
        let loader = match loader.as_str() {
            "vanilla" => "Vanilla".to_string(),
            "neoforge" => "NeoForge".to_string(),
            l => {
                let mut c = l.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }
        };
        f.detail = Some(format!("Minecraft {version} · {loader}"));
        if let Some(i) = icon.map(PathBuf::from).filter(|p| p.exists()) {
            f.art.insert("icon".into(), i);
        }
        f.last_played = last;
        f.playtime = (secs > 0).then_some(secs as u64 / 60);
        f.dir = Some(dir);
        f.launcher = Some("Modrinth App".into());
        if let Some(a) = &app {
            f.open_in = Some(Launch::Shell { target: a.to_string_lossy().into(), args: String::new(), dir: None });
            // the app's own link for starting one instance, the one its "Create shortcut" writes
            let link = url::Url::parse("modrinth://launch/instance").ok().and_then(|mut u| {
                u.path_segments_mut().ok()?.push(&instance);
                Some(u.to_string())
            });
            f.launch = link.map(|l| shell(&l)).or_else(|| f.open_in.clone());
            // the app keeps its own list of instances, so deleting one happens there
            f.uninstall = Some(Uninstall::Launcher);
        }
        // a modpack instance follows its pack's versions on Modrinth; a plain instance has no pack to follow
        let pack = link.as_deref() == Some("modrinth_modpack");
        if let (true, Some(project), Some(have)) = (pack, project.filter(|p| !p.is_empty()), linked.filter(|v| !v.is_empty())) {
            f.check = Some(crate::updates::Check::Modrinth { project, have, channel: channel.unwrap_or_else(|| "release".into()), instance, stored: stored > 0 });
        }
        f.store_url = Some(format!("https://modrinth.com/mods?g={version}"));
        out.push(f);
    }
    out
}

// ── gachamod ──

/// gachamod's game ids by exe name, HoYoPlay game and Steam app.
const GACHAMOD: &[(&str, &[&str], u32)] = &[
    ("gi", &["genshinimpact.exe", "yuanshen.exe"], 0),
    ("hsr", &["starrail.exe"], 0),
    ("zzz", &["zenlesszonezero.exe"], 4162040),
    ("ww", &["wuthering waves.exe", "client-win64-shipping.exe"], 3513350),
    ("hi3", &["bh3.exe"], 1671200),
    ("ef", &["endfield.exe"], 4732690),
    ("pgr", &["pgr.exe"], 4125930),
    ("p5x", &["p5x.exe"], 3061570),
    ("gf2", &["gf2_exilium.exe"], 3347400),
    ("idv", &["dwrg.exe"], 0),
    ("ss", &["stellasora.exe"], 4813850),
    ("at", &["actiontaimanin.exe"], 1335200),
    ("pp", &["petitplanet.exe"], 0),
];

pub fn gachamod_installed(progs: &[Program]) -> bool {
    progs.iter().any(|p| p.name.eq_ignore_ascii_case("gachamod"))
}

pub fn gachamod_id(exe: Option<&Path>, steam_app: Option<u32>) -> Option<&'static str> {
    let name = exe.and_then(|e| e.file_name()).map(|n| n.to_string_lossy().to_lowercase());
    GACHAMOD.iter().find(|(_, exes, app)| name.as_deref().is_some_and(|n| exes.contains(&n)) || (steam_app.is_some_and(|s| s == *app && *app != 0))).map(|(id, _, _)| *id)
}

// ── shortcuts and programs that aren't in a launcher ──

/// Programs that are launchers, mod managers or tools rather than games. Matched against the file name.
const TOOLS: &[&str] = &[
    "steam.exe", "epicgameslauncher.exe", "launcher.exe", "battle.net launcher.exe", "battle.net.exe", "riotclientservices.exe", "upc.exe",
    "ubisoftconnect.exe", "launcherpatcher.exe", "modrinth app.exe", "xxmi launcher.exe", "gachamod.exe", "vortex.exe", "bsmanager.exe",
    "deadlock-mod-manager.exe", "content manager.exe", "medal.exe", "obs64.exe", "discord.exe", "update.exe", "geforcenow.exe", "client.exe",
    "integrated-mod-manager.exe", "grimoire.exe", "pocket-mods.exe", "joystick_gremlin.exe", "windhawk.exe", "wallpaper64.exe",
];
/// Words in a publisher's name that mean games.
const GAME_PUBLISHERS: &[&str] = &[
    "game", "studio", "entertainment", "interactive", "robtop", "ppy", "roblox", "cygames", "mojang", "cognosphere", "mihoyo", "hypergryph",
    "kuro", "bandai", "capcom", "sega", "square enix", "valve", "cd projekt", "rockstar", "bethesda", "ea ", "electronic arts", "activision",
    "blizzard", "riot", "ubisoft", "nexon", "netease", "krafton", "illusion",
];
/// Programs that are never games: runtimes, drivers, utilities, apps.
const NEVER: &[&str] = &[
    "uninstall", "unins", "readme", "help", "manual", "setup", "install", "update", "redist", "vcredist", "directx", "crash", "report",
    "website", "support", "license", "documentation", "setting", "config",
];

/// Programs a shortcut can point at that set a game up rather than start it (Koikatsu's "util" runs InitSetting.exe).
const NEVER_TARGET: &[&str] = &["unins", "setup", "setting", "config", "crashreport", "crashhandler", "redist", "dxsetup", "updater"];

/// Whether a shortcut's program only sets its game up (see NEVER_TARGET).
/// The game's builds in its folder: a Unity game keeps a `<Name>_Data` folder beside each program that runs it, so a
/// folder with several of those pairs has several ways to play (a PC build and a VR build, a studio).
pub fn unity_builds(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")))
        .filter(|p| p.file_stem().is_some_and(|s| dir.join(format!("{}_Data", s.to_string_lossy())).is_dir()))
        .collect();
    out.sort();
    out
}

/// The other programs beside a game's builds: its own settings program or sub-launcher, whatever it's called. Crash
/// handlers, uninstallers, and installers of other things aren't worth a menu item.
pub fn side_programs(dir: &Path, builds: &[PathBuf]) -> Vec<PathBuf> {
    const NOT: &[&str] = &["crash", "unins", "redist", "dxsetup", "dxwebsetup", "installer", "setup_", "updater", "helper", "report"];
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && !builds.contains(p))
        .filter(|p| !NOT.iter().any(|n| file_lower(&p.to_string_lossy()).contains(n)))
        .collect();
    out.sort();
    out
}

/// What to call each build, and its short name for the Play button. The shortest name the others start with is the
/// game itself; what a longer one adds says what it is ("KoikatsuSunshine_VR" is the VR build), and with a VR build
/// beside it the plain one is the PC build. A build with a name of its own (a studio) keeps it.
pub fn build_names(builds: &[PathBuf]) -> Vec<(String, String)> {
    let stems: Vec<String> = builds.iter().map(|b| b.file_stem().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let base = stems.iter().filter(|s| stems.iter().any(|o| o.len() > s.len() && o.to_lowercase().starts_with(&s.to_lowercase()))).min_by_key(|s| s.len()).cloned();
    let vr = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "vr") || s.to_lowercase().ends_with("vr");
    let any_vr = stems.iter().any(|s| vr(s));
    stems
        .iter()
        .map(|s| match &base {
            Some(b) if s.eq_ignore_ascii_case(b) => if any_vr { ("PC mode".to_string(), "PC".to_string()) } else { ("The game".to_string(), String::new()) },
            Some(b) if s.to_lowercase().starts_with(&b.to_lowercase()) => {
                let more = s[b.len()..].trim_matches(|c: char| !c.is_alphanumeric()).to_string();
                if vr(&more) { ("VR mode".to_string(), "VR".to_string()) } else { (format!("{more} build"), more) }
            }
            _ if vr(s) => ("VR mode".to_string(), "VR".to_string()),
            _ => (s.clone(), s.clone()),
        })
        .collect()
}

pub fn setup_only(target: &str) -> bool {
    let f = file_lower(target);
    f.ends_with(".exe") && NEVER_TARGET.iter().any(|n| f.contains(n))
}

/// Roblox keeps its program in a folder named after the version (`Versions\version-abc123\`), which every update
/// replaces. The path in lower case with that folder left out, so two shortcuts to different versions count as one.
pub fn stable_target(t: &str) -> String {
    let l = t.to_lowercase();
    let Some(i) = l.find(r"\versions\version-") else { return l };
    let start = i + r"\versions\".len();
    let end = l[start..].find('\\').map_or(l.len(), |j| start + j);
    format!("{}*{}", &l[..start], &l[end..])
}

/// The program a saved target means now: itself, or when an update replaced its version folder, the same file in
/// the newest version folder beside it.
pub fn current_target(t: &str) -> String {
    let p = Path::new(t);
    if p.exists() || !t.to_lowercase().contains(r"\versions\version-") {
        return t.to_string();
    }
    let newest = (|| {
        let file = p.file_name()?;
        let versions = p.parent()?.parent()?;
        std::fs::read_dir(versions)
            .ok()?
            .flatten()
            .map(|e| e.path().join(file))
            .filter(|c| c.is_file())
            .max_by_key(|c| c.metadata().and_then(|m| m.modified()).ok())
    })();
    newest.map_or_else(|| t.to_string(), |c| c.to_string_lossy().into_owned())
}

fn file_lower(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_tool(target: &str) -> bool {
    TOOLS.contains(&file_lower(target).as_str())
}

/// Desktop and Start menu shortcuts plus installed programs in a games folder. `known`: install folders and exes
/// already in the library (lower case), which are skipped.
pub fn candidates(progs: &[Program], known: &[String], extra_folders: &[String]) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let in_known = |path: &str| {
        let l = stable_target(path);
        !l.is_empty() && known.iter().any(|k| !k.is_empty() && (l == *k || l.starts_with(&format!("{k}\\"))))
    };
    let publisher_of = |target: &str| -> Option<&Program> {
        let l = target.to_lowercase();
        progs.iter().find(|p| p.dir.as_ref().is_some_and(|d| {
            let d = d.to_string_lossy().to_lowercase();
            d.len() > 3 && l.starts_with(&format!("{d}\\"))
        }))
    };
    let push = |c: Candidate, seen: &mut std::collections::HashSet<String>, out: &mut Vec<Candidate>| {
        let key = format!("{}|{}", stable_target(&c.target), c.args.to_lowercase());
        if seen.insert(key) {
            out.push(c);
        }
    };

    let folders: Vec<(&str, PathBuf, bool)> = [("desktop", "Desktop", false), ("publicDesktop", "Desktop", false), ("programs", "Start menu", true), ("commonPrograms", "Start menu", true)]
        .into_iter()
        .filter_map(|(k, label, deep)| crate::win::known_folder(k).map(|p| (label, p, deep)))
        .collect();
    for (label, dir, deep) in folders {
        let mut files = Vec::new();
        walk_links(&dir, if deep { 3 } else { 1 }, &mut files);
        for f in files {
            let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let lname = name.to_lowercase();
            if NEVER.iter().any(|n| lname.contains(n)) {
                continue;
            }
            let (target, args, wdir, icon) = if ext == "url" {
                let text = std::fs::read_to_string(&f).unwrap_or_default();
                let url = text.lines().find_map(|l| l.strip_prefix("URL=")).unwrap_or_default().trim().to_string();
                // Steam and Epic games are in the library already; web pages aren't games
                if url.is_empty() || url.starts_with("steam://") || url.starts_with("com.epicgames") || url.starts_with("http") {
                    continue;
                }
                let icon = text.lines().find_map(|l| l.strip_prefix("IconFile=")).unwrap_or_default().trim().to_string();
                (url, String::new(), String::new(), icon)
            } else {
                let Some(l) = crate::win::read_lnk(&f) else { continue };
                if l.target.is_empty() {
                    continue;
                }
                (l.target, l.args, l.dir, l.icon)
            };
            let tl = target.to_lowercase();
            if !(tl.ends_with(".exe") || tl.ends_with(".bat") || tl.ends_with(".cmd") || ext == "url") {
                continue;
            }
            // a shortcut left behind by an uninstall, or to a program that only sets the game up
            let target = if ext == "url" { target } else { current_target(&target) };
            if ext != "url" && (!Path::new(&target).exists() || setup_only(&target)) {
                continue;
            }
            if in_known(&target) || tl.contains("\\windows\\") || tl.contains("steamapps\\common") {
                continue;
            }
            let tool = is_tool(&target) || lname.contains("mod manager") || lname.contains("launcher") && !lname.contains("quick");
            let prog = publisher_of(&target);
            let publisher = prog.map(|p| p.publisher.to_lowercase()).unwrap_or_default();
            let gamey = tl.contains("\\games\\")
                || tl.contains("riot games")
                || ["osu!.exe", "robloxplayerbeta.exe", "minecraft.exe", "minecraftlauncher.exe"].contains(&file_lower(&target).as_str())
                || (!publisher.is_empty() && GAME_PUBLISHERS.iter().any(|g| publisher.contains(g)));
            let xxmi = args.contains("--xxmi");
            let kind = if tool && !gamey || xxmi { "app" } else if gamey { "game" } else { "app" };
            let id = format!("lnk:{:016x}", hash(&format!("{}|{}", stable_target(&target), args.to_lowercase())));
            push(
                Candidate {
                    id,
                    name,
                    target,
                    args,
                    dir: wdir,
                    icon,
                    from: label.into(),
                    kind: kind.into(),
                    suggested: gamey && !tool && !xxmi,
                },
                &mut seen,
                &mut out,
            );
        }
    }

    // installed programs in a games folder with no shortcut (C:\Games\..., the user's own game folders)
    let roots: Vec<String> = extra_folders.iter().map(|f| f.to_lowercase().trim_end_matches('\\').to_string()).collect();
    for p in progs {
        let Some(dir) = &p.dir else { continue };
        let dl = dir.to_string_lossy().to_lowercase();
        let in_games = dl.contains("\\games\\") && !dl.contains("steamapps") && !dl.contains("epic games") && !dl.contains("riot games")
            || roots.iter().any(|r| dl.starts_with(&format!("{r}\\")));
        if !in_games || in_known(&dl) || out.iter().any(|c| c.target.to_lowercase().starts_with(&format!("{dl}\\"))) {
            continue;
        }
        let exe = p.icon.clone().filter(|i| i.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).or_else(|| first_game_exe(dir));
        let Some(exe) = exe else { continue };
        let target = exe.to_string_lossy().into_owned();
        let id = format!("lnk:{:016x}", hash(&format!("{}|", target.to_lowercase())));
        push(
            Candidate { id, name: p.name.clone(), target, args: String::new(), dir: dir.to_string_lossy().into(), icon: String::new(), from: "Installed programs".into(), kind: "game".into(), suggested: true },
            &mut seen,
            &mut out,
        );
    }
    // the user's game folders: each subfolder with a program in it
    for r in extra_folders {
        let Ok(rd) = std::fs::read_dir(r) else { continue };
        for e in rd.flatten() {
            let d = e.path();
            if !d.is_dir() {
                continue;
            }
            let dl = d.to_string_lossy().to_lowercase();
            if in_known(&dl) || out.iter().any(|c| c.target.to_lowercase().starts_with(&format!("{dl}\\"))) {
                continue;
            }
            let Some(exe) = first_game_exe(&d) else { continue };
            let target = exe.to_string_lossy().into_owned();
            let id = format!("lnk:{:016x}", hash(&format!("{}|", target.to_lowercase())));
            push(
                Candidate { id, name: d.file_name().unwrap_or_default().to_string_lossy().into(), target, args: String::new(), dir: d.to_string_lossy().into(), icon: String::new(), from: "Game folder".into(), kind: "game".into(), suggested: true },
                &mut seen,
                &mut out,
            );
        }
    }
    out.sort_by(|a, b| b.suggested.cmp(&a.suggested).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

fn walk_links(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 1 {
                walk_links(&p, depth - 1, out);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk") || x.eq_ignore_ascii_case("url")) {
            out.push(p);
        }
    }
}

/// FNV-1a, for ids that stay the same between runs.
pub fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Tools that belong to a game, by Steam app id, when nothing in their settings says which game they're for: shown as
/// "Open <tool>" on the game. Mod managers that keep a list of their games are in mods.rs.
pub const GAME_TOOLS: &[(u32, &str)] = &[(620980, "bsmanager.exe"), (244210, "content manager.exe")];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_get_their_names() {
        let p = |n: &str| PathBuf::from(format!("{n}.exe"));
        let names = build_names(&[p("CharaStudio"), p("KoikatsuSunshine"), p("KoikatsuSunshine_VR")]);
        assert_eq!(names, vec![("CharaStudio".to_string(), "CharaStudio".to_string()), ("PC mode".to_string(), "PC".to_string()), ("VR mode".to_string(), "VR".to_string())]);
        // no VR build beside it: the plain one is just the game
        let names = build_names(&[p("Game"), p("Game-DX12")]);
        assert_eq!(names, vec![("The game".to_string(), String::new()), ("DX12 build".to_string(), "DX12".to_string())]);
    }
}
