//! Updates a Riot game (VALORANT, League) with no Riot Client window. The Riot Client's background program
//! (RiotClientServices.exe, the one Riot's own Windows startup entry starts with `--launch-background-mode`) serves a
//! local API for its own window to use: the port and a password for this run are in its lockfile. This asks it to
//! check the game and patch it, and listens on its WebSocket for the patch state, which it pushes as it changes.
//!
//! - `POST /patch-proxy/v2/patch-states/refresh/products/<product>/patchlines/<line>` checks for an update.
//! - `PUT /patch-proxy/v2/priority-patch/products/<product>/patchlines/<line>` patches it ahead of anything queued.
//! - The WebSocket speaks WAMP 1: `[5, topic]` subscribes, `[8, topic, {uri, data}]` is an event.

use crate::model::Status;
use crate::updates::Check;
use base64::Engine;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::Message;

const TOPIC: &str = "OnJsonApiEvent_patch-proxy_v2_patch-states";

/// The client's programs. One that can't start games (the background kind, or one left over after a crash) takes
/// every launch handed to it and shows nothing.
pub const CLIENT: &[&str] = &["RiotClientServices.exe", "Riot Client.exe", "RiotClientCrashHandler.exe", "RiotClientUx.exe", "RiotClientUxRender.exe"];
/// Riot's games. While one runs the client is busy with it, not stuck.
const GAMES: &[&str] = &["VALORANT.exe", "VALORANT-Win64-Shipping.exe", "LeagueClient.exe", "League of Legends.exe", "LoR.exe", "2XKO.exe"];

/// Ends a client that can't start games, unless a game is using it. Waits for it to go.
fn clear_stuck() {
    let all = crate::win::processes();
    if all.iter().any(|p| GAMES.iter().any(|g| p.name.eq_ignore_ascii_case(g))) {
        return;
    }
    let stuck: Vec<u32> = all.iter().filter(|p| CLIENT.iter().any(|c| p.name.eq_ignore_ascii_case(c))).map(|p| p.pid).collect();
    let waits: Vec<crate::win::ProcWait> = stuck.iter().filter_map(|&p| crate::win::ProcWait::open(p)).collect();
    for pid in stuck {
        crate::win::kill(pid);
    }
    for w in &waits {
        w.wait(Some(Duration::from_secs(5)));
    }
}

/// The running client's API: its port, and the Basic authorization made from the lockfile's password.
struct Api {
    port: u16,
    auth: String,
}

fn lockfile() -> PathBuf {
    crate::sources::local_app_data().join(r"Riot Games\Riot Client\Config\lockfile")
}

/// The lockfile is `name:pid:port:password:protocol`, there while the client runs.
fn read_lock() -> Option<Api> {
    let text = std::fs::read_to_string(lockfile()).ok()?;
    let mut parts = text.trim().split(':');
    let (_name, pid, port, password) = (parts.next()?, parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u16>().ok()?, parts.next()?);
    // a lockfile left by a client that crashed names a process that's gone
    crate::win::process_path(pid)?;
    Some(Api { port, auth: format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("riot:{password}"))) })
}

/// The client's program, from the file Riot's installer keeps.
fn client_exe() -> Option<PathBuf> {
    let text = std::fs::read_to_string(crate::sources::program_data().join(r"Riot Games\RiotClientInstalls.json")).ok()?;
    let j: serde_json::Value = serde_json::from_str(&text).ok()?;
    let exe = j.get("rc_default").or_else(|| j.get("rc_live"))?.as_str()?;
    Some(PathBuf::from(exe.replace('/', "\\"))).filter(|p| p.is_file())
}

/// Whether the client behind a lockfile is one that can start and patch games. Two kinds can't. A client that has
/// closed can leave its lockfile behind, so nothing answers. And the client Windows starts at sign-in
/// (`--launch-background-mode`) answers, but with its launcher and patcher not loaded: every call gets a 404.
fn full(api: &Api) -> bool {
    call(api, reqwest::Method::GET, "/product-launcher/v1/is-launch-request-pending").is_ok()
}

/// Whether a client that can start games is running now, so nothing has to be started first.
pub fn ready() -> bool {
    read_lock().is_some_and(|a| full(&a))
}

