//! Starting games: picking and signing in to the right Steam account, gachamod and other ways to start, programs
//! and pages that open with a game, then following the game until it closes (for "Playing" and play time).

use crate::library::App;
use crate::model::now;
use crate::sources::Launch;
use crate::steam;
use crate::win;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::Manager;

/// How the user asked to start it.
#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayHow {
    /// "", "mods" (gachamod), "plain" (without mods even when mods are the default), or an extra's id
    pub via: String,
    /// A Steam account to use instead of the game's own pick.
    pub account: Option<String>,
    /// Play already ran its update, so it doesn't start another.
    #[serde(skip)]
    pub updated: bool,
    /// Play already cleared a stuck launcher and is trying once more.
    #[serde(skip)]
    pub retried: bool,
    /// The launch went to the launcher's own window (it wants a sign-in, or nogames couldn't start the game through
    /// it), so the user finishes there and nogames doesn't step in again.
    #[serde(skip)]
    pub handed: bool,
    /// Not a launch at all: the game was started outside nogames, and nogames only follows it.
    #[serde(skip)]
    pub outside: bool,
}

/// The games being followed now, so one that nogames started and then saw come to the front isn't counted twice.
static FOLLOWED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn play(app: &Arc<App>, id: &str, how: PlayHow) -> Result<(), String> {
    let game = app.game(id).ok_or("That game isn't in the library any more.")?;
    let found = app.found.read().unwrap().get(id).cloned().ok_or("That game isn't in the library any more.")?;
    let user = &game.user;
    if !game.installed {
        return Err(format!("{} isn't installed.", game.name));
    }
    // Play is the only button: an update these games won't run without comes first, then the game starts by itself
    let waiting = game.status.as_ref().is_some_and(|s| matches!(s.state.as_str(), "update" | "queued" | "downloading" | "installing" | "verifying"));
    if waiting && !how.updated && matches!(&*found.source, "epic" | "riot" | "battlenet" | "hoyoplay" | "gryphline") {
        return update_then_play(app, id, &game, &found, how);
    }
    app.emit("launching", serde_json::json!({ "id": id, "step": "start" }));

    // programs that start with it (a recorder, a mod manager), unless they already run
    for tool in &user.tools {
        if let Some(t) = app.found.read().unwrap().get(tool).cloned() {
            let running = t.exe.as_ref().is_some_and(|e| win::processes().iter().any(|p| p.path.as_ref().is_some_and(|pp| steam::same_path(pp, e))));
            if !running {
                if let Some(l) = &t.launch {
                    let _ = start_shell(l);
                }
            }
        }
    }

    // the way asked for, else Play's default while the game still has that way
    let has_way = |v: &str| (v == "mods" && game.gachamod.is_some()) || game.extras.iter().any(|e| e.id == v && (e.kind == "play" || e.kind == "launch"));
    let via = if !how.via.is_empty() {
        how.via.clone()
    } else if has_way(&user.play_default) {
        user.play_default.clone()
    } else {
        String::new()
    };
    let mods = via == "mods";
    // one of Steam's launch choices (VR or desktop, safe mode)
    let choice = via.strip_prefix("launch:").and_then(|k| found.choices.iter().find(|c| c.key == k)).cloned();
    let mut tracked_dir = found.dir.clone();
    // gachamod and the other ways start the game themselves: follow it by its folder, unless Steam says when it runs
    let mut by_folder = false;
    if mods {
        let g = game.gachamod.as_deref().ok_or("gachamod can't start this game.")?;
        win::shell_start(&format!("gachamod://play/{g}"), "", None)?;
        by_folder = true;
    } else if let Some(extra) = game.extras.iter().find(|e| e.id == via && e.kind == "play") {
        // another build of the game starts from the game's folder, like the game itself
        let home = Path::new(&extra.target).parent().filter(|_| extra.id.starts_with("build:"));
        win::shell_start(&extra.target, &extra.args, home)?;
        by_folder = !matches!(found.launch, Some(Launch::Steam(_)));
    } else if let Some(target) = user.play_with.as_ref().filter(|t| !t.is_empty() && via != "plain" && choice.is_none()) {
        win::shell_start(target, &user.play_with_args, Path::new(target).parent())?;
    } else if let Some(name) = crate::legendary::manages(app, id) {
        // signed in to Epic in nogames: legendary signs the game in, with no Epic launcher window
        app.emit("launching", serde_json::json!({ "id": id, "step": "epic" }));
        let (dir, proc) = match crate::legendary::launch(app, &name, &user.args) {
            // Epic only says so when the game is asked to start
            Err(e) if e == crate::legendary::OUT_OF_DATE && !how.updated => return update_then_play(app, id, &game, &found, how),
            other => other?,
        };
        let app2 = app.clone();
        let id2 = id.to_string();
        let how2 = how.clone();
        std::thread::spawn(move || follow(&app2, &id2, Some(&dir), proc, how2));
        tracked_dir = None;
    } else {
        match found.launch.as_ref().ok_or("nogames doesn't know how to start this one.")? {
            Launch::Steam(appid) => {
                let root = app.scan.read().unwrap().steam_root.clone().ok_or("Steam isn't installed.")?;
                let account = pick_account(app, &game.owners, how.account.as_deref().or(user.account.as_deref()));
                let mut started = false;
                if let Some(acct) = account.filter(|a| steam::signed_in_as() != Some(a.id32)) {
                    app.emit("launching", serde_json::json!({ "id": id, "step": "switch", "account": acct.persona }));
                    // Steam starts the game itself as soon as it has signed in
                    let then = match &choice {
                        None => steam::applaunch(*appid, &user.args),
                        Some(c) if c.is_vr() => vec!["--".to_string(), format!("steam://launch/{appid}/{}", c.kind)],
                        Some(_) => Vec::new(),
                    };
                    let signed = crate::signin::switch(app, &root, &acct, &then);
                    app.assemble();
                    if !signed? {
                        // stopped, or Steam was closed: nothing starts
                        app.emit("launching", serde_json::json!({ "id": id, "step": "done" }));
                        return Ok(());
                    }
                    started = !then.is_empty();
                }
                app.emit("launching", serde_json::json!({ "id": id, "step": "steam" }));
                if !started {
                    if let Some(c) = &choice {
                        // started straight from its folder, Steam's own launch options don't come along: add them here
                        let dir = found.dir.clone().ok_or("nogames doesn't know where it's installed.")?;
                        let args = [steam::own_args(&game.steam_args), user.args.clone()].into_iter().filter(|a| !a.trim().is_empty()).collect::<Vec<_>>().join(" ");
                        if let Some(proc) = steam::launch_choice(&root, *appid, c, &dir, &args)? {
                            let app2 = app.clone();
                            let id2 = id.to_string();
                            let how2 = how.clone();
                            std::thread::spawn(move || follow(&app2, &id2, Some(&dir), Some(proc), how2));
                        }
                    } else {
                        steam::launch(&root, *appid, &user.args)?;
                    }
                }
                tracked_dir = None; // Steam says when its games run
            }
            Launch::Shell { target, args, dir } => {
                let all = [args.as_str(), user.args.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
                // a Riot game starts through the client's own launch call, as its Play button does. The client's
                // window only opens when that fails (signed out, an update it wants first).
                let riot = id.strip_prefix("riot:").and_then(|p| p.split_once('.')).is_some_and(|(product, line)| {
                    // only said when it's true: an open client starts the game straight away
                    if !crate::up_riot::ready() {
                        app.emit("launching", serde_json::json!({ "id": id, "step": "launcher", "launcher": "the Riot Client" }));
                    }
                    let show = |st: crate::model::Status| app.emit("status", serde_json::json!({ "id": id, "status": st }));
                    let ok = crate::up_riot::launch(product, line, &show).is_ok();
                    // what the client did on the way is over: the game shows its own state again
                    app.emit("status", serde_json::json!({ "id": id, "status": game.status }));
                    ok
                });
                let proc = if riot { None } else { win::shell_start(target, &all, dir.as_deref())? };
                let app2 = app.clone();
                let id2 = id.to_string();
                // Minecraft runs from the Modrinth App's Java, so there's no program in the instance's folder to wait for
                let dir2 = tracked_dir.clone().filter(|_| found.source != "modrinth");
                // a Riot game the client's window was opened for is the user's to finish there
                let how2 = PlayHow { handed: id.starts_with("riot:") && !riot, ..how.clone() };
                std::thread::spawn(move || follow(&app2, &id2, dir2.as_deref(), proc, how2));
                tracked_dir = None;
            }
        }
    }
    if by_folder {
        if let Some(d) = tracked_dir.take() {
            let app2 = app.clone();
            let id2 = id.to_string();
            let how2 = how.clone();
            std::thread::spawn(move || follow(&app2, &id2, Some(&d), None, how2));
        }
    }
    open_links(app, id);
    // Minecraft runs from the Modrinth App's Java, not from the instance's folder
    // from here the game's window ends the launch: "shown" when it's on screen, then "done"
    after_launch(app, id, found.dir.as_deref().filter(|_| found.source != "modrinth"));
    Ok(())
}

/// Runs the game's update, then Play again. nogames runs it itself where it can (legendary, the Riot Client's
/// service, a launcher on a hidden desktop). Where it can't, or that fails, the launcher opens on the game.
fn update_then_play(app: &Arc<App>, id: &str, game: &crate::model::Game, found: &crate::sources::Found, how: PlayHow) -> Result<(), String> {
    let ids = [id.to_string()];
    let ours = if crate::legendary::manages(app, id).is_some() {
        crate::legendary::update(app, &ids).is_ok()
    } else {
        crate::updates::update(app, &ids) > 0 || crate::updates::job(id).is_some()
    };
    let open = found.open_in.clone();
    if !ours {
        if let Some(l) = &open {
            start_shell(l)?;
        }
        return Err(format!("{} needs an update that only {} can run, so it's open on it.", game.name, game.launcher.as_deref().unwrap_or("its launcher")));
    }
    app.emit("launching", serde_json::json!({ "id": id, "step": "update" }));
    let (app2, id2) = (app.clone(), id.to_string());
    crate::updates::after(id, move |ok| {
        // off the updater's thread: starting a game can take a while
        std::thread::spawn(move || {
            // a failed update has said so and opened the launcher already
            let ended = if ok { play(&app2, &id2, PlayHow { updated: true, ..how }) } else { Ok(()) };
            let failed = !ok || ended.is_err();
            if let Err(e) = ended {
                app2.warn(e);
            }
            // a game that started says "done" itself once it runs
            if failed {
                app2.emit("launching", serde_json::json!({ "id": id2, "step": "done" }));
            }
        });
    });
    Ok(())
}

fn pick_account(app: &App, owners: &[String], want: Option<&str>) -> Option<steam::Account> {
    let scan = app.scan.read().unwrap();
    let accounts = &scan.accounts;
    if let Some(w) = want {
        if let Some(a) = accounts.iter().find(|a| a.id64 == w) {
            return Some(a.clone());
        }
    }
    if owners.is_empty() {
        return None;
    }
    // the signed-in account when it owns the game, else the owner signed in most recently
    if let Some(cur) = steam::signed_in_as() {
        if let Some(a) = accounts.iter().find(|a| a.id32 == cur && owners.contains(&a.id64)) {
            return Some(a.clone());
        }
    }
    let mut owning: Vec<&steam::Account> = accounts.iter().filter(|a| owners.contains(&a.id64)).collect();
    owning.sort_by_key(|a| (std::cmp::Reverse(crate::signin::ready(a)), std::cmp::Reverse(a.timestamp.unwrap_or(0))));
    owning.first().map(|a| (*a).clone())
}

pub fn start_shell(l: &Launch) -> Result<(), String> {
    match l {
        Launch::Shell { target, args, dir } => win::shell_start(target, args, dir.as_deref()).map(|_| ()),
        Launch::Steam(appid) => steam::open_url(&format!("steam://rungameid/{appid}")),
    }
}

/// The hand-off from nogames to the game. The launch screen stays up until the game's own window is on screen
/// ("shown"), so the user never sees the library come back in between. It then goes dark for a moment, nogames
/// minimises or hides as the setting says, and the launch is "done". `dir` is the game's folder: a window counts
/// when its program runs from inside it. A game with no folder counts when another program's window comes to the
/// front. If no window shows in three minutes, the launch screen lets go.
pub fn after_launch(app: &Arc<App>, id: &str, dir: Option<&Path>) {
    let how = app.store.settings().on_launch;
    let inside = dir.map(|d| format!("{}\\", d.to_string_lossy().to_lowercase().trim_end_matches('\\'))).filter(|d| d.len() > 4);
    let (app, id) = (app.clone(), id.to_string());
    win::when_window_shows(
        Duration::from_secs(180),
        move |pid, front| match &inside {
            Some(d) => win::process_path(pid).is_some_and(|p| p.to_string_lossy().to_lowercase().starts_with(d)),
            None => front,
        },
        move |shown| {
            if shown {
                app.emit("launching", serde_json::json!({ "id": id, "step": "shown" }));
                // the launch screen's last frames (it fades to black, 320 ms) before the window goes
                std::thread::sleep(Duration::from_millis(420));
                if let Some(w) = app.handle.get_webview_window("main") {
                    let _ = match how.as_str() {
                        "hide" => w.hide(),
                        "minimize" => w.minimize(),
                        _ => Ok(()),
                    };
                }
            }
            app.emit("launching", serde_json::json!({ "id": id, "step": "done" }));
        },
    );
}

pub fn open_links(app: &Arc<App>, id: &str) {
    let user = app.store.user(id);
    if user.links.is_empty() || user.links_open == "off" {
        return;
    }
    if user.links_open == "browser" {
        for l in &user.links {
            let _ = win::shell_start(&l.url, "", None);
        }
    } else {
        let _ = crate::browser::open(app, id);
    }
}

/// Processes running from inside `dir`.
fn in_dir(dir: &Path) -> Vec<u32> {
    let d = dir.to_string_lossy().to_lowercase();
    let d = d.trim_end_matches('\\');
    if d.len() < 4 {
        return Vec::new();
    }
    win::processes()
        .into_iter()
        .filter(|p| p.path.as_ref().is_some_and(|pp| pp.to_string_lossy().to_lowercase().starts_with(&format!("{d}\\"))))
        .map(|p| p.pid)
        .collect()
}

/// Follows a game Lobby started until it closes, then adds the time to its play time. `dir`: its install folder (the
/// launcher may hand off to another process); `proc`: the process Lobby started, when there is one.
pub fn follow(app: &Arc<App>, id: &str, dir: Option<&Path>, proc: Option<win::ProcWait>, how: PlayHow) {
    let started = Instant::now();
    let mut seen = false;
    // the game may take a while to appear (a launcher starts it): look for it for two minutes. The Riot Client was
    // told to start it and does so in seconds, so a minute of nothing there means it's stuck.
    let limit = Duration::from_secs(if id.starts_with("riot:") { 60 } else { 120 });
    let mut current: Option<win::ProcWait> = None;
    if let Some(d) = dir {
        while started.elapsed() < limit {
            if let Some(w) = in_dir(d).into_iter().find_map(win::ProcWait::open) {
                current = Some(w);
                break;
            }
            if let Some(p) = &proc {
                if p.wait(Some(Duration::from_millis(1500))) {
                    // the program Lobby started ended without leaving anything running in the game's folder
                    if started.elapsed() > Duration::from_secs(20) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(1500));
                }
            } else {
                std::thread::sleep(Duration::from_millis(1500));
            }
        }
    } else {
        current = proc;
    }
    if current.is_none() {
        match dir {
            Some(_) if how.outside => {}
            Some(_) => never_came_up(app, id, how),
            None => app.emit("launching", serde_json::json!({ "id": id, "step": "done" })),
        }
        return;
    }
    let since = now();
    while let Some(w) = current.take() {
        if !seen {
            seen = true;
            let taken = {
                let mut f = FOLLOWED.lock().unwrap();
                let taken = f.iter().any(|x| x == id);
                if !taken {
                    f.push(id.to_string());
                }
                taken
            };
            // its program is up; its window comes next
            if !how.outside {
                app.emit("launching", serde_json::json!({ "id": id, "step": "running" }));
            }
            if taken {
                // another follower has it already (it came to the front before this one found it)
                return;
            }
            app.set_running(id, true);
        }
        w.wait(None);
        // another process of the game may still run (a launcher handing off, a second window)
        if let Some(d) = dir {
            std::thread::sleep(Duration::from_millis(1500));
            current = in_dir(d).into_iter().find_map(win::ProcWait::open);
        }
    }
    if seen {
        FOLLOWED.lock().unwrap().retain(|x| x != id);
        app.set_running(id, false);
        let mins = ((now() - since).max(0) / 60) as u64;
        if !id.starts_with("steam:") {
            app.store.edit_user(id, |u| {
                u.tracked_minutes += mins;
                u.tracked_last = Some(since);
            });
            app.assemble();
        }
    }
}

