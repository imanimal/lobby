//! Steam sign-ins nogames keeps, and switching Steam between accounts with them.
//!
//! Steam keeps each remembered account's sign-in token in %LOCALAPPDATA%\Steam\local.vdf, under ConnectCache. The key
//! is the CRC-32 of the lowercased account name in hex with "1" after it; the value is the token encrypted for this
//! Windows user (DPAPI, with the account name as entropy). When Steam forgets an account it drops that entry.
//!
//! nogames copies every token Steam writes there into Windows Credential Manager ("nogames/steam/<account>/token")
//! and puts it back before a switch when Steam dropped it. A password the user saves goes there too
//! ("nogames/steam/<account>"): with it, nogames asks Steam's sign-in service for a new token (steam_auth.rs) when
//! there's no working one left, for example after the account signed out.

use crate::library::App;
use crate::steam::{self, Account};
use crate::steam_auth;
use crate::vdf::{self, Vdf};
use crate::win::{self, Event};
use base64::Engine;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const VAULT: &str = "nogames/steam/";
pub const PASSWORD: &str = "";
pub const TOKEN: &str = "token";
/// This PC's Steam Guard approval, so an emailed code isn't needed again.
pub const GUARD: &str = "guard";
const CACHE: [&str; 5] = ["MachineUserConfigStore", "Software", "Valve", "Steam", "ConnectCache"];

// ── Steam's own saved sign-ins ──

pub fn local_vdf() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Steam").join("local.vdf"))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn cache_key(name: &str) -> String {
    format!("{:x}1", crc32(name.to_lowercase().as_bytes()))
}

/// Steam's ConnectCache: key to encrypted token, in hex.
fn read_cache() -> HashMap<String, String> {
    let Some(v) = local_vdf().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| vdf::parse(&t)) else { return HashMap::new() };
    let Some(c) = v.path(&CACHE) else { return HashMap::new() };
    c.entries().iter().filter_map(|(k, v)| v.as_str().filter(|s| !s.is_empty()).map(|s| (k.to_lowercase(), s.to_string()))).collect()
}

/// The accounts (lowercased names) Steam can sign in to now without asking for a password.
pub fn steam_keeps(names: &[&str]) -> HashSet<String> {
    let cache = read_cache();
    names.iter().map(|n| n.to_lowercase()).filter(|n| cache.contains_key(&cache_key(n))).collect()
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The token Steam keeps for `name` now.
fn steam_token(name: &str) -> Option<String> {
    let hex = read_cache().remove(&cache_key(name))?;
    let plain = win::unprotect(&from_hex(&hex)?, name.to_lowercase().as_bytes())?;
    String::from_utf8(plain).ok()
}

/// Makes `token` Steam's saved sign-in for `name`, keeping the file's other entries. Steam must be closed (it writes
/// this file as it closes).
fn give_steam(name: &str, token: &str) -> Result<(), String> {
    let name = name.to_lowercase();
    let path = local_vdf().ok_or("Couldn't find Steam's local.vdf.")?;
    let sealed = win::protect(token.as_bytes(), name.as_bytes(), "BObfuscateBuffer").ok_or("Windows couldn't encrypt the sign-in for Steam.")?;
    let mut v = match std::fs::read_to_string(&path) {
        Ok(t) => vdf::parse(&t).ok_or("Steam's local.vdf is damaged, so nogames left it alone.")?,
        Err(_) => Vdf::Map(Vec::new()),
    };
    let mut node = &mut v;
    for k in CACHE {
        if node.get(k).is_none() {
            if let Vdf::Map(m) = node {
                m.push((k.to_string(), Vdf::Map(Vec::new())));
            }
        }
        node = node.get_mut(k).ok_or("Steam's local.vdf has an odd layout, so nogames left it alone.")?;
    }
    node.set(&cache_key(&name), &to_hex(&sealed));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("vdf.nogames");
    std::fs::write(&tmp, vdf::write(&v)).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("Couldn't write Steam's local.vdf: {e}"))
}