/// The API of a client that can start and patch games. When none is running, or only the background kind, this
/// starts one with `--headless`: the whole client with no window. A background-mode client goes first, since a new
/// one would only hand over to it; it's a tray program with nothing open, and it's left alone while a game runs.
fn api() -> Result<Api, String> {
    if let Some(a) = read_lock().filter(full) {
        return Ok(a);
    }
    use notify::{RecursiveMode, Watcher};
    let exe = client_exe().ok_or("The Riot Client isn't installed.")?;
    if crate::win::running("RiotClientServices.exe").is_some() {
        // one that is still starting gets a few seconds to load
        for _ in 0..4 {
            std::thread::sleep(Duration::from_secs(1));
            if let Some(a) = read_lock().filter(full) {
                return Ok(a);
            }
        }
        clear_stuck();
    }
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let mut watcher = notify::recommended_watcher(move |_| {
        let _ = tx.send(());
    })
    .map_err(|e| e.to_string())?;
    let dir = lockfile().parent().map(Path::to_path_buf).unwrap_or_default();
    let _ = std::fs::create_dir_all(&dir);
    watcher.watch(&dir, RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
    crate::win::shell_start(&exe.to_string_lossy(), "--headless", exe.parent())?;
    let end = Instant::now() + Duration::from_secs(40);
    loop {
        if let Some(a) = read_lock().filter(full) {
            return Ok(a);
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("The Riot Client didn't start.".into());
        }
        // the lockfile comes a moment before the client listens, and nothing says when it does: look again each
        // second, or sooner when the file changes
        let _ = rx.recv_timeout(left.min(Duration::from_secs(1)));
    }
}

/// The client's certificate is one it makes for itself, for 127.0.0.1 only.
fn tls() -> Result<native_tls::TlsConnector, String> {
    native_tls::TlsConnector::builder().danger_accept_invalid_certs(true).danger_accept_invalid_hostnames(true).build().map_err(|e| e.to_string())
}

type Socket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>;

/// Connects to the client's WebSocket and subscribes to patch states. The client takes a moment to listen after it
/// writes its lockfile and nothing says when, so this tries a few times.
fn listen(api: &Api) -> Result<Socket, String> {
    let mut last = String::new();
    for _ in 0..20 {
        let attempt = (|| -> Result<Socket, String> {
            let tcp = TcpStream::connect(("127.0.0.1", api.port)).map_err(|e| e.to_string())?;
            // quiet for this long while patching means the client stopped telling
            tcp.set_read_timeout(Some(Duration::from_secs(600))).map_err(|e| e.to_string())?;
            let mut req = format!("wss://127.0.0.1:{}/", api.port).into_client_request().map_err(|e| e.to_string())?;
            let h = req.headers_mut();
            h.insert("Authorization", api.auth.parse().map_err(|_| "The Riot Client's lockfile is damaged.".to_string())?);
            h.insert("Sec-WebSocket-Protocol", "wamp".parse().unwrap());
            let (mut ws, _) = tungstenite::client_tls_with_config(req, tcp, None, Some(tungstenite::Connector::NativeTls(tls()?))).map_err(|e| e.to_string())?;
            ws.send(Message::text(serde_json::json!([5, TOPIC]).to_string())).map_err(|e| e.to_string())?;
            Ok(ws)
        })();
        match attempt {
            Ok(ws) => return Ok(ws),
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(format!("The Riot Client isn't answering. {last}"))
}

/// One call to the client's API. Gives the answer's JSON (null when it has none).
fn call(api: &Api, method: reqwest::Method, path: &str) -> Result<serde_json::Value, String> {
    let url = format!("https://127.0.0.1:{}{path}", api.port);
    let auth = api.auth.clone();
    tauri::async_runtime::block_on(async move {
        let client = reqwest::Client::builder().danger_accept_invalid_certs(true).timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
        let mut req = client.request(method.clone(), &url).header("Authorization", auth);
        if method != reqwest::Method::GET {
            req = req.header("Content-Type", "application/json").body("{}");
        }
        let res = req.send().await.map_err(|e| e.to_string())?;
        let code = res.status();
        let text = res.text().await.unwrap_or_default();
        if !code.is_success() {
            let said = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|j| j.get("message")?.as_str().map(str::to_string)).unwrap_or(text);
            return Err(format!("The Riot Client said no ({code}). {said}").trim().to_string());
        }
        Ok(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
    })
}

/// Starts a game the way the client's own Play button does, with no client window. The client has to say the game
/// may start first: a client that has just started takes a few seconds to sign in, and a game that's out of date gets
/// patched here on the way. An error means the client's window is needed after all (it's signed out).
pub fn launch(product: &str, line: &str, tell: &(dyn Fn(Status) + Send + Sync)) -> Result<(), String> {
    let api = api()?;
    let key = format!("/product-launcher/v1/products/{product}/patchlines/{line}");
    let eligible = |api: &Api| call(api, reqwest::Method::GET, &format!("{key}/eligibility")).is_ok_and(|v| v == serde_json::Value::Bool(true));
    let mut patched = false;
    let end = Instant::now() + Duration::from_secs(45);
    while !eligible(&api) {
        let state = call(&api, reqwest::Method::GET, &format!("/patch-proxy/v2/patch-states/products/{product}/patchlines/{line}")).unwrap_or_default();
        if !patched && step(&state) != Step::Done {
            let check = Check::Riot { product: product.into(), line: line.into(), shard: String::new(), have: String::new(), flagged: false };
            update(&check, None, tell)?;
            patched = true;
            continue;
        }
        if Instant::now() > end {
            return Err("The Riot Client isn't ready to start it. It may be signed out.".into());
        }
        // the client says nothing when its sign-in finishes: ask again in a second
        std::thread::sleep(Duration::from_secs(1));
    }
    call(&api, reqwest::Method::POST, &key).map(|_| ())
}

/// What a patch state means for the update: done, failed, or how far it is.
#[derive(Debug, PartialEq)]
enum Step {
    Done,
    Failed(String),
    Going(Status),
}

fn step(state: &serde_json::Value) -> Step {
    if let Some(e) = state.get("error").filter(|e| !e.is_null()) {
        let said = e.as_str().map(str::to_string).or_else(|| e.get("message").and_then(|m| m.as_str()).map(str::to_string)).unwrap_or_else(|| e.to_string());
        return Step::Failed(format!("The Riot Client couldn't patch it: {said}"));
    }
    let name = state.get("state").and_then(|s| s.as_str()).unwrap_or("");
    if name == "UpToDate" {
        return Step::Done;
    }
    let p = state.get("progress");
    let num = |k: &str| p.and_then(|p| p.get(k)).and_then(|v| v.as_u64()).unwrap_or(0);
    let (done, total) = (num("totalBytesDone"), num("totalBytesToDo"));
    let phase = p.and_then(|p| p.get("phase")).and_then(|v| v.as_str()).unwrap_or("");
    Step::Going(Status {
        state: if name == "CheckingForUpdate" || phase == "repair" { "verifying" } else { "downloading" }.into(),
        done: (total > 0).then_some(done),
        total: (total > 0).then_some(total),
        note: Some(if name == "CheckingForUpdate" { "The Riot Client is checking it" } else { "The Riot Client is patching it in the background" }.into()),
        ..Default::default()
    })
}

/// Updates one game with no launcher window. Blocks until it has finished or failed. `tell` gets each change.
pub fn update(check: &Check, _dir: Option<&Path>, tell: &(dyn Fn(Status) + Send + Sync)) -> Result<(), String> {
    let Check::Riot { product, line, .. } = check else { return Err("That isn't a Riot game.".into()) };
    let key = format!("/products/{product}/patchlines/{line}");
    tell(Status { state: "verifying".into(), note: Some("The Riot Client is checking it in the background".into()), ..Default::default() });
    let api = api()?;
    // listen first, so no state is missed between asking and hearing
    let mut ws = listen(&api)?;
    let now = call(&api, reqwest::Method::POST, &format!("/patch-proxy/v2/patch-states/refresh{key}"))?;
    if step(&now) == Step::Done {
        return Ok(());
    }
    call(&api, reqwest::Method::PUT, &format!("/patch-proxy/v2/priority-patch{key}"))?;
    let uri = format!("/patch-proxy/v2/patch-states{key}");
    loop {
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return Err("The Riot Client stopped saying how the update is going. Open it to see.".into());
            }
            Err(_) => return Err("The Riot Client closed before the update finished.".into()),
        };
        let Ok(text) = msg.to_text() else { continue };
        let Ok(serde_json::Value::Array(m)) = serde_json::from_str::<serde_json::Value>(text) else { continue };
        // [8, topic, event]
        if m.first().and_then(|v| v.as_u64()) != Some(8) {
            continue;
        }
        let Some(event) = m.get(2).filter(|e| e.get("uri").and_then(|u| u.as_str()) == Some(uri.as_str())) else { continue };
        match step(event.get("data").unwrap_or(&serde_json::Value::Null)) {
            Step::Done => return Ok(()),
            Step::Failed(e) => return Err(e),
            Step::Going(st) => tell(st),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_states() {
        let up: serde_json::Value = serde_json::from_str(r#"{"error":null,"launchable":true,"progress":{"phase":"none","totalBytesDone":0,"totalBytesToDo":0},"state":"UpToDate"}"#).unwrap();
        assert_eq!(step(&up), Step::Done);
        let going: serde_json::Value = serde_json::from_str(r#"{"error":null,"progress":{"phase":"download","totalBytesDone":250,"totalBytesToDo":1000},"state":"Updating"}"#).unwrap();
        assert_eq!(step(&going), Step::Going(Status { state: "downloading".into(), done: Some(250), total: Some(1000), note: Some("The Riot Client is patching it in the background".into()), ..Default::default() }));
        let checking: serde_json::Value = serde_json::from_str(r#"{"error":null,"progress":{"phase":"none","totalBytesDone":0,"totalBytesToDo":0},"state":"CheckingForUpdate"}"#).unwrap();
        assert_eq!(step(&checking), Step::Going(Status { state: "verifying".into(), note: Some("The Riot Client is checking it".into()), ..Default::default() }));
        let failed: serde_json::Value = serde_json::from_str(r#"{"error":{"message":"disk full"},"state":"Updating"}"#).unwrap();
        assert_eq!(step(&failed), Step::Failed("The Riot Client couldn't patch it: disk full".into()));
    }

    /// Asks the Riot Client on this PC to check VALORANT and patch it if it needs it, printing each step.
    #[test]
    #[ignore]
    fn live() {
        let check = Check::Riot { product: "valorant".into(), line: "live".into(), shard: String::new(), have: String::new(), flagged: false };
        let ended = update(&check, None, &|st| println!("{st:?}"));
        println!("ended: {ended:?}");
        assert!(ended.is_ok());
    }
}