/// Follows games however they were started: from their own shortcut, their launcher, or another program. Windows
/// says when a window comes to the front; when its program runs from a game's folder and nobody follows that game
/// yet, nogames does, so it shows as playing, counts its time, and can be stopped. Games already running when
/// nogames starts are picked up once at the start. Steam's games come from Steam's own record instead.
pub fn watch_games(app: Arc<App>) {
    fn look(app: &Arc<App>, pid: u32, path: &Path) {
        let path = path.to_string_lossy().to_lowercase();
        let hit = app
            .found
            .read()
            .unwrap()
            .values()
            .filter(|f| f.installed && f.source != "steam" && f.kind != "app")
            .filter_map(|f| {
                let d = f.dir.as_ref()?;
                let key = format!("{}\\", d.to_string_lossy().to_lowercase().trim_end_matches('\\'));
                (key.len() > 4 && path.starts_with(&key)).then(|| (key.len(), f.id.clone(), d.clone()))
            })
            // the deepest folder wins when one game's folder holds another's
            .max_by_key(|(n, _, _)| *n);
        let Some((_, id, dir)) = hit else { return };
        if FOLLOWED.lock().unwrap().iter().any(|x| *x == id) {
            return;
        }
        let (a, proc) = (app.clone(), win::ProcWait::open(pid));
        std::thread::spawn(move || follow(&a, &id, Some(&dir), proc, PlayHow { outside: true, ..Default::default() }));
    }
    for p in win::processes() {
        if let Some(path) = &p.path {
            look(&app, p.pid, path);
        }
    }
    win::on_foreground(move |pid| {
        if let Some(path) = win::process_path(pid) {
            look(&app, pid, &path);
        }
    });
}

