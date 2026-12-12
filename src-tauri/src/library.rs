//! The library: everything every source found, merged with the user's own settings, plus the app's shared state.
//!
//! A full scan reads the slow things (appinfo.vdf, every account's localconfig, the registry's program list, the
//! Modrinth database). Steam writes its appmanifests while it downloads, so a change there only re-reads the
//! manifests and puts the list together again.

use crate::model::{now, Added, Candidate, Extra, Game, Library, Running, SourceInfo, SteamAccount};
use crate::sources::{self, Found, Launch, Program, Uninstall};
use crate::steam::{self, AppInfo};
use crate::store::Store;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
pub struct Scan {
    pub steam_root: Option<PathBuf>,
    pub steam_libs: Vec<PathBuf>,
    pub accounts: Vec<steam::Account>,
    pub played: HashMap<String, HashMap<u32, steam::Played>>,
    pub appinfo: HashMap<u32, AppInfo>,
    /// Owned games from Steam's web API, per account (only with an API key).
    pub owned: HashMap<String, Vec<(u32, String, u64)>>,
    pub programs: Vec<Program>,
    pub others: Vec<Found>,
    pub steam_shortcuts: Vec<Found>,
    pub candidates: Vec<Candidate>,
    pub gachamod: bool,
    /// Mod managers and the games each one manages.
    pub loaders: Vec<crate::mods::Loader>,
}

pub struct App {
    pub handle: AppHandle,
    pub store: Store,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub scan: RwLock<Scan>,
    /// Every item by id, with how to start it and where its art is.
    pub found: RwLock<HashMap<String, Found>>,
    pub games: RwLock<Vec<Game>>,
    pub running: Mutex<HashMap<String, i64>>,
    pub scanning: Mutex<bool>,
    /// The Epic account legendary signed in to, its games, and their updates.
    pub epic: Mutex<crate::legendary::State>,
    /// The newest versions other launchers' update services named (updates.rs).
    pub latest: Mutex<HashMap<String, String>>,
}

