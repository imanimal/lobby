//! The commands the window calls (src/lib/api.ts mirrors them). Slow work runs off the main thread.

use crate::launch::PlayHow;
use crate::library::App;
use crate::model::{Added, BookmarkFolder, Candidate, Game, Library, Settings};
use crate::sources::Launch;
use crate::{art, browser, launch, legendary, signin, steam, steam_auth, storage, win};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

type Res<T> = Result<T, String>;
type St<'a> = State<'a, Arc<App>>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn library_get(app: St) -> Library {
    app.library()
}

#[tauri::command]
pub fn library_refresh(app: St) {
    let a = app.inner().clone();
    std::thread::spawn(move || {
        a.full_scan();
        // the window waits on this to end "Look again", so it goes even when the scan found nothing new
        a.emit("library", a.library());
    });
}

#[tauri::command]
pub fn running_get(app: St) -> Vec<crate::model::Running> {
    app.running_list()
}

#[tauri::command]
pub fn candidates_get(app: St) -> Vec<Candidate> {
    app.candidates()
}

/// Adds shortcuts from the scan to the library; the rest of the offered ones are remembered as skipped.
#[tauri::command]
pub fn candidates_add(app: St, ids: Vec<String>, skip: Vec<String>) {
    let cands = app.candidates();
    app.store.edit(|d| {
        for c in cands.iter().filter(|c| ids.contains(&c.id)) {
            if !d.added.iter().any(|a| a.id == c.id) {
                d.added.push(Added { id: c.id.clone(), name: c.name.clone(), target: c.target.clone(), args: c.args.clone(), dir: c.dir.clone(), icon: c.icon.clone(), kind: c.kind.clone() });
            }
            d.dismissed.retain(|x| x != &c.id);
        }
        for s in skip {
            if !d.dismissed.contains(&s) {
                d.dismissed.push(s);
            }
        }
    });
    let a = app.inner().clone();
    std::thread::spawn(move || a.full_scan());
}

/// Adds a program, shortcut or link the user picked. Returns its id.
#[tauri::command]
pub fn game_add(app: St, target: String, name: Option<String>, kind: Option<String>, args: Option<String>) -> Res<String> {
    let target = target.trim().trim_matches('"').to_string();
    if target.is_empty() {
        return Err("Pick a program or shortcut.".into());
    }
    let p = PathBuf::from(&target);
    let (mut target, mut args, mut dir, mut icon) = (target.clone(), args.unwrap_or_default(), String::new(), String::new());
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        let l = win::read_lnk(&p).ok_or("Couldn't read that shortcut.")?;
        target = l.target;
        if args.is_empty() {
            args = l.args;
        }
        dir = l.dir;
        icon = l.icon;
    } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("url")) {
        let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        target = text.lines().find_map(|l| l.strip_prefix("URL=")).unwrap_or_default().trim().to_string();
        icon = text.lines().find_map(|l| l.strip_prefix("IconFile=")).unwrap_or_default().trim().to_string();
    }
    let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| target.clone()));
    let id = app.store.edit(|d| {
        d.next_id += 1;
        let id = format!("manual:{}", d.next_id);
        d.added.push(Added { id: id.clone(), name, target, args, dir, icon, kind: kind.unwrap_or_else(|| "game".into()) });
        id
    });
    app.assemble();
    Ok(id)
}

#[tauri::command]
pub fn game_remove(app: St, id: String) {
    app.store.edit(|d| {
        // kept, so Add games can put it back as it was
        if let Some(a) = d.added.iter().find(|a| a.id == id).cloned() {
            d.removed.retain(|r| r.id != id);
            d.removed.push(a);
        }
        d.added.retain(|a| a.id != id);
        if id.starts_with("lnk:") && !d.dismissed.contains(&id) {
            d.dismissed.push(id.clone());
        }
    });
    app.assemble();
}

/// The games taken off the list, newest first.
#[tauri::command]
pub fn removed_get(app: St) -> Vec<Added> {
    let mut r = app.store.read(|d| d.removed.clone());
    r.reverse();
    r
}

/// Puts a removed game back as it was, with what the user had set for it.
#[tauri::command]
pub fn game_restore(app: St, id: String) -> Res<()> {
    let back = app.store.edit(|d| {
        let Some(at) = d.removed.iter().position(|r| r.id == id) else { return false };
        let a = d.removed.remove(at);
        d.dismissed.retain(|x| *x != a.id);
        if !d.added.iter().any(|x| x.id == a.id) {
            d.added.push(a);
        }
        true
    });
    if !back {
        return Err("That game isn't in the removed list any more.".into());
    }
    app.assemble();
    Ok(())
}