/// Closes a running game. Stop asks its windows to close, as the game's own X button does, so it can save and say
/// goodbye. End task ends its programs outright. A game that runs as administrator takes neither from nogames, so
/// nogames' administrator helper does it (press.rs). Says what it did.
pub fn stop(app: &Arc<App>, id: &str, force: bool) -> Result<String, String> {
    let game = app.game(id).ok_or("That game isn't in the library any more.")?;
    let dir = app.found.read().unwrap().get(id).and_then(|f| f.dir.clone()).ok_or_else(|| format!("nogames doesn't know which folder {} runs from, so it can't close it.", game.name))?;
    let pids = in_dir(&dir);
    if pids.is_empty() {
        app.set_running(id, false);
        return Err(format!("{} isn't running any more.", game.name));
    }
    if force {
        let refused = pids.iter().filter(|&&p| !win::kill(p)).count();
        if refused > 0 {
            crate::press::stop(&dir, true)?;
        }
        Ok(format!("{} was ended.", game.name))
    } else {
        if win::close_windows(&pids) == 0 {
            crate::press::stop(&dir, false)?;
        }
        Ok(format!("Asked {} to close. If it stays open, End task closes it for sure.", game.name))
    }
}

/// Play was pressed and no program of the game showed up. Launchers get stuck: a copy left running with no window
/// swallows every launch handed to it. So the first time, nogames ends the launcher's leftover programs and presses
/// Play again by itself. If the game still doesn't come up, it opens the launcher and says so.
fn never_came_up(app: &Arc<App>, id: &str, how: PlayHow) {
    let done = || app.emit("launching", serde_json::json!({ "id": id, "step": "done" }));
    let (Some(game), Some(found)) = (app.game(id), app.found.read().unwrap().get(id).cloned()) else { return done() };
    let launcher = game.launcher.clone().unwrap_or_else(|| "its launcher".into());
    // the launcher's window is open for the user (a sign-in, an update it wants): that isn't a failed start
    if how.handed {
        return done();
    }
    let leftovers: &[&str] = match &*found.source {
        // the client was told to start the game and nothing came: it's stuck
        "riot" => crate::up_riot::CLIENT,
        // Battle.net may be updating the game, so it's never ended; the others start from their own program
        "battlenet" | "hoyoplay" | "gryphline" | "epic" => &[],
        // a shortcut or a program of the user's: nogames can't tell a slow start from a failed one
        _ => return done(),
    };
    let stuck: Vec<u32> = win::processes().into_iter().filter(|p| leftovers.iter().any(|n| p.name.eq_ignore_ascii_case(n))).map(|p| p.pid).collect();
    if !how.retried && !stuck.is_empty() {
        app.emit("launching", serde_json::json!({ "id": id, "step": "retry", "launcher": launcher }));
        let waits: Vec<win::ProcWait> = stuck.iter().filter_map(|&p| win::ProcWait::open(p)).collect();
        for pid in &stuck {
            win::kill(*pid);
        }
        for w in &waits {
            w.wait(Some(Duration::from_secs(5)));
        }
        if let Err(e) = play(app, id, PlayHow { retried: true, ..how }) {
            app.warn(e);
            done();
        }
        return;
    }
    let opened = found.open_in.as_ref().is_some_and(|l| start_shell(l).is_ok());
    app.warn(
        if opened {
            format!("{} didn't come up, even after nogames restarted {launcher}. {launcher} is open so you can see what it wants (a sign-in or an update).", game.name)
        } else {
            format!("{} started and closed again straight away. It may want an update or a sign-in in {launcher}.", game.name)
        },
    );
    done();
}