/// When a token stops working (its "exp", in seconds).
fn expires(token: &str) -> Option<i64> {
    let part = token.split('.').nth(1)?;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok()?;
    serde_json::from_slice::<serde_json::Value>(&raw).ok()?.get("exp")?.as_i64()
}

fn usable(token: &str) -> bool {
    expires(token).is_some_and(|e| e > crate::model::now() + 300)
}

// ── what nogames keeps, in Windows Credential Manager ──

fn target(name: &str, what: &str) -> String {
    let name = name.to_lowercase();
    if what.is_empty() {
        format!("{VAULT}{name}")
    } else {
        format!("{VAULT}{name}/{what}")
    }
}

/// The names of nogames' saved credentials, read once and again after each change.
static LISTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn listed() -> HashSet<String> {
    let mut l = LISTED.lock().unwrap();
    l.get_or_insert_with(|| win::cred_list(&format!("{VAULT}*")).into_iter().map(|t| t.to_lowercase()).collect()).clone()
}

pub fn vault_get(name: &str, what: &str) -> Option<String> {
    win::cred_read(&target(name, what)).and_then(|b| String::from_utf8(b).ok()).filter(|s| !s.is_empty())
}

pub fn vault_put(name: &str, what: &str, secret: &str) -> Result<(), String> {
    let r = win::cred_write(&target(name, what), &name.to_lowercase(), secret.as_bytes());
    *LISTED.lock().unwrap() = None;
    r
}

fn vault_drop(name: &str, what: &str) {
    win::cred_delete(&target(name, what));
    *LISTED.lock().unwrap() = None;
}

/// What nogames keeps for an account: "password" (and maybe a sign-in), "sign-in", or "".
pub fn saved(name: &str) -> &'static str {
    let l = listed();
    if l.contains(&target(name, PASSWORD)) {
        "password"
    } else if l.contains(&target(name, TOKEN)) {
        "sign-in"
    } else {
        ""
    }
}

/// Whether Steam can sign in to it without a password: its own saved sign-in, or one nogames keeps.
pub fn ready(a: &Account) -> bool {
    a.remembered || !saved(&a.account_name).is_empty()
}

/// The user took this account's sign-in out of nogames: don't copy Steam's again until they save its password.
fn kept(app: &App, name: &str) -> bool {
    !app.store.read(|d| d.steam_not_kept.iter().any(|n| n.eq_ignore_ascii_case(name)))
}

/// Copies the sign-ins Steam saved into Credential Manager. True when one changed.
pub fn capture(app: &App) -> bool {
    let accounts = app.scan.read().unwrap().accounts.clone();
    let cache = read_cache();
    let mut changed = false;
    for a in &accounts {
        let name = a.account_name.to_lowercase();
        if name.is_empty() || !kept(app, &name) {
            continue;
        }
        let Some(hex) = cache.get(&cache_key(&name)) else { continue };
        let Some(token) = from_hex(hex).and_then(|b| win::unprotect(&b, name.as_bytes())).and_then(|p| String::from_utf8(p).ok()) else { continue };
        if usable(&token) && vault_get(&name, TOKEN).as_deref() != Some(token.as_str()) {
            changed |= vault_put(&name, TOKEN, &token).is_ok();
        }
    }
    changed
}

/// Steam wrote local.vdf: keep its new sign-ins, and show which accounts it can sign in to now.
pub fn steam_wrote(app: &App) {
    capture(app);
    let root = app.scan.read().unwrap().steam_root.clone();
    if let Some(root) = root {
        let accounts = steam::accounts(&root);
        app.scan.write().unwrap().accounts = accounts;
    }
    app.assemble();
}

// ── one sign-in job at a time ──

static RUN: Mutex<()> = Mutex::new(());
static STOP: Mutex<Option<Arc<Event>>> = Mutex::new(None);