/// Closes a running game: asks it to close as its own X button does, or ends it outright (`force`). Says what it did.
#[tauri::command]
pub async fn game_stop(app: St<'_>, id: String, force: bool) -> Res<String> {
    let a = app.inner().clone();
    blocking(move || crate::launch::stop(&a, &id, force)).await
}

#[tauri::command]
pub async fn game_play(app: St<'_>, id: String, how: Option<PlayHow>) -> Res<()> {
    let a = app.inner().clone();
    blocking(move || launch::play(&a, &id, how.unwrap_or_default())).await
}

#[tauri::command]
pub async fn game_action(app: St<'_>, id: String, action: String) -> Res<()> {
    let a = app.inner().clone();
    blocking(move || action_now(&a, &id, &action)).await
}

fn action_now(app: &Arc<App>, id: &str, action: &str) -> Res<()> {
    let game = app.game(id).ok_or("That game isn't in the library any more.")?;
    let found = app.found.read().unwrap().get(id).cloned().ok_or("That game isn't in the library any more.")?;
    let appid = game.steam_app.filter(|_| game.source == "steam");
    let open = |u: &str| win::shell_start(u, "", None).map(|_| ());
    match action {
        "install" if game.source == "epic" => legendary::install(app, id, epic_base(app)).map(|_| ()),
        "install" => {
            let appid = appid.ok_or("Only Steam games install from here.")?;
            let url = format!("steam://install/{appid}");
            // a Steam that has to sign in first opens the install once it has
            match switch_for(app, &game.owners, game.user.account.as_deref(), &["--".into(), url.clone()])? {
                Switched::No => steam::open_url(&url),
                Switched::Yes | Switched::Stopped => Ok(()),
            }
        }
        "uninstall" => uninstall(app, &game, &found),
        "verify" => steam::open_url(&format!("steam://validate/{}", appid.ok_or("Only Steam games verify from here.")?)),
        "update" => match appid {
            Some(_) => steam_update_now(app, &[id.to_string()]).map(|said| app.say(said)),
            None if legendary::manages(app, id).is_some() => legendary::update(app, &[id.to_string()]).map(|_| ()),
            None if crate::updates::update(app, &[id.to_string()]) > 0 => Ok(()),
            None if crate::updates::job(id).is_some() => Ok(()),
            None => action_now(app, id, "launcher"),
        },
        "launcher" => match &found.open_in {
            Some(Launch::Shell { target, args, dir }) => win::shell_start(target, args, dir.as_deref()).map(|_| ()),
            Some(Launch::Steam(a)) => steam::open_url(&format!("steam://nav/games/details/{a}")),
            None => Err("It has no launcher to open.".into()),
        },
        "folder" => {
            // a program that sits in a shared folder (Downloads) shows selected there
            let d = game.install_dir.or(game.exe).ok_or("nogames doesn't know its folder.")?;
            win::reveal(Path::new(&d));
            Ok(())
        }
        "store" => open(game.store_url.as_deref().ok_or("It has no store page.")?),
        "community" => open(&format!("https://steamcommunity.com/app/{}", appid.ok_or("Only Steam games have a community hub.")?)),
        "achievements" => {
            let a = appid.ok_or("Only Steam games have achievements here.")?;
            match game.owners.first() {
                Some(o) => open(&format!("https://steamcommunity.com/profiles/{o}/stats/{a}/achievements")),
                None => open(&format!("https://steamcommunity.com/stats/{a}/achievements")),
            }
        }
        "shortcut" => desktop_shortcut(app, &game.name, id, found.exe.as_deref()),
        "links" => browser::open(app, id),
        x if x.starts_with("extra:") => {
            let e = game.extras.iter().find(|e| e.id == x[6..]).ok_or("That option is gone.")?;
            win::shell_start(&e.target, &e.args, None).map(|_| ())
        }
        _ => Err(format!("Unknown action {action}.")),
    }
}