/// Follows Steam's own record of what it runs (the registry), so Steam games show as playing however they started.
pub fn watch_steam(app: Arc<App>) {
    let last = std::sync::Mutex::new((0u32, 0u32, Vec::<u32>::new()));
    win::watch_hkcu(steam::STEAM_KEY, move || {
        let running = steam::running_app();
        let (user, _) = steam::active();
        let updating = steam::updating_apps();
        let mut l = last.lock().unwrap();
        if l.0 != running {
            if l.0 != 0 {
                app.set_running(&format!("steam:{}", l.0), false);
            }
            if running != 0 {
                app.set_running(&format!("steam:{running}"), true);
            }
        }
        let changed = l.1 != user || l.2 != updating;
        *l = (running, user, updating);
        drop(l);
        if changed {
            app.assemble();
        }
    });
}

/// Watches Steam's library folders and Epic's manifests, so installs, updates and download progress show as they
/// happen, and Steam's local.vdf, where it saves sign-ins. Changes come in bursts; one re-read follows each burst.
pub fn watch_files(app: Arc<App>) {
    use notify::{RecursiveMode, Watcher};
    let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
    let mut watcher = match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(e) = res {
            for p in e.paths {
                let _ = tx.send(p);
            }
        }
    }) {
        Ok(w) => w,
        Err(_) => return,
    };
    let libs = app.scan.read().unwrap().steam_libs.clone();
    for l in &libs {
        let _ = watcher.watch(&l.join("steamapps"), RecursiveMode::NonRecursive);
    }
    let _ = watcher.watch(&crate::sources::epic_manifests(), RecursiveMode::NonRecursive);
    if let Some(dir) = crate::signin::local_vdf().and_then(|p| p.parent().map(Path::to_path_buf)) {
        let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
    }
    std::thread::spawn(move || {
        let _keep = watcher;
        while let Ok(p) = rx.recv() {
            if !is_epic(&p) && !is_acf(&p) && !is_local_vdf(&p) {
                continue;
            }
            let mut full = is_epic(&p);
            let mut signins = is_local_vdf(&p);
            // let the burst finish
            while let Ok(p) = rx.recv_timeout(Duration::from_millis(400)) {
                full |= is_epic(&p);
                signins |= is_local_vdf(&p);
            }
            if full {
                app.full_scan();
            } else if signins {
                crate::signin::steam_wrote(&app);
            } else {
                app.assemble();
            }
        }
    });
}

