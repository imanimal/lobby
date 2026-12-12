//! Mod managers and loaders on this PC, and the games each one manages, read from each one's own settings. Each is a
//! way to play its games ("Play with Pockymod") or a program that opens for them ("Open Integrated Mod Manager"). The
//! one used last is how Play starts a game until the user picks a way themselves.
//!
//! - Pockymod (Cyberpunk 2077): `game.dir` in its database, and `game.lastLaunch` for when it last started the game. It
//!   has no command line for starting the game, so playing opens it.
//! - Vortex: a folder per game under %APPDATA%\Vortex with mods or profiles in it. `Vortex.exe --game <id>` opens it on
//!   that game.
//! - XXMI Launcher: each enabled importer's game folder. `--nogui --xxmi <importer>` starts the game with mods.
//! - gachamod: the games it has mods or an importer for (its game_paths table). Starts them at gachamod://play/<game>.
//! - Grimoire (Deadlock): `deadlockPath` in its settings. It opens on its Launch Modded button.
//! - Deadlock Mod Manager: `gamePath` in its saved state. It opens on its own Play button.
//! - Integrated Mod Manager: a config file per game. It can't start a game, so it only opens beside one.

use crate::library::name_key;
use crate::sources::{app_data, dir_key, local_app_data, Program};
use std::path::{Path, PathBuf};

/// How a loader names a game it manages.
#[derive(Debug, Clone)]
pub enum Match {
    Dir(PathBuf),
    Steam(u32),
    Name(String),
    /// gachamod's own id for the game ("zzz").
    Gachamod(String),
}

#[derive(Debug, Clone)]
pub struct Loader {
    /// The way's id in the game's extras: "pockymod", "vortex", "xxmi", "grimoire", "dmm", "imm". gachamod's is "mods",
    /// the id Play already knows it by.
    pub id: String,
    pub label: String,
    pub target: String,
    pub args: String,
    /// "play" starts the game modded; "tool" opens the manager for it.
    pub kind: &'static str,
    pub games: Vec<Match>,
    /// Unix seconds it was last used for these games: a launch it recorded, else when its settings last changed.
    pub used: i64,
}

impl Loader {
    /// The manager's own name, for "Open <name>". None for a way that isn't a manager (a Steam mod loader app).
    pub fn name(&self) -> Option<&'static str> {
        Some(match self.id.as_str() {
            "mods" => "gachamod",
            "xxmi" => "XXMI Launcher",
            "imm" => "Integrated Mod Manager",
            "pockymod" => "Pockymod",
            "vortex" => "Vortex",
            "grimoire" => "Grimoire",
            "dmm" => "Deadlock Mod Manager",
            _ => return None,
        })
    }

    /// What opens the manager itself, where `target` and `args` start the game through it: gachamod by its link,
    /// XXMI without the arguments that skip its window. Vortex's arguments open it on the game, so they stay.
    pub fn opens(&self) -> (String, String) {
        match self.id.as_str() {
            "mods" => ("gachamod://".into(), String::new()),
            "vortex" => (self.target.clone(), self.args.clone()),
            _ => (self.target.clone(), String::new()),
        }
    }

    /// Its short name on the Play button when Play starts the game through it.
    pub fn tag(&self) -> &'static str {
        match self.id.as_str() {
            "pockymod" => "Pockymod",
            "vortex" => "Vortex",
            "xxmi" => "XXMI",
            "grimoire" => "Grimoire",
            "dmm" => "DMM",
            _ => "Mods",
        }
    }

    pub fn manages(&self, dir: Option<&Path>, steam_app: Option<u32>, name: &str, gachamod: Option<&str>) -> bool {
        let key = name_key(name);
        self.games.iter().any(|m| match m {
            Match::Dir(d) => dir.is_some_and(|g| dir_key(g) == dir_key(d)),
            Match::Steam(a) => steam_app == Some(*a),
            Match::Name(n) => !key.is_empty() && name_key(n) == key,
            Match::Gachamod(g) => gachamod == Some(g.as_str()),
        })
    }
}

/// The way Play takes for a game the user hasn't picked one for: the loader that manages it and was used last.
pub fn default_way<'a>(managing: impl IntoIterator<Item = &'a Loader>) -> Option<&'a Loader> {
    managing.into_iter().filter(|l| l.kind == "play").max_by_key(|l| l.used)
}

fn modified(p: &Path) -> i64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// A manager's program: the one its uninstall entry names, else where it installs itself.
fn program(progs: &[Program], name: &str, fallback: PathBuf) -> Option<PathBuf> {
    progs
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(name))
        .find_map(|p| p.icon.clone().filter(|i| i.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))))
        .or_else(|| fallback.exists().then_some(fallback))
}