/// Removes a game the way its launcher or installer does (see `sources::Uninstall`). The window asks first where
/// nothing else will: legendary's uninstall and the Recycle Bin.
fn uninstall(app: &Arc<App>, game: &Game, found: &crate::sources::Found) -> Res<()> {
    use crate::sources::Uninstall;
    if app.running.lock().unwrap().contains_key(&game.id) {
        return Err(format!("{} is running. Close it first.", game.name));
    }
    match found.uninstall.as_ref().ok_or("nogames doesn't know how to uninstall this one.")? {
        Uninstall::Steam(appid) => steam::open_url(&format!("steam://uninstall/{appid}")),
        Uninstall::Legendary => legendary::uninstall(app, &game.id).map(|said| app.say(said)),
        // the uninstaller asks for itself; its entry leaving the registry rescans the library
        Uninstall::Run { target, args } => win::shell_start(target, args, None).map(|_| ()),
        Uninstall::Launcher => action_now(app, &game.id, "launcher"),
        Uninstall::Recycle(dir) => {
            win::recycle(dir)?;
            let a = app.clone();
            std::thread::spawn(move || a.full_scan());
            Ok(())
        }
        Uninstall::Folder(dir) => {
            win::reveal(dir);
            Ok(())
        }
    }
}

/// Updates Steam games without a Steam window: closes Steam, sets the games to update as soon as it starts, and starts
/// it again in the tray. Each game needs an account that owns it, so it goes account by account: first the one that
/// owns most of them (out of the signed-in one and those with a saved sign-in, so Steam doesn't ask for a password),
/// then the others in the background, then back to the account it started on. Says what Steam did, and what it left.
#[tauri::command]
pub async fn steam_update(app: St<'_>, ids: Vec<String>) -> Res<String> {
    let a = app.inner().clone();
    blocking(move || steam_update_now(&a, &ids)).await
}

/// One sign-in's worth of Steam updates.
struct Round {
    acct: steam::Account,
    apps: Vec<u32>,
}

/// Goes up with each Update click, so the rounds an older click left waiting stop.
static STEAM_ROUNDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn steam_update_now(app: &Arc<App>, ids: &[String]) -> Res<String> {
    use std::sync::atomic::Ordering;
    let (root, accounts) = {
        let s = app.scan.read().unwrap();
        (s.steam_root.clone(), s.accounts.clone())
    };
    let root = root.ok_or("Steam isn't installed.")?;
    let games: Vec<Game> = ids.iter().filter_map(|id| app.game(id)).filter(|g| g.source == "steam" && g.steam_app.is_some()).collect();
    if games.is_empty() {
        return Ok("Nothing from Steam to update.".into());
    }
    if steam::running_app() != 0 {
        return Err("A Steam game is running. Updating restarts Steam, so close the game first.".into());
    }
    let auto = steam::auto_login_user();
    let current = steam::signed_in_as().or_else(|| accounts.iter().find(|a| a.account_name.eq_ignore_ascii_case(&auto)).map(|a| a.id32));
    let owns = |a: &steam::Account, g: &Game| g.owners.is_empty() || g.owners.contains(&a.id64);
    // the account that owns most of what's left goes next, the signed-in one first on a tie
    let mut left: Vec<&Game> = games.iter().collect();
    let mut rounds: Vec<Round> = Vec::new();
    loop {
        let pick = accounts
            .iter()
            .filter(|a| (signin::ready(a) || Some(a.id32) == current) && !rounds.iter().any(|r| r.acct.id32 == a.id32))
            .max_by_key(|a| (left.iter().filter(|g| owns(a, g)).count(), Some(a.id32) == current))
            .filter(|a| left.iter().any(|g| owns(a, g)));
        let Some(a) = pick else { break };
        let apps = left.iter().filter(|g| owns(a, g)).filter_map(|g| g.steam_app).collect();
        left.retain(|g| !owns(a, g));
        rounds.push(Round { acct: a.clone(), apps });
    }
    if rounds.is_empty() {
        return Err("None of these games belong to a Steam account nogames can sign in to. Save its password on the Accounts page, or sign in to it in Steam once with Remember me ticked.".into());
    }
    let turn = STEAM_ROUNDS.fetch_add(1, Ordering::SeqCst) + 1;
    let first = rounds.remove(0);
    let name = |a: &steam::Account| if a.persona.is_empty() { a.account_name.clone() } else { a.persona.clone() };
    // each game says what it's waiting on until Steam itself reports its download
    for app_id in &first.apps {
        crate::updates::hold(app, &format!("steam:{app_id}"), "Steam is restarting in the tray to update it".into());
    }
    for r in &rounds {
        for app_id in &r.apps {
            crate::updates::hold(app, &format!("steam:{app_id}"), format!("Its turn comes when Steam signs in as {}, after the games before it", name(&r.acct)));
        }
    }
    steam::close(&root);
    steam::update_first(&root, &first.apps);
    if Some(first.acct.id32) != current {
        signin::prepare(app, &root, &first.acct)?;
    }
    steam::start_hidden(&root)?;
    let count = |n: usize| if n == 1 { "1 game".to_string() } else { format!("{n} games") };
    // say what Steam did, not what it was asked to do
    let began = steam::update_started(&root, &first.apps, std::time::Duration::from_secs(60));
    for app_id in &first.apps {
        crate::updates::release(&format!("steam:{app_id}"));
    }
    app.assemble();
    let mut say = if began {
        format!("Steam is updating {} in the background. The list shows how far each one is.", count(first.apps.len()))
    } else if steam::signed_in_as().is_none() {
        // nothing downloads until Steam is signed in, and it's asking the user
        steam::open_url("steam://open/main").ok();
        format!("Steam started but isn't signed in, so {} can't update yet. Its window is open: sign in there and the update starts by itself.", count(first.apps.len()))
    } else {
        format!("Steam is signed in but hasn't begun {} after a minute. It usually starts shortly: the list shows it the moment it does.", count(first.apps.len()))
    };
    let home = accounts.iter().find(|a| Some(a.id32) == current).cloned();
    if !rounds.is_empty() {
        let more: usize = rounds.iter().map(|r| r.apps.len()).sum();
        let who: Vec<String> = rounds.iter().map(|r| name(&r.acct)).collect();
        say.push_str(&format!(" After that it signs in to {} for {} more", who.join(", then "), count(more)));
        say.push_str(&home.as_ref().map(|h| format!(", and back to {} at the end.", name(h))).unwrap_or_else(|| ".".into()));
    }
    if !left.is_empty() {
        say.push_str(&format!(" {} more need a Steam account nogames can't sign in to. Save its password on the Accounts page.", count(left.len())));
    }
    if !rounds.is_empty() || home.as_ref().is_some_and(|h| h.id32 != first.acct.id32) {
        let app = app.clone();
        std::thread::spawn(move || steam_update_rest(&app, &root, turn, first, rounds, home));
    }
    Ok(say)
}

