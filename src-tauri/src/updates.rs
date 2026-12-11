//! Updates for games from launchers besides Steam and Epic (Steam's manifests say when it has one, and legendary looks
//! for Epic's). Each launcher keeps the installed version on disk, read with the rest of the scan. The newest one comes
//! from the public address the launcher itself asks:
//!
//! - HoYoPlay: `game_version` in the game folder's config.ini, against its game list (getGameBranches).
//! - GRYPHLINK: the MD5 of the game's file list (game_files), against the one its update service lists.
//! - Riot Client: the client's own update-status.json, and the release in `<game>.ok` against the client config's
//!   release for the account's region.
//! - Battle.net: the version in the game's .build.info, against Blizzard's version service for its region.
//! - Modrinth App: a modpack instance's version, against the pack's newest one in its update channel.
//! - GOG: the build in goggame-<id>.info, against GOG's list of builds.
//!
//! Ubisoft Connect keeps no version nogames can read or compare, and shortcuts have no launcher to ask.
//!
//! Nothing tells nogames when a launcher publishes an update, so it asks when it starts and every six hours. A game's
//! version file changing rescans the library (launch.rs watches them), which compares again with the last answers.

use crate::library::App;
use crate::model::Status;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// What a launcher says about a game's installed version, and how to learn its newest one.
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    Hoyo { biz: String, cn: bool, have: String },
    Gryph { appcode: String, channel: u32, have: String },
    Riot { product: String, line: String, shard: String, have: String, flagged: bool },
    Bnet { product: String, region: String, have: String },
    /// `instance` is the instance's id in the app's database.
    /// `instance`: its id in the app's database. `stored`: the app keeps its files in its own content store (ones it
    /// installed or updated since 0.24), which nogames can't update itself.
    Modrinth { project: String, have: String, channel: String, instance: String, stored: bool },
    Gog { product: String, have: String },
}

impl Check {
    /// One request answers every check with the same key (HoYoPlay's list has all its games).
    fn ask(&self) -> String {
        match self {
            Check::Hoyo { cn, .. } => format!("hoyo:{cn}"),
            Check::Gryph { appcode, channel, .. } => format!("gryph:{appcode}:{channel}"),
            Check::Riot { product, line, .. } => format!("riot:{product}.{line}"),
            Check::Bnet { product, .. } => format!("bnet:{product}"),
            Check::Modrinth { project, channel, .. } => format!("modrinth:{project}:{channel}"),
            Check::Gog { product, .. } => format!("gog:{product}"),
        }
    }

    /// The files the installed version is read from, for a game in `dir`.
    pub fn files(&self, dir: Option<&Path>) -> Vec<PathBuf> {
        let at = |name: &str| dir.map(|d| d.join(name)).into_iter().collect::<Vec<_>>();
        match self {
            Check::Hoyo { .. } => at("config.ini"),
            Check::Gryph { .. } => at("game_files"),
            Check::Bnet { .. } => at(".build.info"),
            Check::Gog { product, .. } => at(&format!("goggame-{product}.info")),
            Check::Riot { product, line, .. } => {
                let meta = crate::sources::program_data().join(r"Riot Games\Metadata").join(format!("{product}.{line}"));
                vec![meta.join(format!("{product}.{line}.ok")), meta.join(format!("{product}.{line}.update-status.json"))]
            }
            // an instance's folder is <app data>\profiles\<name>, beside the app's database
            Check::Modrinth { .. } => dir.and_then(|d| d.parent()?.parent()).map(|d| d.join("app.db")).into_iter().collect(),
        }
    }

    /// An update waiting, by the last answers (`latest`).
    pub fn status(&self, latest: &HashMap<String, String>) -> Option<Status> {
        let out = |note: String| Some(Status { state: "update".into(), note: Some(note), ..Default::default() });
        match self {
            Check::Hoyo { biz, cn, have } => {
                let new = latest.get(&format!("hoyo:{cn}:{biz}"))?;
                if newer(new, have) {
                    return out(format!("Version {new} is out. This PC has {have}."));
                }
            }
            Check::Gryph { appcode, channel, have } => {
                let (md5, version) = latest.get(&format!("gryph:{appcode}:{channel}"))?.split_once('|')?;
                if !md5.is_empty() && !md5.eq_ignore_ascii_case(have) {
                    return out(format!("Version {version} is out."));
                }
            }
            Check::Riot { product, line, shard, have, flagged } => {
                if *flagged {
                    return out("The Riot Client has an update for it.".into());
                }
                let new = latest.get(&format!("riot:{product}.{line}:{shard}"))?;
                // the same release can come from another host: compare the release file
                let file = |u: &str| u.rsplit('/').next().unwrap_or(u).to_lowercase();
                if file(new) != file(have) {
                    return out("Riot has a newer release.".into());
                }
            }
            Check::Bnet { product, region, have } => {
                let new = latest.get(&format!("bnet:{product}:{region}"))?;
                if newer(new, have) {
                    return out(format!("Version {new} is out. This PC has {have}."));
                }
            }
            Check::Modrinth { project, have, channel, .. } => {
                let (id, version) = latest.get(&format!("modrinth:{project}:{channel}"))?.split_once('|')?;
                if id != have {
                    return out(format!("Version {version} of the modpack is out."));
                }
            }
            Check::Gog { product, have } => {
                let new = latest.get(&format!("gog:{product}"))?;
                if new != have {
                    return out("GOG has a newer build.".into());
                }
            }
        }
        None
    }
}