/// A copy of a database the app keeps open, with its write-ahead log, opened read-only.
fn open_copy(db: &Path, tmp: &Path, name: &str) -> Option<rusqlite::Connection> {
    let _ = std::fs::create_dir_all(tmp);
    let copy = tmp.join(name);
    std::fs::copy(db, &copy).ok()?;
    let wal = PathBuf::from(format!("{}-wal", db.display()));
    let wal_copy = PathBuf::from(format!("{}-wal", copy.display()));
    if std::fs::copy(&wal, &wal_copy).is_err() {
        let _ = std::fs::remove_file(&wal_copy);
    }
    rusqlite::Connection::open(&copy).ok()
}

fn path_of(s: &str) -> PathBuf {
    PathBuf::from(s.trim().replace('/', "\\"))
}

/// Vortex's ids for games whose names don't spell them, with their Steam apps.
const VORTEX: &[(&str, u32)] = &[
    ("skyrimse", 489830),
    ("skyrim", 72850),
    ("skyrimvr", 611670),
    ("fallout4", 377160),
    ("fallout4vr", 611660),
    ("falloutnv", 22380),
    ("fallout3", 22300),
    ("oblivion", 22330),
    ("oblivionremastered", 2623190),
    ("morrowind", 22320),
    ("starfield", 1716740),
    ("witcher3", 292030),
    ("cyberpunk2077", 1091500),
    ("baldursgate3", 1086940),
    ("stardewvalley", 413150),
    ("eldenring", 1245620),
    ("mountandblade2bannerlord", 261550),
    ("monsterhunterworld", 582010),
    ("monsterhunterrise", 1446780),
    ("darksouls3", 374320),
    ("valheim", 892970),
    ("bladeandsorcery", 629730),
    ("kingdomcomedeliverance", 379430),
    ("kingdomcomedeliverance2", 1771300),
];

/// Integrated Mod Manager's game codes.
const IMM: &[(&str, &str)] = &[("ZZ", "Zenless Zone Zero"), ("EF", "Arknights: Endfield"), ("GI", "Genshin Impact"), ("WW", "Wuthering Waves"), ("SR", "Honkai: Star Rail")];