/// The rounds after the first: as each account's games finish, Steam restarts in the tray on the next account, and at
/// the end on the one it started with. It stops when the user clicks Update again, or is using Steam (a game is
/// running, or Steam is on an account this didn't put it on).
fn steam_update_rest(app: &Arc<App>, root: &Path, turn: u64, first: Round, rest: Vec<Round>, home: Option<steam::Account>) {
    use std::sync::atomic::Ordering;
    let name = |a: &steam::Account| if a.persona.is_empty() { a.account_name.clone() } else { a.persona.clone() };
    let mut on = first;
    let mut rest: std::collections::VecDeque<Round> = rest.into();
    // the games still waiting for their account stop saying so when the rounds end early
    let give_up = |rest: &std::collections::VecDeque<Round>, why: Option<String>| {
        for app_id in rest.iter().flat_map(|r| r.apps.iter()) {
            crate::updates::release(&format!("steam:{app_id}"));
        }
        app.assemble();
        if let Some(why) = why.filter(|_| !rest.is_empty()) {
            app.warn(why);
        }
    };
    loop {
        let done = steam::updates_done(root, &on.apps, std::time::Duration::from_secs(12 * 3600));
        if STEAM_ROUNDS.load(Ordering::SeqCst) != turn {
            // a newer Update click took over, with its own notes
            return;
        }
        if !done {
            return give_up(&rest, Some(format!("Steam didn't finish {}'s updates, so the other accounts' games didn't get their turn. Click Update all to try again.", name(&on.acct))));
        }
        let next = rest.pop_front();
        let to = match (&next, &home) {
            (Some(r), _) => r.acct.clone(),
            (None, Some(h)) if h.id32 != on.acct.id32 => h.clone(),
            _ => return,
        };
        if steam::running_app() != 0 || steam::signed_in_as().is_some_and(|u| u != on.acct.id32) {
            let mut left = rest;
            left.extend(next);
            return give_up(&left, Some("Steam is in use, so the other accounts' games didn't update. Click Update all when you're done playing.".into()));
        }
        if let Some(r) = &next {
            for app_id in &r.apps {
                crate::updates::hold(app, &format!("steam:{app_id}"), format!("Steam is signing in as {} to update it", name(&r.acct)));
            }
        }
        steam::close(root);
        if let Some(r) = &next {
            steam::update_first(root, &r.apps);
        }
        if let Err(e) = signin::prepare(app, root, &to).and_then(|_| steam::start_hidden(root)) {
            let mut left = rest;
            left.extend(next);
            return give_up(&left, Some(format!("Steam couldn't sign in as {}, so its games didn't update. {e}", name(&to))));
        }
        match next {
            Some(r) => {
                steam::update_started(root, &r.apps, std::time::Duration::from_secs(60));
                for app_id in &r.apps {
                    crate::updates::release(&format!("steam:{app_id}"));
                }
                app.assemble();
                on = r;
            }
            None => {
                app.say(format!("Every Steam update is done. Steam is back on {}.", name(&to)));
                return;
            }
        }
    }
}

