//! Updates a Modrinth App instance that came from a modpack to the pack's newest version, with the app closed. It
//! does what the app's own update does (`InstallPackToExistingInstance` in the app's open-source library):
//!
//! 1. Takes off the old version: every mod, resource pack, shader pack, and data pack whose Modrinth project is in the
//!    old pack (the owner's newer copy of a pack mod goes too), every file the old index lists, and every old
//!    override except options.txt.
//! 2. Puts on the new version: each file the index lists (checked against its sha1 and sha512), then `overrides` and
//!    `client-overrides` on top. A project the owner had turned off stays off.
//! 3. Points the instance at the new version in `app.db`, with the pack's game and loader versions, and records the
//!    pack's files the way the app does (the `modpack_files` cache), so the app can tell pack content from the
//!    owner's.
//!
//! Everything is downloaded and checked before a file in the instance changes. Files the owner added stay, as they do
//! in the app. Two differ from the app: an options.txt or servers.dat the owner already has is kept rather than
//! replaced by the pack's, since the app's settings sync isn't there to merge them back, and the instance's icon is
//! left alone.
//!
//! When the game or loader version changes, the instance is left "not installed", the app's own state for an instance
//! that needs Minecraft installed. The app shows Repair on it, which installs the game, the loader, and Java.
//!
//! An instance whose files the app keeps in its content store (one it installed or updated itself since 0.24) is
//! refused: those files are tracked row by row in the database and only the app changes them.

use crate::model::Status;
use crate::updates::Check;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const API: &str = "https://api.modrinth.com/v2";
/// The folders the app treats as content, each file a project on Modrinth.
const CONTENT: [&str; 4] = ["mods", "resourcepacks", "shaderpacks", "datapacks"];
/// Kept when the owner has one: the app merges these through its settings sync, which nogames doesn't have.
const KEEP: [&str; 2] = ["options.txt", "servers.dat"];

type Tell<'a> = &'a (dyn Fn(Status) + Send + Sync);

/// Updates one game with no launcher window. Blocks until it has finished or failed. `tell` gets each change.
pub fn update(check: &Check, dir: Option<&Path>, tell: Tell) -> Result<(), String> {
    let Check::Modrinth { project, have, channel, instance, .. } = check else { return Err("This isn't a Modrinth App instance.".into()) };
    let dir = dir.ok_or("nogames doesn't know where this instance is.")?;
    let db = dir.parent().and_then(Path::parent).map(|d| d.join("app.db")).ok_or("nogames doesn't know where the Modrinth App keeps its data.")?;
    app_closed()?;
    let inst = read_instance(&db, instance)?;
    if inst.link != "modrinth_modpack" || inst.project != *project {
        return Err("This instance doesn't follow a modpack on Modrinth.".into());
    }
    if inst.version != *have {
        return Err("The Modrinth App changed this instance since nogames last looked. Try again.".into());
    }
    if inst.stage == "not_installed" {
        return Err("Minecraft isn't installed for this instance. Choose Repair on it in the Modrinth App.".into());
    }
    if inst.stage != "installed" {
        return Err("The Modrinth App hasn't finished installing this instance. Open it there first.".into());
    }
    if inst.stored {
        return Err("The Modrinth App keeps this instance's files in its own store, so update it in the Modrinth App.".into());
    }
    game_closed(&db, instance, dir)?;

    let mut got = HashMap::new();
    tauri::async_runtime::block_on(crate::updates::fetch(check, &mut got)).ok_or("Modrinth didn't answer. Try again later.")?;
    let newest = got.get(&format!("modrinth:{project}:{channel}")).and_then(|v| v.split_once('|')).map(|(id, _)| id.to_string()).ok_or("Modrinth didn't say which version is newest.")?;
    if newest == *have {
        return Ok(());
    }
    let old = Pack::get(have).map_err(|e| format!("Couldn't read the installed pack version. {e}"))?;
    let new = Pack::get(&newest)?;

    // which Modrinth project each file is, for the owner's files and both packs'
    let mine = scan(dir)?;
    let mut hashes: Vec<&str> = mine.iter().map(|f| f.1.as_str()).collect();
    hashes.extend(old.files.iter().chain(&new.files).map(|f| f.sha1.as_str()));
    let projects = projects_by_sha1(&hashes)?;
    let old_projects: HashSet<&str> = old.files.iter().filter_map(|f| projects.get(&f.sha1)).map(String::as_str).collect();
    let disabled: HashSet<&str> = mine.iter().filter(|f| f.0.ends_with(".disabled")).filter_map(|f| projects.get(&f.1)).map(String::as_str).collect();

    let stage = Staging::new(instance)?;
    let staged = download(&new, &mine, dir, &stage, tell)?;

    // nothing in the instance has changed up to here
    tell(Status { state: "installing".into(), part: Some(0.0), ..Default::default() });
    app_closed()?;
    game_closed(&db, instance, dir)?;
    set_stage(&db, instance, "pack_installing")?;
    let put = || -> Result<(), String> {
        for (rel, sha1) in &mine {
            if projects.get(sha1).is_some_and(|p| old_projects.contains(p.as_str())) {
                remove(&dir.join(rel))?;
            }
        }
        for f in &old.files {
            remove(&dir.join(&f.path))?;
        }
        for o in old.overrides.iter().filter(|o| o.rel != "options.txt") {
            remove(&dir.join(&o.rel))?;
        }
        tell(Status { state: "installing".into(), part: Some(0.3), ..Default::default() });
        for (f, from) in &staged {
            let to = dir.join(&f.path);
            make_parent(&to)?;
            std::fs::copy(from, &to).map_err(|e| format!("Couldn't write {}. {e}", f.path))?;
            if projects.get(&f.sha1).is_some_and(|p| disabled.contains(p.as_str())) {
                let off = PathBuf::from(format!("{}.disabled", to.display()));
                remove(&off)?;
                std::fs::rename(&to, &off).map_err(|e| format!("Couldn't turn off {}. {e}", f.path))?;
            }
        }
        tell(Status { state: "installing".into(), part: Some(0.7), ..Default::default() });
        new.extract_overrides(dir)
    };
    put().map_err(|e| format!("{e} The instance is half updated: open the Modrinth App and choose Repair on it."))?;
    finish(&db, &inst, &newest, &new).map_err(|e| format!("{e} Open the Modrinth App and choose Repair on the instance."))?;
    tell(Status { state: "installing".into(), part: Some(1.0), ..Default::default() });
    Ok(())
}