impl App {
    pub fn new(handle: AppHandle, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            handle,
            store: Store::load(&data_dir),
            data_dir,
            cache_dir,
            scan: RwLock::new(Scan::default()),
            found: RwLock::new(HashMap::new()),
            games: RwLock::new(Vec::new()),
            running: Mutex::new(HashMap::new()),
            scanning: Mutex::new(false),
            epic: Mutex::new(Default::default()),
            latest: Mutex::new(HashMap::new()),
        }
    }

    pub fn emit<S: serde::Serialize + Clone>(&self, event: &str, payload: S) {
        let _ = self.handle.emit(event, payload);
    }

    /// A sentence for the user about something that went as asked (a toast).
    pub fn say(&self, text: impl Into<String>) {
        self.emit("notice", serde_json::json!({ "text": text.into(), "bad": false }));
    }

    /// A sentence for the user about something that didn't: what happened, and what to do or what nogames did.
    pub fn warn(&self, text: impl Into<String>) {
        self.emit("notice", serde_json::json!({ "text": text.into(), "bad": true }));
    }

    pub fn game(&self, id: &str) -> Option<Game> {
        self.games.read().unwrap().iter().find(|g| g.id == id).cloned()
    }

    pub fn running_list(&self) -> Vec<Running> {
        self.running.lock().unwrap().iter().map(|(id, since)| Running { id: id.clone(), since: *since }).collect()
    }

    /// Reads everything again, then puts the library together and sends it to the window.
    pub fn full_scan(&self) {
        {
            let mut s = self.scanning.lock().unwrap();
            if *s {
                return;
            }
            *s = true;
        }
        let settings = self.store.settings();
        let mut scan = Scan::default();
        scan.programs = sources::programs();
        scan.gachamod = sources::gachamod_installed(&scan.programs);
        if let Some(root) = steam::root() {
            scan.steam_libs = steam::libraries(&root);
            scan.accounts = steam::accounts(&root);
            for a in &scan.accounts {
                scan.played.insert(a.id64.clone(), steam::played(&root, a.id32));
                for sc in steam::shortcuts(&root, a.id32) {
                    let f = steam_shortcut(&root, a.id32, &sc, &scan.programs, &settings.game_folders);
                    if !scan.steam_shortcuts.iter().any(|s| s.id == f.id) {
                        scan.steam_shortcuts.push(f);
                    }
                }
            }
            scan.appinfo = steam::appinfo(&root);
            for a in &scan.accounts {
                if let Some(list) = read_owned_cache(&self.cache_dir, &a.id64) {
                    scan.owned.insert(a.id64.clone(), list);
                }
            }
            scan.steam_root = Some(root);
        }
        let tmp = self.cache_dir.join("tmp");
        let progs = &scan.programs;
        let mut others = Vec::new();
        others.extend(sources::epic());
        others.extend(sources::hoyoplay(progs));
        others.extend(sources::gryphlink(progs));
        others.extend(sources::riot(progs));
        others.extend(sources::battlenet(progs));
        others.extend(sources::ubisoft(progs));
        others.extend(sources::gog(progs));
        others.extend(sources::modrinth(progs, &tmp));
        scan.others = others;
        scan.loaders = crate::mods::find(progs, &tmp);

        // shortcuts and programs not in a launcher: suggested games join the library by themselves once
        let mut known: Vec<String> = Vec::new();
        for f in scan.others.iter().chain(scan.steam_shortcuts.iter()) {
            if let Some(d) = &f.dir {
                known.push(d.to_string_lossy().to_lowercase());
            }
            if let Some(e) = &f.exe {
                known.push(e.to_string_lossy().to_lowercase());
            }
        }
        for lib in &scan.steam_libs {
            known.push(lib.join("steamapps").to_string_lossy().to_lowercase());
        }
        let (added, dismissed): (Vec<Added>, Vec<String>) = self.store.read(|d| (d.added.clone(), d.dismissed.clone()));
        for a in &added {
            known.push(sources::stable_target(&a.target));
        }
        scan.candidates = sources::candidates(progs, &known, &settings.game_folders);
        let fresh: Vec<Added> = scan
            .candidates
            .iter()
            .filter(|c| c.suggested && !dismissed.contains(&c.id) && !added.iter().any(|a| a.id == c.id))
            .map(|c| Added { id: c.id.clone(), name: c.name.clone(), target: c.target.clone(), args: c.args.clone(), dir: c.dir.clone(), icon: c.icon.clone(), kind: c.kind.clone() })
            .collect();
        if !fresh.is_empty() {
            let ids: HashSet<String> = fresh.iter().map(|a| a.id.clone()).collect();
            self.store.edit(|d| d.added.extend(fresh));
            scan.candidates.retain(|c| !ids.contains(&c.id));
        }
        *self.scan.write().unwrap() = scan;
        // keep the sign-ins Steam saved since the last look
        crate::signin::capture(self);
        self.assemble();
        *self.scanning.lock().unwrap() = false;
        // follow the version files of what was found, and ask about updates for games that are new to this run
        if let Some(me) = tauri::Manager::try_state::<std::sync::Arc<App>>(&self.handle).map(|s| s.inner().clone()) {
            crate::launch::watch_versions(&me);
            crate::updates::ask_new(&me);
        }
    }

    /// Re-reads Steam's manifests and puts the library together from what the last scan found.
    pub fn assemble(&self) {
        let scan = self.scan.read().unwrap();
        let mut all: Vec<Found> = Vec::new();
        let mut steam_ids = HashSet::new();
        let updating = steam::updating_apps();
        if scan.steam_root.is_some() {
            let manifests = steam::manifests(&scan.steam_libs);
            for m in manifests {
                if steam::not_a_game(m.appid) || !steam_ids.insert(m.appid) {
                    continue;
                }
                let info = scan.appinfo.get(&m.appid);
                let kind = info.map(|i| i.kind.as_str()).unwrap_or("");
                if kind == "tool" || kind == "config" {
                    continue;
                }
                let name = info.map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or(m.name.clone());
                let mut f = steam_found(m.appid, name, kind, info);
                f.installed = m.flags & 4 != 0 || m.size > 0;
                // a manifest means Steam has files for it, even a paused first download: Steam removes those too
                f.uninstall = Some(Uninstall::Steam(m.appid));
                f.dir = Some(m.dir.clone());
                f.size = (m.size > 0).then_some(m.size);
                f.last_played = m.last_played;
                f.status = steam::status(&m, updating.contains(&m.appid));
                f.choices = steam::choices(info, &m.beta);
                if let Some(o) = &m.owner {
                    f.owners.push(o.clone());
                }
                all.push(f);
            }
            // played and owned games that aren't installed
            let mut extra: HashMap<u32, Found> = HashMap::new();
            for a in &scan.accounts {
                let played = scan.played.get(&a.id64);
                let mut ids: Vec<(u32, Option<String>)> = played.map(|p| p.keys().map(|k| (*k, None)).collect()).unwrap_or_default();
                if let Some(owned) = scan.owned.get(&a.id64) {
                    ids.extend(owned.iter().map(|(id, n, _)| (*id, Some(n.clone()))));
                }
                for (id, owned_name) in ids {
                    if steam_ids.contains(&id) || steam::not_a_game(id) {
                        continue;
                    }
                    let info = scan.appinfo.get(&id);
                    let kind = info.map(|i| i.kind.as_str()).unwrap_or("");
                    if !steam::is_game_kind(kind) && kind != "application" {
                        continue;
                    }
                    let Some(name) = info.map(|i| i.name.clone()).filter(|n| !n.is_empty()).or(owned_name) else { continue };
                    let f = extra.entry(id).or_insert_with(|| {
                        let mut f = steam_found(id, name, kind, info);
                        f.installed = false;
                        f
                    });
                    if !f.owners.contains(&a.id64) {
                        f.owners.push(a.id64.clone());
                    }
                }
            }
            let mut extra: Vec<Found> = extra.into_values().collect();
            extra.sort_by_key(|f| f.steam_app);
            all.extend(extra);
            // playtime and last played from every account's localconfig, owners too
            for f in all.iter_mut() {
                let Some(id) = f.steam_app else { continue };
                let mut mins = 0;
                for a in &scan.accounts {
                    if let Some(p) = scan.played.get(&a.id64).and_then(|m| m.get(&id)) {
                        mins += p.minutes;
                        f.last_played = f.last_played.max(p.last);
                        if !f.owners.contains(&a.id64) {
                            f.owners.push(a.id64.clone());
                        }
                    }
                    if let Some((_, _, m)) = scan.owned.get(&a.id64).and_then(|o| o.iter().find(|(i, _, _)| *i == id)) {
                        mins = mins.max(*m);
                    }
                }
                f.playtime = (mins > 0).then_some(mins);
            }
        }
        all.extend(scan.steam_shortcuts.iter().cloned());
        all.extend(scan.others.iter().cloned());
        crate::legendary::overlay(self, &mut all);
        let (added, users, sizes, roots) = self.store.read(|d| (d.added.clone(), d.games.clone(), d.sizes.clone(), d.settings.game_folders.clone()));
        // one card per program, and one per game: a second shortcut with the game's name (a mod's .bat beside its
        // exe) becomes another way to start it
        let mut other_ways: HashMap<String, Vec<Extra>> = HashMap::new();
        let mut by_name: HashMap<String, String> = HashMap::new();
        let mut targets = HashSet::new();
        for a in &added {
            // a shortcut Lobby took in by itself before it knew the program only sets the game up
            if a.id.starts_with("lnk:") && sources::setup_only(&a.target) {
                continue;
            }
            if !targets.insert(format!("{}|{}", sources::stable_target(&a.target), a.args.to_lowercase())) {
                continue;
            }
            if let Some(first) = by_name.get(&name_key(&a.name)) {
                let target = sources::current_target(&a.target);
                let label = format!("Start with {}", Path::new(&target).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| a.name.clone()));
                other_ways.entry(first.clone()).or_default().push(Extra { id: format!("also:{}", a.id), label, target, args: a.args.clone(), kind: "play".into(), ..Default::default() });
                continue;
            }
            by_name.insert(name_key(&a.name), a.id.clone());
            all.push(added_found(a, &scan.programs, &roots));
        }
        // a game installed through another launcher hides the Steam copy that isn't installed (Overwatch on Battle.net)
        let elsewhere: HashSet<String> = all.iter().filter(|f| f.installed && f.source != "steam").map(|f| name_key(&f.name)).collect();
        all.retain(|f| f.source != "steam" || f.installed || !elsewhere.contains(&name_key(&f.name)));

        fill_uninstall(&mut all, &scan.programs, &roots);

        // programs that belong to games: tools found among the shortcuts and the library
        let mut tool_targets: HashMap<String, (String, String, String)> = HashMap::new();
        for c in &scan.candidates {
            tool_targets.entry(file_lower(&c.target)).or_insert((c.name.clone(), c.target.clone(), c.args.clone()));
        }
        for a in &added {
            tool_targets.entry(file_lower(&a.target)).or_insert((a.name.clone(), a.target.clone(), a.args.clone()));
        }

        // a Steam app called "<game> Mod Loader" is another way to start that game, last used when it was last played
        let mut loaders = scan.loaders.clone();
        for f in all.iter().filter(|f| f.installed && f.source == "steam") {
            let Some(base) = f.name.strip_suffix(" Mod Loader").or_else(|| f.name.strip_suffix(" Modloader")) else { continue };
            let Some(app) = f.steam_app else { continue };
            loaders.push(crate::mods::Loader {
                id: format!("loader:{app}"),
                label: format!("Play with {}", f.name),
                target: format!("steam://rungameid/{app}"),
                args: String::new(),
                kind: "play",
                games: vec![crate::mods::Match::Name(base.to_string())],
                used: f.last_played.unwrap_or(0),
            });
        }
        let latest = self.latest.lock().unwrap().clone();

        let mut games: Vec<Game> = Vec::with_capacity(all.len());
        let mut found_map = HashMap::new();
        for mut f in all {
            let mut user = users.get(&f.id).cloned().unwrap_or_default();
            let gachamod = if scan.gachamod && f.installed { sources::gachamod_id(f.exe.as_deref(), f.steam_app).or_else(|| hoyo_gachamod(&f.id)) } else { None };
            // Steam's launch choices first, then the other ways nogames found
            let mut extras: Vec<Extra> = f
                .choices
                .iter()
                .map(|c| Extra { id: format!("launch:{}", c.key), label: c.label(), target: c.exe.clone(), args: c.args.clone(), kind: "launch".into(), tag: c.tag() })
                .collect();
            extras.extend(other_ways.remove(&f.id).unwrap_or_default());
            // Steam's own launch options, from the account that usually starts it
            let steam_args = f
                .steam_app
                .and_then(|id| user.account.iter().chain(f.owners.iter()).filter_map(|a| scan.played.get(a).and_then(|m| m.get(&id))).map(|p| p.args.clone()).find(|a| !a.is_empty()))
                .unwrap_or_default();
            build_ways(&f, &mut extras, &mut user);
            loader_ways(&f, &loaders, gachamod, &mut extras, &mut user);
            if let Some(app) = f.steam_app {
                for (_, exe) in sources::GAME_TOOLS.iter().filter(|(a, _)| *a == app) {
                    if let Some((name, target, args)) = tool_targets.get(*exe) {
                        extras.push(Extra { id: format!("tool:{exe}"), label: format!("Open {name}"), target: target.clone(), args: args.clone(), kind: "tool".into(), ..Default::default() });
                    }
                }
            }
            // an update another launcher's service told of, unless something else is going on with it
            // what nogames is doing with it, until its own launcher reports progress
            let idle = f.status.as_ref().is_none_or(|s| s.state == "update");
            if let Some(job) = crate::updates::job(&f.id).filter(|_| idle) {
                f.status = Some(job);
            } else if f.status.is_none() && f.installed {
                f.status = f.check.as_ref().and_then(|c| c.status(&latest));
            }
            // a status the user chose not to hear about, for as long as it stays that same one
            if f.status.as_ref().is_some_and(|s| !user.status_hidden.is_empty() && user.status_hidden == format!("{}|{}", s.state, s.note.as_deref().unwrap_or(""))) {
                f.status = None;
            }
            let can_play = f.launch.is_some() || gachamod.is_some() || extras.iter().any(|e| e.kind == "play");
            let (actions, uninstall) = actions_of(&f, can_play);
            let size = f.size.or_else(|| f.dir.as_ref().and_then(|d| sizes.get(&d.to_string_lossy().to_lowercase()).map(|(b, _)| *b)));
            let kind = f.kind.clone();
            let last = f.last_played.max(user.tracked_last);
            let playtime = match (f.playtime, user.tracked_minutes) {
                (Some(p), t) if f.source == "steam" => Some(p.max(t)),
                (p, t) => Some(p.unwrap_or(0) + t).filter(|v| *v > 0),
            };
            let g = Game {
                id: f.id.clone(),
                source: f.source.into(),
                kind,
                name: user.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| tidy_name(&f.name)),
                installed: f.installed,
                install_dir: f.dir.as_ref().map(|d| d.to_string_lossy().into_owned()),
                exe: f.exe.as_ref().map(|d| d.to_string_lossy().into_owned()),
                size,
                last_played: last,
                playtime,
                owners: f.owners.clone(),
                detail: f.detail.clone(),
                launcher: f.launcher.clone(),
                gachamod: gachamod.map(str::to_string),
                store_url: f.store_url.clone(),
                status: f.status.clone(),
                actions: actions.into_iter().map(str::to_string).collect(),
                uninstall: uninstall.map(str::to_string),
                steam_app: f.steam_app,
                extras,
                steam_args,
                art_rev: sources::hash(&format!("{:?}{}{}", user.art, user.art_reset, crate::art::ICON_REV)) as u32,
                user,
            };
            found_map.insert(f.id.clone(), f);
            games.push(g);
        }
        games.sort_by(|a, b| sort_key(&a.name).cmp(&sort_key(&b.name)));
        drop(scan);
        *self.found.write().unwrap() = found_map;
        *self.games.write().unwrap() = games;
        let lib = self.library();
        // a dev build keeps a copy of what it found, to check the scanners against this PC
        #[cfg(debug_assertions)]
        let _ = std::fs::write(self.cache_dir.join("library-debug.json"), serde_json::to_vec_pretty(&lib).unwrap_or_default());
        self.emit("library", lib);
    }

    pub fn library(&self) -> Library {
        let scan = self.scan.read().unwrap();
        let games = self.games.read().unwrap().clone();
        let signed = steam::signed_in_as();
        let not_kept = self.store.read(|d| d.steam_not_kept.clone());
        let accounts = scan
            .accounts
            .iter()
            .map(|a| SteamAccount {
                id64: a.id64.clone(),
                account_name: a.account_name.clone(),
                persona: if a.persona.is_empty() { a.account_name.clone() } else { a.persona.clone() },
                remembered: a.remembered,
                saved: match crate::signin::saved(&a.account_name) {
                    "" if not_kept.iter().any(|n| n.eq_ignore_ascii_case(&a.account_name)) => "off",
                    s => s,
                }
                .into(),
                signed_in: signed == Some(a.id32),
                last_login: a.timestamp,
                has_avatar: scan.steam_root.as_ref().and_then(|r| steam::avatar(r, &a.id64)).is_some(),
                games: games.iter().filter(|g| g.owners.contains(&a.id64)).count(),
            })
            .collect();
        let count = |s: &str| games.iter().filter(|g| g.source == s).count();
        let prog = |n: &str| scan.programs.iter().find(|p| p.name.eq_ignore_ascii_case(n));
        let sources = vec![
            SourceInfo { id: "steam".into(), name: "Steam".into(), found: scan.steam_root.is_some(), games: count("steam"), exe: scan.steam_root.as_ref().map(|r| steam::exe(r).to_string_lossy().into()) },
            SourceInfo { id: "epic".into(), name: "Epic Games".into(), found: prog("Epic Games Launcher").is_some(), games: count("epic"), exe: Some("com.epicgames.launcher://library".into()) },
            SourceInfo { id: "hoyoplay".into(), name: "HoYoPlay".into(), found: prog("HoYoPlay").is_some(), games: count("hoyoplay"), exe: prog("HoYoPlay").and_then(|p| p.dir.as_ref()).map(|d| d.join("launcher.exe").to_string_lossy().into()) },
            SourceInfo { id: "gryphline".into(), name: "GRYPHLINK".into(), found: prog("GRYPHLINK").is_some(), games: count("gryphline"), exe: prog("GRYPHLINK").and_then(|p| p.dir.as_ref()).map(|d| d.join("Launcher.exe").to_string_lossy().into()) },
            SourceInfo { id: "riot".into(), name: "Riot Client".into(), found: count("riot") > 0, games: count("riot"), exe: None },
            SourceInfo { id: "battlenet".into(), name: "Battle.net".into(), found: prog("Battle.net").is_some(), games: count("battlenet"), exe: prog("Battle.net").and_then(|p| p.icon.as_ref()).map(|d| d.to_string_lossy().into()) },
            SourceInfo { id: "ubisoft".into(), name: "Ubisoft Connect".into(), found: prog("Ubisoft Connect").is_some(), games: count("ubisoft"), exe: Some("uplay://".into()) },
            SourceInfo { id: "gog".into(), name: "GOG".into(), found: count("gog") > 0, games: count("gog"), exe: None },
            SourceInfo { id: "modrinth".into(), name: "Modrinth App".into(), found: prog("Modrinth App").is_some(), games: count("modrinth"), exe: prog("Modrinth App").and_then(|p| p.dir.as_ref()).map(|d| d.join("Modrinth App.exe").to_string_lossy().into()) },
            SourceInfo { id: "gachamod".into(), name: "gachamod".into(), found: scan.gachamod, games: games.iter().filter(|g| g.gachamod.is_some()).count(), exe: Some("gachamod://".into()) },
        ];
        let collections = self.store.read(|d| {
            let mut c = d.collections.clone();
            for g in d.games.values() {
                for n in &g.collections {
                    if !c.contains(n) {
                        c.push(n.clone());
                    }
                }
            }
            c
        });
        Library { games, accounts, sources, collections }
    }

    pub fn candidates(&self) -> Vec<Candidate> {
        let added = self.store.read(|d| d.added.iter().map(|a| a.id.clone()).collect::<Vec<_>>());
        self.scan.read().unwrap().candidates.iter().filter(|c| !added.contains(&c.id)).cloned().collect()
    }

    pub fn set_running(&self, id: &str, on: bool) {
        {
            let mut r = self.running.lock().unwrap();
            if on {
                r.entry(id.to_string()).or_insert_with(now);
            } else {
                r.remove(id);
            }
        }
        self.emit("running", self.running_list());
    }
}