#[tauri::command]
pub fn epic_account(app: St) -> legendary::Account {
    legendary::account(&app)
}

/// Signs legendary in with the Epic launcher's saved sign-in, which signs the launcher out.
#[tauri::command]
pub async fn epic_sign_in_import(app: St<'_>) -> Res<legendary::Account> {
    legendary::sign_in_import(app.inner().clone()).await
}

/// Opens Epic's sign-in page. The account arrives in an "epic" event once the user signs in there.
#[tauri::command]
pub async fn epic_sign_in_web(app: St<'_>) -> Res<()> {
    legendary::sign_in_web(app.inner().clone()).await
}

#[tauri::command]
pub async fn epic_sign_out(app: St<'_>) -> Res<legendary::Account> {
    let a = app.inner().clone();
    blocking(move || legendary::sign_out(&a)).await
}

/// Takes in games the Epic launcher installed since, and looks for updates. Says what it found.
#[tauri::command]
pub async fn epic_check(app: St<'_>) -> Res<String> {
    let a = app.inner().clone();
    blocking(move || {
        Ok(match legendary::refresh(&a)? {
            None => "nogames is already looking for Epic updates.".into(),
            Some(0) => "Your Epic games are up to date.".into(),
            Some(1) => "1 Epic game has an update.".into(),
            Some(n) => format!("{n} Epic games have updates."),
        })
    })
    .await
}

/// Updates Epic games through legendary, one at a time, with their progress in "status" events. Says what it did.
#[tauri::command]
pub fn epic_update(app: St, ids: Vec<String>) -> Res<String> {
    legendary::update(&app, &ids)
}

/// What installing an Epic game takes: the folder it goes in, and what Epic says it downloads and takes on disk.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpicInstallInfo {
    dir: String,
    download: Option<u64>,
    disk: Option<u64>,
}

#[tauri::command]
pub async fn epic_install_info(app: St<'_>, id: String) -> Res<EpicInstallInfo> {
    let a = app.inner().clone();
    blocking(move || {
        let (download, disk) = legendary::sizes(&id)?;
        Ok(EpicInstallInfo { dir: epic_base(&a).to_string_lossy().into_owned(), download, disk })
    })
    .await
}

/// The folder Epic installs go in: the one picked last time, or Epic Games on the drive with the most free space.
fn epic_base(app: &App) -> PathBuf {
    let d = app.store.settings().epic_dir;
    if d.trim().is_empty() {
        legendary::default_base()
    } else {
        PathBuf::from(d.trim())
    }
}

/// Installs an Epic game through legendary into `dir`, and keeps `dir` for the next one. Says what it did.
#[tauri::command]
pub async fn epic_install(app: St<'_>, id: String, dir: String) -> Res<String> {
    let a = app.inner().clone();
    blocking(move || {
        let dir = PathBuf::from(dir.trim());
        if !dir.is_absolute() {
            return Err("Pick a folder for it first.".into());
        }
        let said = legendary::install(&a, &id, dir.clone())?;
        a.store.edit(|d| d.settings.epic_dir = dir.to_string_lossy().into_owned());
        Ok(said)
    })
    .await
}

/// Free space on the drive a folder is on, even before the folder exists.
#[tauri::command]
pub fn disk_free(path: String) -> Res<u64> {
    win::free_space(Path::new(&path)).ok_or_else(|| "Windows couldn't say how much space is free there.".into())
}