// ── the app and the game ──

fn app_closed() -> Result<(), String> {
    match crate::win::running("Modrinth App.exe") {
        Some(_) => Err("The Modrinth App is open. Close it and try again.".into()),
        None => Ok(()),
    }
}

/// The app records each game it starts (pid and program) in `processes`, and a running game holds its log open.
fn game_closed(db: &Path, instance: &str, dir: &Path) -> Result<(), String> {
    let conn = open(db)?;
    let mut q = conn.prepare("SELECT pid, executable FROM processes WHERE instance_id = ?1").map_err(db_err)?;
    let rows: Vec<(u32, String)> = q.query_map([instance], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?.flatten().collect();
    let running = rows.iter().any(|(pid, exe)| crate::win::process_path(*pid).is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(exe)));
    if running || log_held(&dir.join(r"logs\latest.log")) {
        return Err("The game is running in this instance. Close it and try again.".into());
    }
    Ok(())
}

fn log_held(log: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARING_VIOLATION: i32 = 32;
    match std::fs::OpenOptions::new().read(true).share_mode(0).open(log) {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(SHARING_VIOLATION),
    }
}

// ── app.db ──

struct Instance {
    id: String,
    set: String,
    stage: String,
    link: String,
    project: String,
    version: String,
    game: String,
    loader: String,
    loader_version: Option<String>,
    /// Some of its files are in the app's content store.
    stored: bool,
}

fn open(db: &Path) -> Result<rusqlite::Connection, String> {
    let conn = rusqlite::Connection::open(db).map_err(|e| format!("Couldn't open the Modrinth App's database. {e}"))?;
    conn.busy_timeout(Duration::from_secs(10)).map_err(db_err)?;
    Ok(conn)
}

fn db_err(e: rusqlite::Error) -> String {
    format!("The Modrinth App's database said: {e}.")
}