fn steam_found(appid: u32, name: String, kind: &str, info: Option<&AppInfo>) -> Found {
    let mut f = Found::new(format!("steam:{appid}"), "steam", name);
    f.detail = info.and_then(|i| i.developer.clone()).filter(|d| !d.is_empty());
    f.kind = if kind == "application" { "app".into() } else { "game".into() };
    f.launch = Some(Launch::Steam(appid));
    f.open_in = Some(Launch::Shell { target: format!("steam://nav/games/details/{appid}"), args: String::new(), dir: None });
    f.store_url = Some(format!("https://store.steampowered.com/app/{appid}"));
    f.steam_app = Some(appid);
    f.launcher = Some("Steam".into());
    f
}

/// A game added to Steam as a non-Steam game, with its art from the account's grid folder.
fn steam_shortcut(root: &Path, id32: u32, sc: &steam::Shortcut, progs: &[Program], roots: &[String]) -> Found {
    let id = format!("steamsc:{}", sources::hash(&sc.exe.to_lowercase()) & 0xffff_ffff);
    let mut f = Found::new(id, "steamshortcut", sc.name.clone());
    let exe = PathBuf::from(&sc.exe);
    let start_in = Some(PathBuf::from(&sc.dir)).filter(|d| !d.as_os_str().is_empty());
    f.exe = (exe.is_file() && exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).then(|| exe.clone());
    // a program that's gone (a game deleted by hand) isn't installed; a link or a command still runs
    f.installed = !exe.is_absolute() || exe.exists();
    let own = |d: &PathBuf| d.is_dir() && !sources::is_container(d, roots);
    f.dir = if exe.is_absolute() && exe.exists() { sources::game_root(&exe, start_in.as_deref(), &sc.name, progs, roots) } else { None };
    f.dir = f.dir.take().or_else(|| start_in.clone().filter(own));
    f.launch = Some(Launch::Shell { target: sc.exe.clone(), args: sc.args.clone(), dir: start_in });
    f.last_played = sc.last_played;
    f.launcher = Some("Steam".into());
    for (kind, suffix) in [("cover", "p"), ("hero", "_hero"), ("logo", "_logo"), ("header", "")] {
        for ext in ["png", "jpg"] {
            let p = root.join("userdata").join(id32.to_string()).join("config").join("grid").join(format!("{}{suffix}.{ext}", sc.appid));
            if p.exists() {
                f.art.insert(kind.into(), p);
            }
        }
    }
    if !sc.icon.is_empty() && Path::new(&sc.icon).exists() {
        f.art.insert("icon".into(), PathBuf::from(&sc.icon));
    }
    f
}