enum Switched {
    /// Steam was signed in to the right account already.
    No,
    /// Steam signed in to another account and took `then` along.
    Yes,
    /// The user stopped it, or closed Steam first.
    Stopped,
}

/// Signs Steam in to an account that owns the game, when the signed-in one doesn't. `then` goes on Steam's command
/// line when it switches.
fn switch_for(app: &App, owners: &[String], want: Option<&str>, then: &[String]) -> Res<Switched> {
    let (root, accounts) = {
        let s = app.scan.read().unwrap();
        (s.steam_root.clone(), s.accounts.clone())
    };
    let Some(root) = root else { return Err("Steam isn't installed.".into()) };
    let current = steam::signed_in_as();
    let pick = match want.and_then(|w| accounts.iter().find(|a| a.id64 == w)) {
        Some(w) => w,
        None if owners.is_empty() || accounts.iter().any(|a| Some(a.id32) == current && owners.contains(&a.id64)) => return Ok(Switched::No),
        None => match accounts.iter().filter(|a| owners.contains(&a.id64)).max_by_key(|a| (signin::ready(a), a.timestamp.unwrap_or(0))) {
            Some(a) => a,
            None => return Ok(Switched::No),
        },
    };
    if current == Some(pick.id32) {
        return Ok(Switched::No);
    }
    let signed = signin::switch(app, &root, pick, then);
    app.assemble();
    Ok(if signed? { Switched::Yes } else { Switched::Stopped })
}

/// A desktop shortcut that starts the game through Lobby (so the right Steam account signs in first).
fn desktop_shortcut(app: &App, name: &str, id: &str, exe: Option<&Path>) -> Res<()> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let desk = win::known_folder("desktop").ok_or("Couldn't find the desktop.")?;
    let safe: String = name.chars().filter(|c| !r#"<>:"/\|?*"#.contains(*c)).collect();
    let mut icon = exe.map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    if icon.is_empty() {
        if let Some(appid) = id.strip_prefix("steam:").and_then(|a| a.parse::<u32>().ok()) {
            let s = app.scan.read().unwrap();
            if let (Some(root), Some(info)) = (&s.steam_root, s.appinfo.get(&appid)) {
                if let Some(p) = info.icon.as_deref().and_then(|h| steam::client_icon(root, h)) {
                    icon = p.to_string_lossy().into_owned();
                }
            }
        }
    }
    if icon.is_empty() {
        icon = me.to_string_lossy().into_owned();
    }
    win::write_lnk(
        &desk.join(format!("{safe}.lnk")),
        &win::Lnk { target: me.to_string_lossy().into(), args: format!("--play \"{id}\""), dir: me.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), icon, icon_index: 0 },
    )
}

/// Changes a game's own settings. `patch` has the fields to change, as in GameUser.
#[tauri::command]
pub fn game_set(app: St, id: String, patch: serde_json::Value) -> Res<()> {
    app.store.edit_user(&id, |u| -> Res<()> {
        let mut v = serde_json::to_value(&*u).map_err(|e| e.to_string())?;
        if let (Some(o), Some(p)) = (v.as_object_mut(), patch.as_object()) {
            for (k, val) in p {
                o.insert(k.clone(), val.clone());
            }
            // a way picked by hand, even the usual one, stays picked over the mod manager used last
            if p.contains_key("playDefault") {
                o.insert("playPicked".into(), serde_json::Value::Bool(true));
            }
        }
        *u = serde_json::from_value(v).map_err(|e| e.to_string())?;
        Ok(())
    })?;
    if let Some(cs) = patch.get("collections").and_then(|c| c.as_array()) {
        app.store.edit(|d| {
            for c in cs.iter().filter_map(|c| c.as_str()) {
                if !d.collections.iter().any(|x| x == c) {
                    d.collections.push(c.to_string());
                }
            }
        });
    }
    app.assemble();
    Ok(())
}

#[tauri::command]
pub fn collections_set(app: St, list: Vec<String>) {
    app.store.edit(|d| {
        for g in d.games.values_mut() {
            g.collections.retain(|c| list.contains(c));
        }
        d.collections = list;
    });
    app.assemble();
}