/// Starts a sign-in job: the one running stops (its waits end at once) and this one takes its place.
fn begin_job() -> (MutexGuard<'static, ()>, Arc<Event>) {
    stop();
    let guard = RUN.lock().unwrap_or_else(|e| e.into_inner());
    let ev = Arc::new(Event::new(true));
    *STOP.lock().unwrap() = Some(ev.clone());
    (guard, ev)
}

/// Stops the switch or sign-in that's running, if any.
pub fn stop() {
    if let Some(s) = STOP.lock().unwrap().as_ref() {
        s.set();
    }
}

// ── switching ──

/// Tells Steam to sign in to `acct` when it next starts, and gives it a sign-in: `fresh` when there is one, else
/// Steam's own while it works, else the one nogames kept. Steam must be closed. Returns the token Steam will use.
fn hand_over(app: &App, root: &Path, acct: &Account, fresh: Option<&str>) -> Result<Option<String>, String> {
    let name = acct.account_name.to_lowercase();
    steam::sign_in_next(root, acct)?;
    if let Some(t) = fresh {
        give_steam(&name, t)?;
        return Ok(Some(t.to_string()));
    }
    if let Some(t) = steam_token(&name).filter(|t| usable(t)) {
        return Ok(Some(t));
    }
    if let Some(t) = kept(app, &name).then(|| vault_get(&name, TOKEN)).flatten().filter(|t| usable(t)) {
        give_steam(&name, &t)?;
        return Ok(Some(t));
    }
    Ok(None)
}

/// For updates: Steam is closed and starts again signed in to `acct`.
pub fn prepare(app: &App, root: &Path, acct: &Account) -> Result<(), String> {
    hand_over(app, root, acct, None).map(|_| ())
}

/// Signs Steam in to `acct`, the fastest way there is: Steam closes while nogames gets a sign-in ready (Steam's own,
/// the one nogames kept, or a new one from the saved password), then starts with it. `then` goes on Steam's command
/// line (a game to start, a steam:// link), so Steam does it as soon as it's signed in. Ok(false) when the user stopped
/// it or closed Steam first; a game handed to Steam doesn't stay waiting in it then.
pub fn switch(app: &App, root: &Path, acct: &Account, then: &[String]) -> Result<bool, String> {
    let (_job, stop) = begin_job();
    let name = acct.account_name.to_lowercase();
    if name.is_empty() {
        return Err("Steam has no saved sign-in for that account.".into());
    }
    if steam::signed_in_as() == Some(acct.id32) {
        if !then.is_empty() {
            std::process::Command::new(steam::exe(root)).args(then).spawn().map_err(|e| e.to_string())?;
        }
        return Ok(true);
    }
    if steam::running_app() != 0 {
        return Err("A Steam game is running. Close it first, since switching accounts restarts Steam.".into());
    }
    let password = kept(app, &name).then(|| vault_get(&name, PASSWORD)).flatten();
    let has_token = steam_token(&name).is_some_and(|t| usable(&t)) || (kept(app, &name) && vault_get(&name, TOKEN).is_some_and(|t| usable(&t)));
    // nothing to sign in with but the password: get a new sign-in from Steam while Steam closes
    let halt: &Event = &stop;
    let fresh = std::thread::scope(|s| {
        let job = password.as_deref().filter(|_| !has_token).map(|pw| s.spawn(move || steam_auth::new_token(app, acct, pw, halt, || {})));
        steam::close(root);
        job.map(|j| j.join().unwrap_or_else(|_| Err("The sign-in stopped.".into())))
    });
    if stop.is_set() {
        return Ok(false);
    }
    let fresh = match fresh {
        Some(Ok(t)) => t,
        Some(Err(e)) => {
            app.emit("notice", e);
            None
        }
        None => None,
    };
    let mut tried_password = fresh.is_some();
    if let Some(t) = &fresh {
        let _ = vault_put(&name, TOKEN, t);
    }
    // Steam wrote its newest sign-ins as it closed
    capture(app);
    let mut given = hand_over(app, root, acct, fresh.as_deref())?;
    let stopped = || -> Result<bool, String> {
        // a game handed to Steam would still start once someone signs in there
        if !then.is_empty() && steam::signed_in_as() != Some(acct.id32) {
            steam::close(root);
        }
        Ok(false)
    };
    let mut proc = steam::start(root, then)?;
    let mut watch_box = true;
    loop {
        match steam::wait_sign_in(root, Some(acct.id32), proc.take(), Some(&stop), watch_box, Duration::from_secs(600)) {
            steam::Wait::Signed => return Ok(true),
            steam::Wait::Closed => return Ok(false),
            steam::Wait::Stopped => return stopped(),
            steam::Wait::TimedOut => return Err(format!("Steam has been trying to sign in as {} for ten minutes. Its window may be asking for a password or a Steam Guard code: answer it there, then try again.", acct.persona)),
            steam::Wait::Password(why) => {
                // Steam turned down the sign-in it had. One that stopped working is no use kept, unless Steam only
                // couldn't reach its servers.
                let offline = ["connect", "network", "timeout", "offline", "unavailable"].iter().any(|w| why.to_lowercase().contains(w));
                if !offline && given.is_some() && vault_get(&name, TOKEN) == given {
                    vault_drop(&name, TOKEN);
                }
                if let Some(pw) = password.as_deref().filter(|_| !tried_password && !offline) {
                    tried_password = true;
                    match steam_auth::new_token(app, acct, pw, &stop, || {}) {
                        Ok(Some(t)) => {
                            let _ = vault_put(&name, TOKEN, &t);
                            steam::close(root);
                            if stop.is_set() {
                                return Ok(false);
                            }
                            given = hand_over(app, root, acct, Some(&t))?;
                            proc = steam::start(root, then)?;
                            continue;
                        }
                        Ok(None) => return stopped(),
                        Err(e) => app.emit("notice", e),
                    }
                }
                // nothing left to try: Steam's sign-in box is up, so wait for the user there (or for them to close it)
                watch_box = false;
            }
        }
    }
}