fn added_found(a: &Added, progs: &[Program], roots: &[String]) -> Found {
    let mut f = Found::new(a.id.clone(), if a.id.starts_with("manual:") { "manual" } else { "shortcut" }, a.name.clone());
    f.kind = if a.kind.is_empty() { "game".into() } else { a.kind.clone() };
    let current = sources::current_target(&a.target);
    let target = PathBuf::from(&current);
    let is_file = target.is_absolute();
    f.installed = !is_file || target.exists();
    if target.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && target.exists() {
        f.exe = Some(target.clone());
    }
    // where it starts: the shortcut's folder, else the program's own (an update can replace the shortcut's folder)
    let parent = is_file.then(|| target.parent().map(Path::to_path_buf)).flatten();
    let start_in = Some(PathBuf::from(&a.dir)).filter(|d| !a.dir.is_empty() && d.is_dir()).or(parent).filter(|d| d.is_dir());
    // the game's own folder, which can be above the program's (bin\x64) or the shortcut's
    f.dir = if is_file && target.exists() { sources::game_root(&target, start_in.as_deref(), &a.name, progs, roots) } else { start_in.clone() };
    f.launch = Some(Launch::Shell { target: current, args: a.args.clone(), dir: start_in });
    if !a.icon.is_empty() {
        let (path, _) = a.icon.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).unwrap_or((&a.icon, ""));
        let p = PathBuf::from(path);
        if p.exists() {
            f.art.insert("icon".into(), p);
        }
    }
    f
}