#[tauri::command]
pub async fn game_art_set(app: St<'_>, id: String, kind: String, from: String) -> Res<()> {
    let name = art::save_user_art(&app, &id, &kind, &from).await?;
    let old = app.store.edit_user(&id, |u| u.art.insert(kind.clone(), name));
    if let Some(old) = old {
        let _ = std::fs::remove_file(app.data_dir.join("art").join(old));
    }
    app.assemble();
    Ok(())
}

/// Goes back to the art Lobby finds by itself (and looks again online).
#[tauri::command]
pub fn game_art_reset(app: St, id: String, kind: Option<String>) {
    let removed: Vec<String> = app.store.edit_user(&id, |u| match &kind {
        Some(k) => u.art.remove(k).into_iter().collect(),
        None => std::mem::take(&mut u.art).into_values().collect(),
    });
    for f in removed {
        let _ = std::fs::remove_file(app.data_dir.join("art").join(f));
    }
    art::forget(&app, &id);
    app.store.edit_user(&id, |u| u.art_reset = crate::model::now());
    app.assemble();
}

fn steam_account(app: &App, id64: &str) -> Res<(PathBuf, steam::Account)> {
    let s = app.scan.read().unwrap();
    let root = s.steam_root.clone().ok_or("Steam isn't installed.")?;
    let acct = s.accounts.iter().find(|x| x.id64 == id64).cloned().ok_or("Steam doesn't have that account saved.")?;
    Ok((root, acct))
}

/// Signs Steam in to an account. False when the user stopped it or closed Steam first.
#[tauri::command]
pub async fn steam_switch(app: St<'_>, id64: String) -> Res<bool> {
    let a = app.inner().clone();
    blocking(move || {
        let (root, acct) = steam_account(&a, &id64)?;
        let signed = signin::switch(&a, &root, &acct, &[]);
        a.assemble();
        signed
    })
    .await
}

/// Stops the account switch or sign-in that's running. Its waits end at once.
#[tauri::command]
pub fn steam_switch_stop() {
    signin::stop();
}

/// The Steam Guard code the user typed for the sign-in that's waiting for one.
#[tauri::command]
pub fn steam_guard_code(code: String) {
    steam_auth::submit_code(&code);
}

/// Checks a Steam password with Steam and keeps it in Windows Credential Manager. Says what it did.
#[tauri::command]
pub async fn steam_password_save(app: St<'_>, id64: String, password: String) -> Res<String> {
    let a = app.inner().clone();
    blocking(move || {
        let (_, acct) = steam_account(&a, &id64)?;
        let said = signin::save_password(&a, &acct, &password);
        a.assemble();
        said
    })
    .await
}

/// Takes an account's saved password and sign-in out of nogames.
#[tauri::command]
pub async fn steam_sign_in_forget(app: St<'_>, id64: String) -> Res<()> {
    let a = app.inner().clone();
    blocking(move || {
        let (_, acct) = steam_account(&a, &id64)?;
        signin::forget(&a, &acct);
        a.assemble();
        Ok(())
    })
    .await
}

/// Lets nogames keep Steam's sign-in for an account again.
#[tauri::command]
pub async fn steam_sign_in_keep(app: St<'_>, id64: String) -> Res<()> {
    let a = app.inner().clone();
    blocking(move || {
        let (_, acct) = steam_account(&a, &id64)?;
        signin::keep(&a, &acct);
        a.assemble();
        Ok(())
    })
    .await
}

/// Reads every account's owned games with the Steam web API key from Settings.
#[tauri::command]
pub async fn steam_owned_fetch(app: St<'_>) -> Res<usize> {
    let key = app.store.settings().steam_api_key.trim().to_string();
    if key.is_empty() {
        return Err("Add a Steam web API key in Settings first.".into());
    }
    let ids: Vec<String> = app.scan.read().unwrap().accounts.iter().map(|a| a.id64.clone()).collect();
    let n = crate::library::fetch_owned(&app.cache_dir, &key, &ids).await?;
    let a = app.inner().clone();
    std::thread::spawn(move || a.full_scan());
    Ok(n)
}

#[tauri::command]
pub fn settings_get(app: St) -> Settings {
    app.store.settings()
}