/// Watches the files where launchers besides Steam and Epic keep each game's version (see updates.rs). A change
/// rescans the library, so a finished update or one the launcher just noticed shows. Set again after each full scan,
/// since the games may have changed; the old watcher goes, and its thread with it.
pub fn watch_versions(app: &Arc<App>) {
    use notify::{RecursiveMode, Watcher};
    use std::collections::HashSet;
    type Current = Option<(Vec<PathBuf>, notify::RecommendedWatcher)>;
    static CURRENT: std::sync::Mutex<Current> = std::sync::Mutex::new(None);
    let mut files: Vec<PathBuf> = app.found.read().unwrap().values().flat_map(|f| f.check.as_ref().map(|c| c.files(f.dir.as_deref())).unwrap_or_default()).collect();
    files.sort();
    files.dedup();
    let mut current = CURRENT.lock().unwrap();
    if current.as_ref().is_some_and(|(f, _)| *f == files) {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
    let Ok(mut watcher) = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(e) = res {
            for p in e.paths {
                let _ = tx.send(p);
            }
        }
    }) else {
        return;
    };
    let dirs: HashSet<PathBuf> = files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)).collect();
    for d in &dirs {
        let _ = watcher.watch(d, RecursiveMode::NonRecursive);
    }
    let wanted: HashSet<String> = files.iter().map(|f| crate::sources::dir_key(f)).collect();
    let app = app.clone();
    std::thread::spawn(move || {
        while let Ok(p) = rx.recv() {
            if !wanted.contains(&crate::sources::dir_key(&p)) {
                continue;
            }
            // let the launcher finish writing
            while rx.recv_timeout(Duration::from_secs(2)).is_ok() {}
            app.full_scan();
        }
    });
    *current = Some((files, watcher));
}

/// Follows Windows' list of installed programs, so a game an uninstaller removed (or an installer added) leaves or
/// joins the library by itself.
pub fn watch_programs(app: Arc<App>) {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const KEY32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    for (machine, key) in [(true, KEY), (true, KEY32), (false, KEY)] {
        let a = app.clone();
        win::watch_key(machine, key, move || {
            // an uninstaller removes its entry before it finishes deleting files
            std::thread::sleep(Duration::from_secs(3));
            a.full_scan();
        });
    }
}

fn is_local_vdf(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("local.vdf"))
}

fn is_acf(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("acf"))
}

fn is_epic(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("item"))
}