/// A game whose folder holds several builds (a PC one and a VR one) gets each as a way to play, and asks which on
/// Play until the user picks one, as Steam does for its launch choices. The programs beside them (the game's own
/// settings program or sub-launcher) open from its menu. Steam games have Steam's own list, so they're left alone.
fn build_ways(f: &Found, extras: &mut Vec<Extra>, user: &mut crate::model::GameUser) {
    let (Some(dir), Some(exe)) = (f.dir.as_ref().filter(|_| f.installed && f.source != "steam"), f.exe.as_ref()) else { return };
    let builds = sources::unity_builds(dir);
    if builds.len() < 2 {
        return;
    }
    let names = sources::build_names(&builds);
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    // only when the game's own program is one of them: a launcher that starts something else isn't a build
    if !builds.iter().any(|b| same(b, exe)) {
        return;
    }
    for (b, (label, tag)) in builds.iter().zip(names) {
        let id = format!("build:{}", b.file_stem().unwrap_or_default().to_string_lossy().to_lowercase());
        // "self" names the way the game's own shortcut starts it; the others are more ways to play
        let kind = if same(b, exe) { "self" } else { "play" };
        extras.push(Extra { id, label, target: b.to_string_lossy().into(), args: String::new(), kind: kind.into(), tag });
    }
    for p in sources::side_programs(dir, &builds) {
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        extras.push(Extra { id: format!("tool:{}", name.to_lowercase()), label: format!("Open {name}"), target: p.to_string_lossy().into(), args: String::new(), kind: "tool".into(), ..Default::default() });
    }
    if !user.play_picked && user.play_default.is_empty() {
        user.play_default = "ask".into();
    }
}