#[tauri::command]
pub fn settings_set(handle: AppHandle, app: St, patch: serde_json::Value) -> Res<Settings> {
    let before = app.store.settings();
    let after = app.store.edit(|d| -> Res<Settings> {
        let mut v = serde_json::to_value(&d.settings).map_err(|e| e.to_string())?;
        if let (Some(o), Some(p)) = (v.as_object_mut(), patch.as_object()) {
            for (k, val) in p {
                o.insert(k.clone(), val.clone());
            }
        }
        d.settings = serde_json::from_value(v).map_err(|e| e.to_string())?;
        Ok(d.settings.clone())
    })?;
    if before.start_with_windows != after.start_with_windows {
        crate::apply_autostart(&handle, after.start_with_windows);
    }
    if before.summon_key != after.summon_key {
        crate::apply_summon_key(&handle, &before.summon_key, &after.summon_key)?;
    }
    if before.game_folders != after.game_folders || before.show_apps != after.show_apps {
        let a = app.inner().clone();
        std::thread::spawn(move || a.full_scan());
    }
    Ok(after)
}

#[tauri::command]
pub async fn storage_get(app: St<'_>) -> Res<storage::Storage> {
    let a = app.inner().clone();
    blocking(move || Ok(storage::scan(&a))).await
}

#[tauri::command]
pub async fn storage_clear(path: String) -> Res<u64> {
    blocking(move || storage::clear(&path)).await
}

#[tauri::command]
pub fn open_path(path: String) {
    win::reveal(Path::new(&path));
}

#[tauri::command]
pub fn open_url(url: String) -> Res<()> {
    let ok = ["http://", "https://", "steam://", "com.epicgames.launcher://", "gachamod://", "uplay://", "mailto:"].iter().any(|p| url.starts_with(p));
    if !ok {
        return Err("nogames only opens web and launcher links.".into());
    }
    win::shell_start(&url, "", None).map(|_| ())
}

/// Starts a program by its path (a launcher from the Accounts page, a tool).
#[tauri::command]
pub fn open_program(app: St, target: String) -> Res<()> {
    let known = {
        let lib = app.library();
        lib.sources.iter().any(|s| s.exe.as_deref() == Some(target.as_str()))
    };
    if !known {
        return Err("nogames only opens the launchers it found.".into());
    }
    win::shell_start(&target, "", None).map(|_| ())
}

#[tauri::command]
pub async fn bookmarks_get(app: St<'_>) -> Res<Vec<BookmarkFolder>> {
    let tmp = app.cache_dir.join("tmp");
    blocking(move || Ok(browser::bookmark_folders(&tmp))).await
}

#[tauri::command]
pub fn browser_open(app: St, id: String) -> Res<()> {
    browser::open(&app, &id)
}

#[tauri::command]
pub fn browser_state() -> browser::BrowserState {
    browser::state()
}

#[tauri::command]
pub fn browser_tab(handle: AppHandle, index: usize) {
    browser::activate(&handle, index);
}

#[tauri::command]
pub fn browser_close_tab(handle: AppHandle, index: usize) {
    browser::close_tab(&handle, index);
}

#[tauri::command]
pub fn browser_nav(handle: AppHandle, what: String) {
    browser::nav(&handle, &what);
}

#[tauri::command]
pub fn browser_add(handle: AppHandle, url: String) -> Res<()> {
    let url = if url.contains("://") { url } else { format!("https://{url}") };
    let i = browser::add_tab(&handle, &url, "")?;
    browser::activate(&handle, i);
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
    started_hidden: bool,
}

#[tauri::command]
pub fn app_info(handle: AppHandle, app: St) -> AppInfo {
    AppInfo {
        version: handle.package_info().version.to_string(),
        data_dir: app.data_dir.to_string_lossy().into(),
        started_hidden: std::env::args().any(|a| a == "--hidden"),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

#[tauri::command]
pub async fn update_check(handle: AppHandle) -> Res<Option<UpdateInfo>> {
    use tauri_plugin_updater::UpdaterExt;
    let up = handle.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    Ok(up.map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone() }))
}

#[tauri::command]
pub async fn update_install(handle: AppHandle) -> Res<()> {
    use tauri_plugin_updater::UpdaterExt;
    let up = handle.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?.ok_or("nogames is up to date.")?;
    up.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    handle.restart();
}

#[tauri::command]
pub fn quit(handle: AppHandle) {
    handle.exit(0);
}

#[tauri::command]
pub fn main_window(handle: AppHandle, what: String) {
    if let Some(w) = handle.get_webview_window("main") {
        let _ = match what.as_str() {
            "hide" => w.hide(),
            "minimize" => w.minimize(),
            _ => w.show(),
        };
    }
}
