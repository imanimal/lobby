//! The shapes the UI gets. Everything is camelCase in JSON (src/lib/api.ts mirrors these).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One game, app or modded instance in the library, with the user's own settings for it merged in.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    /// "steam:440", "epic:Fortnite", "hoyo:nap_global", "lnk:<hash>", "manual:<n>"
    pub id: String,
    /// steam, epic, hoyoplay, gryphline, riot, battlenet, ubisoft, gog, modrinth, shortcut, manual, steamshortcut
    pub source: String,
    /// game, app (programs and tools), instance (a Modrinth profile)
    pub kind: String,
    pub name: String,
    pub installed: bool,
    pub install_dir: Option<String>,
    pub exe: Option<String>,
    /// Bytes on disk, when known.
    pub size: Option<u64>,
    /// Unix seconds.
    pub last_played: Option<i64>,
    /// Minutes.
    pub playtime: Option<u64>,
    /// Steam accounts (SteamID64) that own or played it.
    pub owners: Vec<String>,
    /// Shown under the name: "1.21.11 · Fabric", "Battle.net".
    pub detail: Option<String>,
    /// The launcher's name for "Open in …".
    pub launcher: Option<String>,
    /// The gachamod game id when gachamod can start it with mods.
    pub gachamod: Option<String>,
    /// The game's own page online (store, wiki), for "Store page".
    pub store_url: Option<String>,
    pub status: Option<Status>,
    pub actions: Vec<String>,
    /// What "uninstall" does: "steam" (Steam asks first), "legendary" (removes the game's files), "program" (runs the
    /// game's or its launcher's uninstaller), "launcher" (opens the launcher, which removes it), "recycle" (moves the
    /// game's folder to the Recycle Bin, so the window asks first), or "folder" (opens the folder).
    pub uninstall: Option<String>,
    /// Steam app id behind the art and links, also for games from other launchers that are on Steam's store.
    pub steam_app: Option<u32>,
    /// Other ways to start it: a mod loader, a mod manager.
    pub extras: Vec<Extra>,
    /// Launch options set in Steam itself, for the account that usually starts it.
    pub steam_args: String,
    pub user: GameUser,
    /// Changes when the art changes, so image addresses change too.
    pub art_rev: u32,
}

/// Another way to start a game, or a program that belongs to it.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    pub id: String,
    pub label: String,
    pub target: String,
    pub args: String,
    /// "play" starts the game another way (XXMI, another build of it); "launch" is one of Steam's launch choices (VR,
    /// desktop, safe mode); "self" names the build the game's own shortcut starts; "tool" opens a program for it (its
    /// settings program); "manager" opens a mod manager that has the game, the first being the one its menu shows.
    pub kind: String,
    /// A short name for the Play button when this is how Play starts it ("VR", "Desktop", "Pockymod").
    pub tag: String,
}

/// Download, update or install state.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// update (one is waiting), downloading, paused, queued, installing, verifying, uninstalling, broken
    pub state: String,
    pub done: Option<u64>,
    pub total: Option<u64>,
    /// How far it is, 0 to 1, from a launcher that says so without byte counts.
    pub part: Option<f64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Link {
    pub title: String,
    pub url: String,
}