/// The mod managers that manage a game become ways to play it, or programs to open for it. Until the user picks how
/// Play starts it, the one used last does.
fn loader_ways(f: &Found, loaders: &[crate::mods::Loader], gachamod: Option<&str>, extras: &mut Vec<Extra>, user: &mut crate::model::GameUser) {
    if !f.installed {
        return;
    }
    let managing: Vec<&crate::mods::Loader> = loaders.iter().filter(|l| l.manages(f.dir.as_deref(), f.steam_app, &f.name, gachamod) && (l.id != "mods" || gachamod.is_some())).collect();
    // a manager that can start the game is a way to play it (gachamod's way comes from the game itself)
    for l in managing.iter().filter(|l| l.id != "mods" && l.kind == "play") {
        if !extras.iter().any(|e| e.id == l.id) {
            extras.push(Extra { id: l.id.clone(), label: l.label.clone(), target: l.target.clone(), args: l.args.clone(), kind: l.kind.into(), tag: l.tag().into() });
        }
    }
    if !user.play_picked && user.play_default.is_empty() {
        if let Some(l) = crate::mods::default_way(managing.iter().copied()) {
            user.play_default = l.id.clone();
        }
    }
    // Every manager that has this game, each to open by itself ("manager"). The first is the one the game's menu
    // shows: the one the user picked there, else the one Play starts it through, else the one used last.
    let mut managers: Vec<&crate::mods::Loader> = managing.iter().copied().filter(|l| l.name().is_some()).collect();
    managers.sort_by_key(|l| (l.id != user.manager, l.id != user.play_default, std::cmp::Reverse(l.used)));
    for l in managers {
        let (target, args) = l.opens();
        extras.push(Extra { id: format!("mgr:{}", l.id), label: l.name().unwrap_or_default().into(), target, args, kind: "manager".into(), ..Default::default() });
    }
}