fn read_instance(db: &Path, id: &str) -> Result<Instance, String> {
    let conn = open(db)?;
    let mut inst = conn
        .query_row(
            "SELECT i.id, i.applied_content_set_id, i.install_stage, l.link_kind, l.modrinth_project_id, l.modrinth_version_id, s.game_version, s.loader, s.loader_version \
             FROM instances i JOIN instance_content_sets s ON s.id = i.applied_content_set_id LEFT JOIN instance_links l ON l.instance_id = i.id WHERE i.id = ?1",
            [id],
            |r| {
                Ok(Instance {
                    id: r.get(0)?,
                    set: r.get(1)?,
                    stage: r.get(2)?,
                    link: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    project: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    version: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    game: r.get(6)?,
                    loader: r.get(7)?,
                    loader_version: r.get(8)?,
                    stored: false,
                })
            },
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "The Modrinth App no longer has this instance.".to_string(),
            e => db_err(e),
        })?;
    let stored: i64 = conn
        .query_row(
            "SELECT (SELECT count(*) FROM store_instance_files b JOIN instance_files f ON f.id = b.file_id WHERE f.instance_id = ?1) \
             + (SELECT count(*) FROM instance_content_entries WHERE instance_id = ?1)",
            [id],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    inst.stored = stored > 0;
    Ok(inst)
}

fn set_stage(db: &Path, id: &str, stage: &str) -> Result<(), String> {
    open(db)?.execute("UPDATE instances SET install_stage = ?2 WHERE id = ?1", [id, stage]).map_err(db_err)?;
    Ok(())
}

/// Points the instance at the new version, in one transaction.
fn finish(db: &Path, inst: &Instance, version: &str, pack: &Pack) -> Result<(), String> {
    let game = pack.deps.get("minecraft").cloned().ok_or("The new pack doesn't say which Minecraft it's for.")?;
    let (loader, loader_version) = [("fabric-loader", "fabric"), ("quilt-loader", "quilt"), ("neoforge", "neoforge"), ("forge", "forge")]
        .iter()
        .find_map(|(dep, name)| pack.deps.get(*dep).map(|v| (name.to_string(), Some(v.clone()))))
        .unwrap_or(("vanilla".into(), None));
    // the app installs Minecraft and the loader itself; "not_installed" makes it offer that (Repair)
    let same = game == inst.game && loader == inst.loader && loader_version == inst.loader_version;
    let stage = if same { "installed" } else { "not_installed" };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // the app's modpack_files entry: the pack's file and override hashes, its projects, and the paths it writes
    let cache = serde_json::json!({
        "version_id": version,
        "file_hashes": pack.files.iter().map(|f| f.sha1.clone()).chain(pack.override_hashes.iter().cloned()).collect::<Vec<_>>(),
        "project_ids": pack.files.iter().filter_map(|f| f.project_from_url()).collect::<HashSet<_>>(),
        "paths": std::iter::once("icon.png".to_string()).chain(pack.files.iter().map(|f| f.path.clone())).chain(pack.overrides.iter().map(|o| o.rel.clone())).collect::<Vec<_>>(),
    });
    // ModpackFiles entries never expire in the app (a version's files never change): it gives them a hundred years
    const HUNDRED_YEARS: i64 = 100 * 365 * 24 * 60 * 60;
    let mut conn = open(db)?;
    let tx = conn.transaction().map_err(db_err)?;
    tx.execute("UPDATE instance_links SET modrinth_version_id = ?2 WHERE instance_id = ?1", [&inst.id, version]).map_err(db_err)?;
    tx.execute(
        "UPDATE instance_content_sets SET protocol_version = CASE WHEN game_version = ?2 THEN protocol_version ELSE NULL END, \
         game_version = ?2, loader = ?3, loader_version = ?4, modified = ?5 WHERE id = ?1",
        rusqlite::params![inst.set, game, loader, loader_version, now],
    )
    .map_err(db_err)?;
    tx.execute("UPDATE instances SET install_stage = ?2, modified = ?3 WHERE id = ?1", rusqlite::params![inst.id, stage, now]).map_err(db_err)?;
    tx.execute(
        "INSERT OR REPLACE INTO cache (id, data_type, alias, data, expires) VALUES (?1, 'modpack_files', NULL, ?2, ?3)",
        rusqlite::params![version, cache.to_string(), now + HUNDRED_YEARS],
    )
    .map_err(db_err)?;
    tx.commit().map_err(db_err)
}

// ── Modrinth ──

fn client() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder().connect_timeout(Duration::from_secs(20)).read_timeout(Duration::from_secs(60)).user_agent("nogames game launcher").build().unwrap_or_default()
    })
}