/// Every mod manager found, each with the games it manages.
pub fn find(progs: &[Program], tmp: &Path) -> Vec<Loader> {
    let mut out = Vec::new();
    let roaming = app_data();
    let local = local_app_data();

    // Pockymod
    if let Some(exe) = program(progs, "Pockymod", local.join(r"Pockymod\pocket-mods.exe")) {
        let db = roaming.join(r"app.pocketmods.desktop\pocket-mods.sqlite");
        let setting = |conn: &rusqlite::Connection, k: &str| conn.query_row("SELECT value FROM settings WHERE key = ?1", [k], |r| r.get::<_, String>(0)).ok();
        let conn = open_copy(&db, tmp, "pockymod.db");
        let dir = conn.as_ref().and_then(|c| setting(c, "game.dir"));
        let launched = conn.as_ref().and_then(|c| setting(c, "game.lastLaunch")).and_then(|v| v.trim().parse::<i64>().ok());
        let mut games = vec![Match::Steam(1091500), Match::Name("Cyberpunk 2077".into())];
        games.extend(dir.map(|d| Match::Dir(path_of(&d))));
        // its mods change in it more often than it starts the game, so either counts
        let used = launched.unwrap_or(0).max(modified(&db)).max(modified(&PathBuf::from(format!("{}-wal", db.display()))));
        out.push(Loader { id: "pockymod".into(), label: "Play with Pockymod".into(), target: exe.to_string_lossy().into(), args: String::new(), kind: "play", games, used });
    }

    // Vortex
    let vortex = program(progs, "Vortex", PathBuf::from(std::env::var("ProgramFiles").unwrap_or_default()).join(r"Black Tree Gaming Ltd\Vortex\Vortex.exe"));
    if let (Some(exe), Ok(rd)) = (vortex, std::fs::read_dir(roaming.join("Vortex"))) {
        for e in rd.flatten() {
            let d = e.path();
            let id = e.file_name().to_string_lossy().into_owned();
            let used = [d.join("mods"), d.join("profiles")].iter().filter(|p| std::fs::read_dir(p).is_ok_and(|mut r| r.next().is_some())).map(|p| modified(p)).max();
            let Some(used) = used else { continue };
            let mut games = vec![Match::Name(id.clone())];
            games.extend(VORTEX.iter().filter(|(v, _)| *v == id).map(|(_, a)| Match::Steam(*a)));
            out.push(Loader { id: "vortex".into(), label: "Play with Vortex".into(), target: exe.to_string_lossy().into(), args: format!("--game {id}"), kind: "play", games, used });
        }
    }

    // XXMI Launcher
    let xxmi = roaming.join("XXMI Launcher");
    let config = xxmi.join("XXMI Launcher Config.json");
    let exe = xxmi.join(r"Resources\Bin\XXMI Launcher.exe");
    if let (true, Some(j)) = (exe.exists(), std::fs::read_to_string(&config).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())) {
        let enabled: Vec<String> = j.pointer("/Launcher/enabled_importers").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        for imp in enabled {
            let Some(dir) = j.pointer(&format!("/Importers/{imp}/Importer/game_folder")).and_then(|v| v.as_str()).filter(|d| !d.trim().is_empty()) else { continue };
            out.push(Loader {
                id: "xxmi".into(),
                label: "Play with XXMI".into(),
                target: exe.to_string_lossy().into(),
                args: format!("--nogui --xxmi {imp}"),
                kind: "play",
                games: vec![Match::Dir(path_of(dir))],
                used: modified(&config),
            });
        }
    }

    // gachamod: the way itself comes from library.rs (game.gachamod); this says which games it has mods for
    let db = roaming.join(r"app.gachamod.desktop\gachamod.sqlite");
    if let Some(conn) = db.exists().then(|| open_copy(&db, tmp, "gachamod.db")).flatten() {
        let games: Vec<Match> = conn
            .prepare("SELECT game FROM game_paths WHERE COALESCE(importer_dir, '') <> '' OR COALESCE(mods_dir, '') <> ''")
            .and_then(|mut q| q.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().map(Match::Gachamod).collect()))
            .unwrap_or_default();
        let used = modified(&db).max(modified(&PathBuf::from(format!("{}-wal", db.display()))));
        out.push(Loader { id: "mods".into(), label: "Play with mods".into(), target: String::new(), args: String::new(), kind: "play", games, used });
    }

    // Grimoire
    let settings = roaming.join(r"grimoire\settings.json");
    if let Some(exe) = program(progs, "Grimoire", local.join(r"Programs\Grimoire\Grimoire.exe")) {
        let dir = std::fs::read_to_string(&settings).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|j| j.get("deadlockPath")?.as_str().map(path_of));
        let mut games = vec![Match::Steam(1422450)];
        games.extend(dir.map(Match::Dir));
        out.push(Loader { id: "grimoire".into(), label: "Play with Grimoire".into(), target: exe.to_string_lossy().into(), args: String::new(), kind: "play", games, used: modified(&settings) });
    }

    // Deadlock Mod Manager
    let state = roaming.join(r"dev.stormix.deadlock-mod-manager\state.json");
    if let Some(exe) = program(progs, "Deadlock Mod Manager", local.join(r"Deadlock Mod Manager\deadlock-mod-manager.exe")) {
        let dir = std::fs::read_to_string(&state).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|j| {
            let c = j.get("local-config")?;
            // kept as JSON inside a string by some versions
            let c = match c.as_str() {
                Some(s) => serde_json::from_str::<serde_json::Value>(s).ok()?,
                None => c.clone(),
            };
            c.pointer("/state/gamePath")?.as_str().map(path_of)
        });
        let mut games = vec![Match::Steam(1422450)];
        games.extend(dir.map(Match::Dir));
        out.push(Loader { id: "dmm".into(), label: "Play with Deadlock Mod Manager".into(), target: exe.to_string_lossy().into(), args: String::new(), kind: "play", games, used: modified(&state) });
    }

    // Integrated Mod Manager
    let imm = local.join("Integrated Mod Manager (IMM)");
    let exe = imm.join("integrated-mod-manager.exe");
    if let (true, Ok(rd)) = (exe.exists(), std::fs::read_dir(&imm)) {
        let mut games = Vec::new();
        let mut used = 0;
        for e in rd.flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            let Some(code) = f.strip_prefix("config").and_then(|c| c.strip_suffix(".json")).filter(|c| !c.is_empty()) else { continue };
            if let Some((_, name)) = IMM.iter().find(|(c, _)| c.eq_ignore_ascii_case(code)) {
                games.push(Match::Name((*name).into()));
                used = used.max(modified(&e.path()));
            }
        }
        if !games.is_empty() {
            out.push(Loader { id: "imm".into(), label: "Open Integrated Mod Manager".into(), target: exe.to_string_lossy().into(), args: String::new(), kind: "tool", games, used });
        }
    }
    out
}