/// Whether version `a` is newer than `b`, comparing the numbers in each part ("7.10.0" is newer than "7.9.2").
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |s: &str| s.split(['.', '-', '_']).map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(20)).user_agent("nogames game launcher").build().unwrap_or_default())
}

async fn json(url: &str) -> Option<serde_json::Value> {
    client().get(url).send().await.ok()?.error_for_status().ok()?.json().await.ok()
}

/// Asks one launcher's update service, putting what it says in `got` under the keys `Check::status` reads.
pub async fn fetch(c: &Check, got: &mut HashMap<String, String>) -> Option<()> {
    match c {
        Check::Hoyo { cn, .. } => {
            let url = if *cn {
                "https://hyp-api.mihoyo.com/hyp/hyp-connect/api/getGameBranches?launcher_id=jGHBHlcOq1"
            } else {
                "https://sg-hyp-api.hoyoverse.com/hyp/hyp-connect/api/getGameBranches?launcher_id=VYTpXlbWo8"
            };
            let j = json(url).await?;
            for b in j.pointer("/data/game_branches")?.as_array()? {
                let (Some(biz), Some(tag)) = (b.pointer("/game/biz").and_then(|v| v.as_str()), b.pointer("/main/tag").and_then(|v| v.as_str())) else { continue };
                got.entry(format!("hoyo:{cn}:{biz}")).or_insert_with(|| tag.to_string());
            }
        }
        Check::Gryph { appcode, channel, .. } => {
            let j = json(&format!("https://launcher.gryphline.com/api/game/get_latest?appcode={appcode}&channel={channel}&sub_channel={channel}")).await?;
            let md5 = j.pointer("/pkg/game_files_md5")?.as_str()?;
            let version = j.get("version").and_then(|v| v.as_str()).unwrap_or("");
            got.insert(format!("gryph:{appcode}:{channel}"), format!("{md5}|{version}"));
        }
        Check::Riot { product, line, .. } => {
            let j = json(&format!("https://clientconfig.rpg.riotgames.com/api/v1/config/public?namespace=keystone.products.{product}.patchlines")).await?;
            let configs = j.get(format!("keystone.products.{product}.patchlines.{line}"))?.pointer("/platforms/win/configurations")?.as_array()?;
            for cfg in configs {
                if let (Some(id), Some(url)) = (cfg.get("id").and_then(|v| v.as_str()), cfg.get("patch_url").and_then(|v| v.as_str())) {
                    got.insert(format!("riot:{product}.{line}:{id}"), url.to_string());
                }
            }
        }
        Check::Bnet { product, .. } => {
            let text = client().get(format!("https://us.version.battle.net/v2/products/{product}/versions")).send().await.ok()?.error_for_status().ok()?.text().await.ok()?;
            let mut rows = text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("##")).map(|l| l.split('|').map(str::trim).collect::<Vec<_>>());
            let head = rows.next()?;
            let col = |name: &str| head.iter().position(|h| h.split('!').next().is_some_and(|n| n.eq_ignore_ascii_case(name)));
            let (region, version) = (col("Region")?, col("VersionsName")?);
            for r in rows {
                if let (Some(reg), Some(v)) = (r.get(region), r.get(version)) {
                    got.insert(format!("bnet:{product}:{reg}"), v.to_string());
                }
            }
        }
        Check::Modrinth { project, channel, .. } => {
            let j = json(&format!("https://api.modrinth.com/v2/project/{project}/version")).await?;
            let allowed: &[&str] = match channel.as_str() {
                "alpha" => &["release", "beta", "alpha"],
                "beta" => &["release", "beta"],
                _ => &["release"],
            };
            let newest = j
                .as_array()?
                .iter()
                .filter(|v| v.get("version_type").and_then(|t| t.as_str()).is_some_and(|t| allowed.contains(&t)))
                .max_by_key(|v| v.get("date_published").and_then(|d| d.as_str()).unwrap_or("").to_string())?;
            let id = newest.get("id")?.as_str()?;
            let number = newest.get("version_number").and_then(|n| n.as_str()).unwrap_or(id);
            got.insert(format!("modrinth:{project}:{channel}"), format!("{id}|{number}"));
        }
        Check::Gog { product, .. } => {
            let j = json(&format!("https://content-system.gog.com/products/{product}/os/windows/builds?generation=2")).await?;
            let build = j.get("items")?.as_array()?.iter().find(|b| b.get("branch").is_none_or(|v| v.is_null()))?;
            let id = build.get("build_id").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())))?;
            got.insert(format!("gog:{product}"), id);
        }
    }
    Some(())
}