/// What the user set for a game. Stored in lobby.json.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GameUser {
    pub name: Option<String>,
    pub favorite: bool,
    pub hidden: bool,
    pub collections: Vec<String>,
    /// Extra launch arguments.
    pub args: String,
    /// The Steam account to start it with (SteamID64), else its owner.
    pub account: Option<String>,
    /// Pages for the companion browser.
    pub links: Vec<Link>,
    /// "lobby" (Lobby's browser), "browser" (the default browser) or "off".
    pub links_open: String,
    /// Library ids of programs to start along with the game (a recorder, a mod manager).
    pub tools: Vec<String>,
    /// The mod manager this game's menu opens (a loader's id: "mods" for gachamod, "xxmi", "imm"), when the user picked
    /// one. Empty: the one Play starts it through, else the one used last.
    pub manager: String,
    /// How Play starts it: "" the usual way, "mods" through gachamod, or the id of another way in `extras` (XXMI,
    /// Grimoire, a mod loader). Until the user picks one, the library fills in the mod manager used last.
    pub play_default: String,
    /// The user picked `play_default` themselves, even if they picked the usual way.
    pub play_picked: bool,
    /// Older saves had only "Play with mods"; it moves to `play_default` on load.
    #[serde(skip_serializing)]
    pub mods_default: bool,
    /// A program to start instead of the game (its own launcher, a mod loader). Shell target plus arguments.
    pub play_with: Option<String>,
    pub play_with_args: String,
    /// Art the user picked: kind to file name in the art folder.
    pub art: BTreeMap<String, String>,
    /// Minutes Lobby saw it running (games Lobby starts itself).
    pub tracked_minutes: u64,
    pub tracked_last: Option<i64>,
    pub notes: String,
    /// A status the user doesn't want to hear about ("Needs repair" on an instance they've left): its state and
    /// note. The game shows no status while its status is still this one.
    pub status_hidden: String,
    /// When the user last asked Lobby to look for its art again (so the window drops the old picture).
    pub art_reset: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamAccount {
    pub id64: String,
    pub account_name: String,
    pub persona: String,
    pub remembered: bool,
    /// What nogames keeps for it: "password", "sign-in", "" or "off" (the user took it out).
    pub saved: String,
    pub signed_in: bool,
    pub last_login: Option<i64>,
    pub has_avatar: bool,
    pub games: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: String,
    pub name: String,
    pub found: bool,
    pub games: usize,
    /// The launcher program, for "Open".
    pub exe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub games: Vec<Game>,
    pub accounts: Vec<SteamAccount>,
    pub sources: Vec<SourceInfo>,
    pub collections: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub scheme: String,
    pub accent: String,
    pub start_with_windows: bool,
    pub start_hidden: bool,
    pub close_to_tray: bool,
    /// What nogames does once a game's window is on screen: "minimize", "hide" (to the tray), or "stay".
    pub on_launch: String,
    /// 1 once the old default ("hide") has moved to "minimize". Older saves have 0.
    #[serde(default)]
    pub on_launch_rule: u32,
    pub summon_key: String,
    pub steam_api_key: String,
    pub steamgriddb_key: String,
    pub auto_update: bool,
    pub game_folders: Vec<String>,
    pub motion: String,
    pub card_size: String,
    pub show_apps: bool,
    pub fetch_art: bool,
    pub first_run_done: bool,
    /// The Lobby theme's moving background (a WebGL canvas). Off, it shows the same colours standing still.
    pub moving_background: bool,
    /// Where Epic games go when nogames installs them through legendary. Empty: a folder on the drive with the most
    /// free space.
    pub epic_dir: String,
    /// The layout these settings were saved under. Older ones move to Dot Matrix once.
    #[serde(default)]
    pub layout: u32,
}

/// The game-first layout in Dot Matrix. Settings saved before it get that theme once (store.rs).
pub const LAYOUT: u32 = 3;

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dot".into(),
            scheme: "dark".into(),
            accent: String::new(),
            start_with_windows: true,
            start_hidden: true,
            close_to_tray: true,
            on_launch: "minimize".into(),
            on_launch_rule: 1,
            summon_key: "Ctrl+Alt+G".into(),
            steam_api_key: String::new(),
            steamgriddb_key: String::new(),
            auto_update: true,
            game_folders: Vec::new(),
            motion: "system".into(),
            card_size: "m".into(),
            show_apps: false,
            fetch_art: true,
            first_run_done: false,
            moving_background: true,
            epic_dir: String::new(),
            layout: LAYOUT,
        }
    }
}

/// A program the user added (or picked from the scan of shortcuts).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Added {
    pub id: String,
    pub name: String,
    /// What to open: an exe, a .lnk, a .bat, or a link such as roblox://.
    pub target: String,
    pub args: String,
    pub dir: String,
    pub icon: String,
    /// game or app
    pub kind: String,
}

/// A shortcut or program found on the PC that isn't in the library yet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: String,
    pub dir: String,
    pub icon: String,
    /// Where it was found: "Desktop", "Start menu", "Installed programs".
    pub from: String,
    /// game, app
    pub kind: String,
    /// Looks like a game (ticked by default).
    pub suggested: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub id: String,
    pub since: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkFolder {
    pub browser: String,
    pub path: String,
    pub links: Vec<Link>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