/// What the window offers for a game, each only where it works, and what its uninstall does.
fn actions_of(f: &Found, can_play: bool) -> (Vec<&'static str>, Option<&'static str>) {
    let mut actions: Vec<&'static str> = Vec::new();
    if f.installed && can_play {
        actions.push("play");
    } else if !f.installed && (f.source == "steam" || f.source == "epic") {
        // an Epic game that isn't installed only shows while legendary is signed in, which installs it
        actions.push("install");
    }
    if f.open_in.is_some() {
        actions.push("launcher");
    }
    if f.dir.as_ref().is_some_and(|d| d.exists()) || f.exe.is_some() {
        actions.push("folder");
    }
    if f.source == "steam" {
        actions.extend(["store", "community"]);
        if f.installed {
            actions.extend(["verify", "achievements"]);
        }
    } else if f.store_url.is_some() {
        actions.push("store");
    }
    let uninstall = match &f.uninstall {
        // the launcher removes it, so there has to be one to open
        Some(Uninstall::Launcher) if f.open_in.is_none() => None,
        Some(u) => Some(u.kind()),
        None => None,
    };
    if uninstall.is_some() {
        actions.push("uninstall");
    }
    // nogames runs its update itself, with no launcher window
    if f.source == "steam" || crate::updates::can_update(f.check.as_ref()) {
        actions.push("update");
    }
    if f.installed && f.launch.is_some() {
        actions.push("shortcut");
    }
    if f.id.starts_with("lnk:") || f.id.starts_with("manual:") {
        actions.push("remove");
    }
    (actions, uninstall)
}