/// What was asked already this run, so a rescan only asks about games that are new.
static ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Asks every launcher about the library's games again every six hours. The first ask follows the first scan.
pub fn start(app: Arc<App>) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
            refresh(&app, true).await;
        }
    });
}

/// Asks about the games not asked about yet this run: all of them after the first scan, then ones a rescan found.
pub fn ask_new(app: &Arc<App>) {
    let a = app.clone();
    tauri::async_runtime::spawn(async move { refresh(&a, false).await });
}

async fn refresh(app: &Arc<App>, all: bool) {
    let checks: Vec<Check> = app.found.read().unwrap().values().filter_map(|f| f.check.clone()).collect();
    let todo: Vec<Check> = {
        let mut asked = ASKED.lock().unwrap();
        let asked = asked.get_or_insert_with(HashSet::new);
        let mut todo = Vec::new();
        for c in checks {
            // insert says whether it's new; a full round asks again anyway
            if asked.insert(c.ask()) || all && !todo.iter().any(|t: &Check| t.ask() == c.ask()) {
                todo.push(c);
            }
        }
        todo
    };
    if todo.is_empty() {
        return;
    }
    let mut got = HashMap::new();
    for c in &todo {
        // one that doesn't answer keeps its last answer
        let _ = fetch(c, &mut got).await;
    }
    let changed = {
        let mut latest = app.latest.lock().unwrap();
        let before = latest.clone();
        latest.extend(got);
        *latest != before
    };
    if changed {
        let a = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || a.assemble()).await;
    }
}

// ── updating through each launcher, with no launcher window ──

/// Updates one game without showing its launcher. Blocks until it's done, telling of each change on the way.
type Updater = fn(&Check, Option<&Path>, &(dyn Fn(Status) + Send + Sync)) -> Result<(), String>;

/// The launcher a check belongs to and the module that updates its games, for the launchers nogames can update.
fn updater(c: &Check) -> Option<(&'static str, Updater)> {
    match c {
        Check::Riot { .. } => Some(("riot", crate::up_riot::update)),
        Check::Hoyo { .. } => Some(("hoyo", crate::up_hoyo::update)),
        Check::Bnet { .. } => Some(("bnet", crate::up_bnet::update)),
        Check::Modrinth { stored: false, .. } => Some(("modrinth", crate::up_modrinth::update)),
        _ => None,
    }
}

/// Whether nogames updates this game by itself (Update then shows on it in place of "Open in its launcher").
pub fn can_update(check: Option<&Check>) -> bool {
    check.and_then(updater).is_some()
}

#[derive(Default)]
struct Jobs {
    /// Queued and running updates by library id. A game shows its job's status until the job ends.
    status: HashMap<String, Status>,
    /// Launchers download side by side, each one game at a time.
    waiting: HashMap<&'static str, std::collections::VecDeque<String>>,
    working: HashSet<&'static str>,
}

fn jobs() -> std::sync::MutexGuard<'static, Jobs> {
    static J: OnceLock<Mutex<Jobs>> = OnceLock::new();
    J.get_or_init(Default::default).lock().unwrap()
}

type After = Box<dyn FnOnce(bool) + Send>;

fn afters() -> std::sync::MutexGuard<'static, HashMap<String, After>> {
    static A: OnceLock<Mutex<HashMap<String, After>>> = OnceLock::new();
    A.get_or_init(Default::default).lock().unwrap()
}

/// What to do when a game's update ends (true: it worked). Play uses it to start the game once it's up to date.
pub fn after(id: &str, then: impl FnOnce(bool) + Send + 'static) {
    afters().insert(id.to_string(), Box::new(then));
}

