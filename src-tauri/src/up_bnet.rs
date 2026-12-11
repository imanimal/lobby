//! Battle.net updates: Battle.net updates games by itself soon after it starts (unless its automatic updates are off),
//! so nogames starts it on a hidden desktop and waits for the game's .build.info to carry a new version. Progress comes
//! from the Battle.net service's log, where each answer to the client's "/update/<game>" request is written out.


use crate::hidden::{Plan, Step};
use crate::model::Status;
use crate::updates::Check;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Battle.net.exe, from its uninstall entry or where it installs by default.
fn client() -> Option<PathBuf> {
    let progs = crate::sources::programs();
    progs
        .iter()
        .find(|p| p.uninstall.contains("--uid=battle.net"))
        .and_then(|p| p.dir.as_ref().map(|d| d.join("Battle.net.exe")))
        .or_else(|| Some(PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join(r"Battle.net\Battle.net.exe")))
        .filter(|p| p.exists())
}

/// The game's id in Battle.net's uninstall entry (--uid=prometheus), which its service's requests use too.
fn uid(dir: &Path) -> Option<String> {
    crate::sources::programs().into_iter().find(|p| p.dir.as_deref() == Some(dir) && p.uninstall.contains("Blizzard")).and_then(|p| {
        let s = p.uninstall.split("--uid=").nth(1)?;
        Some(s.split_whitespace().next()?.trim_matches('"').to_string())
    })
}

/// Where the Battle.net service writes its logs: %ProgramData%\Battle.net\Agent\Agent.<build>\Logs.
fn agent_dir() -> PathBuf {
    crate::sources::program_data().join(r"Battle.net\Agent")
}

fn is_agent_log(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("Agent-") && n.ends_with(".log"))
}

/// Reads the service's log as it grows, picking out its answers about one game.
struct AgentLog {
    /// The request line that starts an answer about the game.
    ask: String,
    /// How far each log file has been read, and the text after the last whole answer.
    read: HashMap<PathBuf, (u64, String)>,
}

impl AgentLog {
    /// Starts at the end of the logs there are now, so only what's written from here on counts.
    fn new(uid: &str) -> Self {
        let mut read = HashMap::new();
        for d in std::fs::read_dir(agent_dir()).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(d.path().join("Logs")).into_iter().flatten().flatten() {
                let p = f.path();
                if is_agent_log(&p) {
                    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                    read.insert(p, (len, String::new()));
                }
            }
        }
        Self { ask: format!("Request GET /update/{uid} "), read }
    }

    /// The newest answer about the game in what `file` gained since the last read.
    fn grew(&mut self, file: &Path) -> Option<serde_json::Value> {
        let (at, rest) = self.read.entry(file.to_path_buf()).or_default();
        let mut f = std::fs::File::open(file).ok()?;
        f.seek(SeekFrom::Start(*at)).ok()?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).ok()?;
        *at += buf.len() as u64;
        rest.push_str(&String::from_utf8_lossy(&buf));
        let mut newest = None;
        // an answer: the request line, then "Response 200 (...): {" and the JSON up to a "}" alone on its line
        loop {
            let Some(start) = rest.find(&self.ask) else {
                // keep a tail in case the request line is cut in half
                let keep = rest.len().saturating_sub(self.ask.len());
                let keep = (0..=keep).rev().find(|i| rest.is_char_boundary(*i)).unwrap_or(0);
                rest.drain(..keep);
                break;
            };
            let Some(open) = rest[start..].find("): {").map(|i| start + i + 3) else {
                rest.drain(..start);
                break;
            };
            let Some(close) = rest[open..].find("\n}").map(|i| open + i + 2) else {
                rest.drain(..start);
                break;
            };
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&rest[open..close]) {
                newest = Some(v);
            }
            rest.drain(..close);
        }
        newest
    }
}

/// What one answer says about the update, if one is under way.
fn status(v: &serde_json::Value) -> Option<Status> {
    let flag = |k: &str| v.get(k).and_then(|x| x.as_bool());
    if flag("download_complete") != Some(false) && flag("patch_application_complete") != Some(false) {
        return None;
    }
    let state = if flag("download_complete") == Some(true) { "installing" } else { "downloading" };
    let ext = v.get("extended_status");
    let num = |k: &str| ext.and_then(|e| e.get(k)).and_then(|x| x.as_u64());
    let bytes = ext.and_then(|e| e.get("unit_type")).and_then(|u| u.as_str()) == Some("bytes");
    let (done, total) = match (num("current"), num("total")) {
        (Some(d), Some(t)) if bytes && t > 0 => (Some(d), Some(t)),
        _ => (None, None),
    };
    let part = if done.is_none() { v.get("progress").and_then(|p| p.as_f64()) } else { None };
    Some(Status { state: state.into(), done, total, part, note: None })
}

/// Updates one game with no launcher window. Blocks until it has finished or failed. `tell` gets each change.
pub fn update(check: &Check, dir: Option<&Path>, tell: &(dyn Fn(Status) + Send + Sync)) -> Result<(), String> {
    let Check::Bnet { have, .. } = check else { return Err("This isn't a Battle.net game.".into()) };
    let dir = dir.ok_or("nogames doesn't know where this game is.")?;
    let exe = client().ok_or("Battle.net isn't installed.")?;
    if crate::hidden::running("Battle.net.exe", None) {
        return Err("Battle.net is open. It updates the game by itself while it runs.".into());
    }
    let info = check.files(Some(dir)).into_iter().next().ok_or("nogames doesn't know where this game's version is.")?;
    let uid = uid(dir).ok_or("nogames couldn't find this game in Battle.net's list.")?;
    let mut log = AgentLog::new(&uid);
    let plan = Plan {
        launcher: "Battle.net",
        exe,
        args: String::new(),
        watch: vec![(dir.to_path_buf(), false), (agent_dir(), true)],
        begin: Duration::from_secs(4 * 60),
        hint: "Its automatic updates may be off, or it may be signed out.",
        press: None,
    };
    crate::hidden::update(plan, tell, |changed| {
        let version = crate::sources::build_info(&info).map(|(_, _, v)| v);
        if version.as_deref().is_some_and(|v| v != have) {
            return Step::Done;
        }
        match changed {
            Some(p) if is_agent_log(p) => log.grew(p).as_ref().and_then(status).map_or(Step::Nothing, Step::Going),
            _ => Step::Nothing,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_answer() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"download_complete": false, "patch_application_complete": false, "progress": 0.34,
                "extended_status": {"current": 63734497, "state": 500, "total": 186819775, "unit_type": "bytes"}}"#,
        )
        .unwrap();
        let st = status(&v).unwrap();
        assert_eq!((st.state.as_str(), st.done, st.total), ("downloading", Some(63734497), Some(186819775)));
        let idle: serde_json::Value = serde_json::from_str(r#"{"download_complete": true, "patch_application_complete": true}"#).unwrap();
        assert!(status(&idle).is_none());
    }

    /// Runs `update` on each Battle.net game installed here, printing each status.
    /// `cargo test up_bnet -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn up_bnet_live() {
        for f in crate::sources::battlenet(&crate::sources::programs()) {
            let Some(check) = f.check.clone() else { continue };
            println!("{} ({check:?}), uid {:?}", f.name, f.dir.as_deref().and_then(uid));
            let r = update(&check, f.dir.as_deref(), &|st| println!("  {st:?}"));
            println!("  -> {r:?}");
        }
        assert!(!crate::hidden::running("Battle.net.exe", None), "Battle.net was left running");
    }
}