/// Games whose launcher has no uninstall get the uninstaller Windows lists for their folder, else their own folder.
fn fill_uninstall(all: &mut [Found], progs: &[Program], roots: &[String]) {
    let dirs: Vec<PathBuf> = all.iter().filter_map(|f| f.dir.clone()).collect();
    for f in all.iter_mut().filter(|f| f.uninstall.is_none() && f.source != "steam" && f.source != "epic") {
        let Some(dir) = f.dir.clone().filter(|d| d.is_dir()) else { continue };
        f.uninstall = match sources::uninstall_entry(Some(&dir), &f.name, progs, roots) {
            Some(p) => sources::split_command(if p.uninstall.is_empty() { &p.quiet } else { &p.uninstall }).map(|(target, args)| Uninstall::Run { target, args }),
            // only a folder that is the game's alone goes to the Recycle Bin: not a shared one, not one with another
            // game in it (a launcher's), and not one inside Windows
            None if f.installed
                && !sources::is_container(&dir, roots)
                && !dirs.iter().any(|d| sources::within(d, &dir) && sources::dir_key(d) != sources::dir_key(&dir))
                && !sources::dir_key(&dir).contains(r"\windows\") =>
            {
                Some(Uninstall::Recycle(dir))
            }
            None => Some(Uninstall::Folder(dir)),
        };
    }
}

fn hoyo_gachamod(id: &str) -> Option<&'static str> {
    let biz = id.strip_prefix("hoyo:")?;
    Some(match biz.split('_').next()? {
        "hk4e" => "gi",
        "hkrpg" => "hsr",
        "nap" => "zzz",
        "bh3" => "hi3",
        "hyg" => "pp",
        _ => return None,
    })
}

fn file_lower(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Names without trademark signs and doubled spaces.
pub fn tidy_name(n: &str) -> String {
    let s: String = n.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name with only its letters and digits, in lower case: "Call of Duty: Modern Warfare 4" and
/// "Call of Duty - Modern Warfare 4" give the same key.
pub fn name_key(n: &str) -> String {
    n.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn sort_key(n: &str) -> String {
    let l = n.to_lowercase();
    l.strip_prefix("the ").map(str::to_string).unwrap_or(l)
}

// ── Steam web API: owned games, for games an account owns but never installed or played here ──

fn owned_path(cache: &Path, id64: &str) -> PathBuf {
    cache.join(format!("owned-{id64}.json"))
}

fn read_owned_cache(cache: &Path, id64: &str) -> Option<Vec<(u32, String, u64)>> {
    serde_json::from_str(&std::fs::read_to_string(owned_path(cache, id64)).ok()?).ok()
}

/// Fetches every account's owned games with the user's Steam web API key. Returns how many accounts answered.
pub async fn fetch_owned(cache: &Path, key: &str, ids: &[String]) -> Result<usize, String> {
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let mut ok = 0;
    let mut last_err = String::new();
    for id in ids {
        let url = format!("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key={key}&steamid={id}&include_appinfo=1&include_played_free_games=1");
        let res = client.get(&url).send().await;
        let json: serde_json::Value = match res {
            Ok(r) if r.status().is_success() => r.json().await.map_err(|e| e.to_string())?,
            Ok(r) => {
                last_err = if r.status().as_u16() == 403 || r.status().as_u16() == 401 { "Steam refused the key. Check it at steamcommunity.com/dev/apikey.".into() } else { format!("Steam answered {}", r.status()) };
                continue;
            }
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        let Some(games) = json.pointer("/response/games").and_then(|g| g.as_array()) else {
            // an account whose game details are private answers with an empty response
            continue;
        };
        let list: Vec<(u32, String, u64)> = games
            .iter()
            .filter_map(|g| Some((g.get("appid")?.as_u64()? as u32, g.get("name")?.as_str()?.to_string(), g.get("playtime_forever").and_then(|v| v.as_u64()).unwrap_or(0))))
            .collect();
        let _ = std::fs::create_dir_all(cache);
        let _ = std::fs::write(owned_path(cache, id), serde_json::to_string(&list).unwrap_or_default());
        ok += 1;
    }
    if ok == 0 && !last_err.is_empty() {
        return Err(last_err);
    }
    Ok(ok)
}