fn get_json(url: &str) -> Result<serde_json::Value, String> {
    tauri::async_runtime::block_on(async { client().get(url).send().await?.error_for_status()?.json().await }).map_err(|e| format!("Modrinth didn't answer ({e})."))
}

/// Downloads `url`, calling `each` with the bytes so far.
fn get_bytes(url: &str, mut each: impl FnMut(u64)) -> Result<Vec<u8>, String> {
    tauri::async_runtime::block_on(async {
        let mut r = client().get(url).send().await?.error_for_status()?;
        let mut out = Vec::with_capacity(r.content_length().unwrap_or(0) as usize);
        while let Some(chunk) = r.chunk().await? {
            out.extend_from_slice(&chunk);
            each(out.len() as u64);
        }
        Ok::<_, reqwest::Error>(out)
    })
    .map_err(|e| format!("A download from Modrinth failed ({e})."))
}

/// The Modrinth project of each file, by its sha1.
fn projects_by_sha1(hashes: &[&str]) -> Result<HashMap<String, String>, String> {
    let mut out = HashMap::new();
    for part in hashes.chunks(500) {
        let body = serde_json::json!({ "hashes": part, "algorithm": "sha1" });
        let j: serde_json::Value = tauri::async_runtime::block_on(async { client().post(format!("{API}/version_files")).json(&body).send().await?.error_for_status()?.json().await })
            .map_err(|e| format!("Modrinth didn't answer ({e})."))?;
        for (hash, v) in j.as_object().into_iter().flatten() {
            if let Some(p) = v.get("project_id").and_then(|p| p.as_str()) {
                out.insert(hash.clone(), p.to_string());
            }
        }
    }
    Ok(out)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn sha1(b: &[u8]) -> String {
    use sha1::Digest;
    hex(&sha1::Sha1::digest(b))
}
fn sha512(b: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha512::digest(b))
}

/// Whether `data` matches the hashes Modrinth gives for it.
fn matches(data: &[u8], want_sha1: &str, want_sha512: Option<&str>) -> bool {
    sha1(data).eq_ignore_ascii_case(want_sha1) && want_sha512.is_none_or(|h| sha512(data).eq_ignore_ascii_case(h))
}

// ── the .mrpack ──

struct PackFile {
    path: String,
    sha1: String,
    sha512: Option<String>,
    urls: Vec<String>,
    size: u64,
    /// false when the pack marks it unsupported on the client, which the app skips
    client: bool,
}

impl PackFile {
    /// The project in a Modrinth CDN address (`.../data/<project>/versions/...`), as the app reads it.
    fn project_from_url(&self) -> Option<String> {
        self.urls.iter().find_map(|u| {
            let parts: Vec<&str> = u.split('/').collect();
            parts.get(parts.iter().position(|p| *p == "data")? + 1).map(|s| s.to_string())
        })
    }
}

struct Override {
    entry: usize,
    rel: String,
}

struct Pack {
    zip: Vec<u8>,
    files: Vec<PackFile>,
    deps: HashMap<String, String>,
    /// `overrides` first, then `client-overrides`, which win
    overrides: Vec<Override>,
    /// sha1 of every override entry, server ones too, as the app records them
    override_hashes: Vec<String>,
}

impl Pack {
    /// Downloads and checks one version's .mrpack.
    fn get(version: &str) -> Result<Pack, String> {
        let v = get_json(&format!("{API}/version/{version}"))?;
        let files = v.get("files").and_then(|f| f.as_array()).ok_or("Modrinth sent no files for this version.")?;
        let file = files.iter().find(|f| f.get("primary").and_then(|p| p.as_bool()) == Some(true)).or(files.first()).ok_or("Modrinth sent no files for this version.")?;
        let url = file.get("url").and_then(|u| u.as_str()).ok_or("Modrinth sent no address for the pack.")?;
        let want = file.pointer("/hashes/sha1").and_then(|h| h.as_str()).ok_or("Modrinth sent no hash for the pack.")?;
        let zip = get_bytes(url, |_| {})?;
        if !matches(&zip, want, file.pointer("/hashes/sha512").and_then(|h| h.as_str())) {
            return Err("The pack downloaded from Modrinth was damaged. Try again.".into());
        }
        Pack::read(zip)
    }