/// Checks a password with Steam, saves it, and keeps the sign-in Steam gives for it. Says what it did.
pub fn save_password(app: &App, acct: &Account, password: &str) -> Result<String, String> {
    if password.is_empty() {
        return Err("Type the password first.".into());
    }
    let (_job, stop) = begin_job();
    let name = acct.account_name.to_lowercase();
    let mut saved = Ok(());
    let token = steam_auth::new_token(app, acct, password, &stop, || {
        saved = vault_put(&name, PASSWORD, password);
        app.store.edit(|d| d.steam_not_kept.retain(|n| !n.eq_ignore_ascii_case(&name)));
    })?;
    saved?;
    let who = &acct.persona;
    match token {
        Some(t) => {
            vault_put(&name, TOKEN, &t)?;
            Ok(format!("nogames saved the password for {who}."))
        }
        None => Ok(format!("nogames saved the password for {who}. Steam Guard asks again the next time nogames signs in with it.")),
    }
}

/// Takes everything nogames keeps for an account out of Credential Manager, and stops copying Steam's.
pub fn forget(app: &App, acct: &Account) {
    let name = acct.account_name.to_lowercase();
    for what in [PASSWORD, TOKEN, GUARD] {
        vault_drop(&name, what);
    }
    app.store.edit(|d| {
        if !d.steam_not_kept.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            d.steam_not_kept.push(name.clone());
        }
    });
}

/// Starts copying Steam's sign-in for an account again.
pub fn keep(app: &App, acct: &Account) {
    let name = acct.account_name.to_lowercase();
    app.store.edit(|d| d.steam_not_kept.retain(|n| !n.eq_ignore_ascii_case(&name)));
    capture(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(cache_key("ABC"), format!("{:x}1", crc32(b"abc")));
        assert_eq!(from_hex(&to_hex(&[0, 15, 255])), Some(vec![0, 15, 255]));
        // a JWT whose payload is {"exp":4102444800}
        let t = format!("x.{}.y", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"exp":4102444800}"#));
        assert_eq!(expires(&t), Some(4_102_444_800));
        assert!(usable(&t));
    }
}