/// An update ended, here or in legendary: whoever waited on it goes on.
pub fn finished(id: &str, ok: bool) {
    let then = afters().remove(id);
    if let Some(then) = then {
        then(ok);
    }
}

/// The update nogames is running or has queued for a game.
pub fn job(id: &str) -> Option<Status> {
    jobs().status.get(id).cloned()
}

/// Says what a game is waiting on while something outside the queue gets to it (Steam restarting, Steam signing in
/// to the account that owns it). It shows until `release`, or until the game's own launcher reports progress.
pub fn hold(app: &App, id: &str, note: String) {
    show(app, id, Status { state: "queued".into(), note: Some(note), ..Default::default() });
}

pub fn release(id: &str) {
    jobs().status.remove(id);
}

/// Queues these games' updates. Returns how many it took (the rest aren't ones nogames can update, or are queued
/// already).
pub fn update(app: &Arc<App>, ids: &[String]) -> usize {
    let mut taken = 0;
    for id in ids {
        let key = app.found.read().unwrap().get(id).and_then(|f| f.check.as_ref().and_then(updater)).map(|(key, _)| key);
        let Some(key) = key else { continue };
        let start = {
            let mut j = jobs();
            if j.status.contains_key(id) {
                continue;
            }
            j.waiting.entry(key).or_default().push_back(id.clone());
            j.working.insert(key)
        };
        // the first in a launcher's line starts at once; the rest say what they wait for
        let note = if start { "Starting its update".to_string() } else { "Next in line: its launcher updates one game at a time".to_string() };
        show(app, id, Status { state: "queued".into(), note: Some(note), ..Default::default() });
        taken += 1;
        if start {
            let a = app.clone();
            std::thread::spawn(move || work(&a, key));
        }
    }
    taken
}

/// One launcher's queue, a game at a time, until it's empty.
fn work(app: &Arc<App>, key: &'static str) {
    loop {
        let next = {
            let mut j = jobs();
            let next = j.waiting.get_mut(key).and_then(|q| q.pop_front());
            if next.is_none() {
                j.working.remove(key);
            }
            next
        };
        let Some(id) = next else { return };
        let found = app.found.read().unwrap().get(&id).cloned();
        let ended = match found.as_ref().and_then(|f| Some((f, f.check.as_ref()?, updater(f.check.as_ref()?)?.1))) {
            Some((f, check, run)) => {
                show(app, &id, Status { state: "verifying".into(), note: Some("Starting its update".into()), ..Default::default() });
                let ended = run(check, f.dir.as_deref(), &|st| show(app, &id, st));
                match &ended {
                    Ok(()) => app.emit("notice", format!("{} is up to date.", f.name)),
                    Err(why) => {
                        // the next best thing, without being asked: its launcher, open on the game
                        let opened = f.open_in.as_ref().is_some_and(|l| crate::launch::start_shell(l).is_ok());
                        let launcher = f.launcher.clone().unwrap_or_else(|| "its launcher".into());
                        app.emit("notice", if opened { format!("{} didn't update by itself. {why} {launcher} is open on it, so you can update it there.", f.name) } else { format!("{} didn't update. {why}", f.name) });
                    }
                }
                ended
            }
            None => Ok(()),
        };
        jobs().status.remove(&id);
        let ok = ended.is_ok();
        // the version on disk changed: read it again, which also takes the job's status off the game
        app.full_scan();
        finished(&id, ok);
    }
}

/// A job's new status, straight to the window (the "status" event), without putting the library together again.
fn show(app: &App, id: &str, st: Status) {
    jobs().status.insert(id.to_string(), st.clone());
    if let Some(g) = app.games.write().unwrap().iter_mut().find(|g| g.id == id) {
        g.status = Some(st.clone());
    }
    app.emit("status", serde_json::json!({ "id": id, "status": st }));
}

/// MD5 (RFC 1321) as lower-case hex. GRYPHLINK names a game's file list by it.
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23,
        4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x6745_2301u32, 0xefcd_ab89u32, 0x98ba_dcfeu32, 0x1032_5476u32);
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0].iter().flat_map(|v| v.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(md5_hex(b"12345678901234567890123456789012345678901234567890123456789012345678901234567890"), "57edf4a22be3c955ac49da2e2107b67a");
    }

    #[test]
    fn versions_compare() {
        assert!(newer("7.10.0", "7.9.2"));
        assert!(newer("2.26.0.0.155905", "2.25.1.0.155284"));
        assert!(!newer("7.2.0", "7.2.0"));
        assert!(!newer("1.0", "1.0.0"));
    }
}