    fn read(zip: Vec<u8>) -> Result<Pack, String> {
        let bad = |e: zip::result::ZipError| format!("The pack file is damaged ({e}).");
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&zip)).map_err(bad)?;
        let mut text = String::new();
        z.by_name("modrinth.index.json").map_err(bad)?.read_to_string(&mut text).map_err(|e| format!("The pack's index can't be read ({e})."))?;
        let index: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("The pack's index can't be read ({e})."))?;
        if index.get("game").and_then(|g| g.as_str()) != Some("minecraft") {
            return Err("This pack isn't for Minecraft.".into());
        }
        let deps = index.get("dependencies").and_then(|d| d.as_object()).map(|d| d.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
        let mut files = Vec::new();
        for f in index.get("files").and_then(|f| f.as_array()).into_iter().flatten() {
            let s = |p: &str| f.pointer(p).and_then(|v| v.as_str()).map(str::to_string);
            let (Some(path), Some(sha1)) = (s("/path"), s("/hashes/sha1")) else { return Err("The pack's index lists a file without a path or hash.".into()) };
            if !safe(&path) {
                return Err(format!("The pack wants to write outside the instance ({path})."));
            }
            files.push(PackFile {
                path,
                sha1,
                sha512: s("/hashes/sha512"),
                urls: f.get("downloads").and_then(|d| d.as_array()).into_iter().flatten().filter_map(|u| u.as_str().map(str::to_string)).collect(),
                size: f.get("fileSize").and_then(|n| n.as_u64()).unwrap_or(0),
                client: s("/env/client").as_deref() != Some("unsupported"),
            });
        }
        let mut overrides = Vec::new();
        let mut client = Vec::new();
        let mut override_hashes = Vec::new();
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(bad)?;
            let name = e.name().map_err(bad)?.to_string();
            if name.ends_with('/') {
                continue;
            }
            let (list, rel) = if let Some(rel) = name.strip_prefix("overrides/") {
                (Some(&mut overrides), rel)
            } else if let Some(rel) = name.strip_prefix("client-overrides/") {
                (Some(&mut client), rel)
            } else if let Some(rel) = name.strip_prefix("server-overrides/") {
                (None, rel)
            } else {
                continue;
            };
            let mut data = Vec::new();
            e.read_to_end(&mut data).map_err(|e| format!("The pack file is damaged ({e})."))?;
            override_hashes.push(sha1(&data));
            // the app skips override paths Windows can't hold, and so does nogames
            if let Some(list) = list.filter(|_| safe(rel)) {
                list.push(Override { entry: i, rel: rel.to_string() });
            }
        }
        overrides.extend(client);
        Ok(Pack { zip, files, deps, overrides, override_hashes })
    }

    fn extract_overrides(&self, dir: &Path) -> Result<(), String> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&self.zip)).map_err(|e| format!("The pack file is damaged ({e})."))?;
        let owners: HashSet<&str> = KEEP.iter().copied().filter(|k| dir.join(k).exists()).collect();
        for o in &self.overrides {
            if owners.contains(o.rel.as_str()) {
                continue;
            }
            let to = dir.join(&o.rel);
            make_parent(&to)?;
            let mut e = z.by_index(o.entry).map_err(|e| format!("The pack file is damaged ({e})."))?;
            let mut out = std::fs::File::create(&to).map_err(|e| format!("Couldn't write {}. {e}", o.rel))?;
            std::io::copy(&mut e, &mut out).map_err(|e| format!("Couldn't write {}. {e}", o.rel))?;
        }
        Ok(())
    }
}

/// A relative path inside the instance that Windows can hold (the checks the app makes on pack paths).
fn safe(path: &str) -> bool {
    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    !path.is_empty()
        && !path.contains(['\\', ':', '*', '?', '"', '<', '>', '|', '\0'])
        && path.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or("").to_ascii_lowercase();
            !part.is_empty() && part != "." && part != ".." && !part.ends_with(['.', ' ']) && !RESERVED.contains(&stem.as_str())
        })
}

// ── files ──

/// The instance's content files (relative path, sha1), turned-off ones too.
fn scan(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for folder in CONTENT {
        let Ok(list) = std::fs::read_dir(dir.join(folder)) else { continue };
        for e in list.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let base = name.trim_end_matches(".disabled").to_ascii_lowercase();
            if !e.file_type().is_ok_and(|t| t.is_file()) || !(base.ends_with(".jar") || base.ends_with(".zip")) {
                continue;
            }
            let data = std::fs::read(e.path()).map_err(|e| format!("Couldn't read {folder}/{name}. {e}"))?;
            out.push((format!("{folder}/{name}"), sha1(&data)));
        }
    }
    Ok(out)
}

/// A folder of checked downloads, removed when the update ends.
struct Staging(PathBuf);

impl Staging {
    fn new(instance: &str) -> Result<Staging, String> {
        let tag: String = instance.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let dir = std::env::temp_dir().join(format!("nogames-modrinth-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make a folder for the download. {e}"))?;
        Ok(Staging(dir))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Gets every file the new version needs into `stage`, checked against its hashes. A file the instance already has
/// with the same sha1 is copied instead of downloaded.
fn download<'a>(pack: &'a Pack, mine: &[(String, String)], dir: &Path, stage: &Staging, tell: Tell) -> Result<Vec<(&'a PackFile, PathBuf)>, String> {
    let have: HashMap<&str, &str> = mine.iter().map(|(rel, sha1)| (sha1.as_str(), rel.as_str())).collect();
    let wanted: Vec<&PackFile> = pack.files.iter().filter(|f| f.client).collect();
    let total: u64 = wanted.iter().map(|f| f.size).sum();
    let mut done = 0u64;
    // a status per half percent, not per network chunk
    let shown = std::cell::Cell::new(0u64);
    let show = |done: u64| {
        if done == 0 || done >= total || done.saturating_sub(shown.get()) >= total / 200 {
            shown.set(done);
            tell(Status { state: "downloading".into(), done: Some(done), total: Some(total), ..Default::default() });
        }
    };
    show(0);
    let mut out = Vec::new();
    for (i, f) in wanted.into_iter().enumerate() {
        let to = stage.0.join(i.to_string());
        let local = have.get(f.sha1.to_ascii_lowercase().as_str()).and_then(|rel| std::fs::read(dir.join(rel)).ok()).filter(|d| matches(d, &f.sha1, f.sha512.as_deref()));
        let data = match local {
            Some(d) => d,
            None => {
                let mut last = String::from("The pack lists no address for it.");
                let mut got = None;
                for url in &f.urls {
                    match get_bytes(url, |n| show(done + n.min(f.size))) {
                        Ok(d) if matches(&d, &f.sha1, f.sha512.as_deref()) => {
                            got = Some(d);
                            break;
                        }
                        Ok(_) => last = "It arrived damaged.".into(),
                        Err(e) => last = e,
                    }
                }
                got.ok_or_else(|| format!("Couldn't download {}. {last}", f.path))?
            }
        };
        std::fs::write(&to, &data).map_err(|e| format!("Couldn't save the download. {e}"))?;
        done += f.size;
        show(done);
        out.push((f, to));
    }
    Ok(out)
}

fn make_parent(p: &Path) -> Result<(), String> {
    match p.parent() {
        Some(d) => std::fs::create_dir_all(d).map_err(|e| format!("Couldn't make the folder {}. {e}", d.display())),
        None => Ok(()),
    }
}

fn remove(p: &Path) -> Result<(), String> {
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Couldn't remove {}. {e}", p.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_paths() {
        assert!(safe("mods/sodium.jar"));
        assert!(safe("config/yosbr/options.txt"));
        assert!(safe(".cache/x/README.txt"));
        for bad in ["../escape.txt", "config\\a.toml", "CON.txt", "config/aux.json", "config/trailing.", "a:b.txt", "/abs", "mods//x.jar", ""] {
            assert!(!safe(bad), "{bad}");
        }
    }

    /// Updates "Milk Chocolate" in the Modrinth App for real: `cargo test up_modrinth -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_milk_chocolate() {
        let tmp = std::env::temp_dir().join("nogames-modrinth-test");
        let found = crate::sources::modrinth(&[], &tmp);
        let _ = std::fs::remove_dir_all(&tmp);
        for f in &found {
            println!("{} -> {:?}", f.name, f.check);
        }
        let f = found.iter().find(|f| f.name == "Milk Chocolate").expect("no Milk Chocolate instance");
        let check = f.check.as_ref().expect("Milk Chocolate has no pack to follow");
        let r = update(check, f.dir.as_deref(), &|s| println!("{s:?}"));
        println!("result: {r:?}");
        r.unwrap();
    }
}
