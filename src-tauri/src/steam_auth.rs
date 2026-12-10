//! Steam's sign-in service (IAuthenticationService on api.steampowered.com), used the way the Steam client uses it:
//! an account's password goes in, and a sign-in token the Steam client accepts comes out. When Steam wants a Steam
//! Guard code or an approval in the Steam app, the window asks the user ("steam-guard" events). Requests and answers
//! are protobuf messages, written and read by hand here.

use crate::library::App;
use crate::steam::Account;
use crate::win::{self, Event};
use base64::Engine;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const API: &str = "https://api.steampowered.com/IAuthenticationService";
/// How the sign-in shows in the account's list of devices on Steam's site.
const DEVICE: &str = "nogames";

// ── protobuf, the parts these messages use ──

#[derive(Default)]
struct Msg(Vec<u8>);

impl Msg {
    fn varint(out: &mut Vec<u8>, mut v: u64) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }
    fn key(&mut self, field: u32, wire: u64) {
        Self::varint(&mut self.0, ((field as u64) << 3) | wire);
    }
    fn int(mut self, field: u32, v: u64) -> Self {
        self.key(field, 0);
        Self::varint(&mut self.0, v);
        self
    }
    fn bytes(mut self, field: u32, v: &[u8]) -> Self {
        self.key(field, 2);
        Self::varint(&mut self.0, v.len() as u64);
        self.0.extend_from_slice(v);
        self
    }
    fn text(self, field: u32, v: &str) -> Self {
        self.bytes(field, v.as_bytes())
    }
    fn fixed64(mut self, field: u32, v: u64) -> Self {
        self.key(field, 1);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
}

enum Val<'a> {
    Int(u64),
    Bytes(&'a [u8]),
    /// 32 or 64 bits, as they were.
    Fixed(u64),
}

/// A message's fields in order. Stops at anything it can't read.
fn fields(mut b: &[u8]) -> Vec<(u32, Val<'_>)> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = b.split_first()?;
            *b = rest;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        if b.len() < n {
            return None;
        }
        let (x, rest) = b.split_at(n);
        *b = rest;
        Some(x)
    }
    let mut out = Vec::new();
    while !b.is_empty() {
        let Some(key) = varint(&mut b) else { break };
        let val = match key & 7 {
            0 => varint(&mut b).map(Val::Int),
            1 => take(&mut b, 8).map(|x| Val::Fixed(u64::from_le_bytes(x.try_into().unwrap_or_default()))),
            2 => varint(&mut b).and_then(|n| take(&mut b, n as usize)).map(Val::Bytes),
            5 => take(&mut b, 4).map(|x| Val::Fixed(u32::from_le_bytes(x.try_into().unwrap_or_default()) as u64)),
            _ => None,
        };
        let Some(val) = val else { break };
        out.push(((key >> 3) as u32, val));
    }
    out
}

fn text(v: &Val) -> Option<String> {
    match v {
        Val::Bytes(b) => String::from_utf8(b.to_vec()).ok(),
        _ => None,
    }
}

// ── calls ──

enum Fail {
    /// Steam answered with this EResult (5: wrong password, 65 and 88: wrong code, 84 and 87: too many tries).
    Steam(u32),
    Net(String),
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(20)).user_agent("nogames").build().unwrap_or_default())
}

fn call(method: &str, m: Msg, get: bool) -> Result<Vec<u8>, Fail> {
    let body = base64::engine::general_purpose::STANDARD.encode(&m.0);
    let url = format!("{API}/{method}/v1/");
    tauri::async_runtime::block_on(async move {
        let req = if get { client().get(url).query(&[("input_protobuf_encoded", body)]) } else { client().post(url).form(&[("input_protobuf_encoded", body)]) };
        let r = req.send().await.map_err(|e| Fail::Net(e.to_string()))?;
        let result = r.headers().get("x-eresult").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
        if result != 1 {
            return Err(Fail::Steam(result));
        }
        if !r.status().is_success() {
            return Err(Fail::Net(format!("HTTP {}", r.status())));
        }
        r.bytes().await.map(|b| b.to_vec()).map_err(|e| Fail::Net(e.to_string()))
    })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// A sign-in Steam has started and is waiting to finish.
struct Started {
    client_id: u64,
    request_id: Vec<u8>,
    steamid: u64,
    /// How often Steam wants to be asked whether it's done, in seconds.
    interval: f32,
    /// What Steam accepts to finish it (EAuthSessionGuardType): 1 nothing, 2 an emailed code, 3 a code from the Steam
    /// app, 4 an approval in the Steam app, 5 a link in an email, 6 this PC's earlier Steam Guard approval.
    kinds: Vec<u64>,
}

/// Sends the account name and password (encrypted with the key Steam gives for it). `guard`: this PC's Steam Guard
/// approval from an earlier sign-in, which saves typing an emailed code again.
fn begin(name: &str, password: &str, guard: Option<&str>) -> Result<Started, Fail> {
    let key = call("GetPasswordRSAPublicKey", Msg::default().text(1, name), true)?;
    let (mut modulus, mut exponent, mut stamp) = (None, None, 0);
    for (f, v) in fields(&key) {
        match (f, &v) {
            (1, _) => modulus = text(&v).and_then(|s| unhex(&s)),
            (2, _) => exponent = text(&v).and_then(|s| unhex(&s)),
            (3, Val::Int(t)) => stamp = *t,
            _ => {}
        }
    }
    let (Some(modulus), Some(exponent)) = (modulus, exponent) else { return Err(Fail::Net("Steam sent no key for the password.".into())) };
    let sealed = win::rsa_encrypt(&modulus, &exponent, password.as_bytes()).ok_or_else(|| Fail::Net("Windows couldn't encrypt the password.".into()))?;
    // platform 1 is the Steam client: its tokens are the ones the client signs in with. OS 16 is Windows 10 and up.
    let device = Msg::default().text(1, DEVICE).int(2, 1).int(3, 16).int(4, 1);
    let mut m = Msg::default()
        .text(1, DEVICE)
        .text(2, name)
        .text(3, &base64::engine::general_purpose::STANDARD.encode(sealed))
        .int(4, stamp)
        .int(5, 1)
        .int(6, 1)
        .int(7, 1)
        .text(8, "Client")
        .bytes(9, &device.0);
    if let Some(g) = guard {
        m = m.text(10, g);
    }
    let r = call("BeginAuthSessionViaCredentials", m, false)?;
    let mut s = Started { client_id: 0, request_id: Vec::new(), steamid: 0, interval: 5.0, kinds: Vec::new() };
    for (f, v) in fields(&r) {
        match (f, v) {
            (1, Val::Int(id)) => s.client_id = id,
            (2, Val::Bytes(b)) => s.request_id = b.to_vec(),
            (3, Val::Fixed(bits)) => s.interval = f32::from_bits(bits as u32),
            (4, Val::Bytes(b)) => {
                if let Some((_, Val::Int(k))) = fields(b).into_iter().find(|(f, _)| *f == 1) {
                    s.kinds.push(k);
                }
            }
            (5, Val::Int(id)) => s.steamid = id,
            _ => {}
        }
    }
    if s.client_id == 0 || s.request_id.is_empty() {
        return Err(Fail::Net("Steam's answer was missing its sign-in.".into()));
    }
    Ok(s)
}

/// The token once the sign-in is done, and this PC's new Steam Guard approval when Steam gave one.
fn poll(s: &mut Started) -> Result<Option<(String, Option<String>)>, Fail> {
    let r = call("PollAuthSessionStatus", Msg::default().int(1, s.client_id).bytes(2, &s.request_id), false)?;
    let (mut token, mut guard) = (None, None);
    for (f, v) in fields(&r) {
        match (f, &v) {
            (1, Val::Int(id)) if *id != 0 => s.client_id = *id,
            (3, _) => token = text(&v).filter(|t| !t.is_empty()),
            (7, _) => guard = text(&v).filter(|g| !g.is_empty()),
            _ => {}
        }
    }
    Ok(token.map(|t| (t, guard)))
}

fn send_code(s: &Started, code: &str, kind: u64) -> Result<(), Fail> {
    call("UpdateAuthSessionWithSteamGuardCode", Msg::default().int(1, s.client_id).fixed64(2, s.steamid).text(3, code).int(4, kind), false).map(|_| ())
}

fn say(f: Fail, name: &str) -> String {
    match f {
        Fail::Steam(5) => format!("Steam says the password for {name} is wrong."),
        Fail::Steam(84 | 87) => "Steam is turning away sign-ins from this PC after too many tries. Wait a while and try again.".into(),
        Fail::Steam(9 | 27) => "Steam's sign-in request ran out. Try again.".into(),
        Fail::Steam(3 | 20 | 16) => "Couldn't reach Steam's sign-in service.".into(),
        Fail::Steam(n) => format!("Steam's sign-in service turned it down (error {n})."),
        Fail::Net(e) => format!("Couldn't reach Steam's sign-in service: {e}"),
    }
}

// ── Steam Guard, through the window ──

static CODE: Mutex<Option<String>> = Mutex::new(None);

fn code_typed() -> &'static Event {
    static E: OnceLock<Event> = OnceLock::new();
    E.get_or_init(|| Event::new(false))
}

/// A Steam Guard code the user typed in the window.
pub fn submit_code(code: &str) {
    *CODE.lock().unwrap() = Some(code.trim().to_string());
    code_typed().set();
}

/// Closes the window's Steam Guard box however the sign-in ends.
struct Prompt<'a>(&'a App, bool);
impl Drop for Prompt<'_> {
    fn drop(&mut self) {
        if self.1 {
            self.0.emit("steam-guard", serde_json::Value::Null);
        }
    }
}

/// Asks Steam for a new sign-in token for `acct` with its password. `accepted` runs once Steam takes the password
/// (before any Steam Guard step). Ok(None) when `stop` was set first.
pub fn new_token(app: &App, acct: &Account, password: &str, stop: &Event, accepted: impl FnOnce()) -> Result<Option<String>, String> {
    let name = acct.account_name.to_lowercase();
    let guard = crate::signin::vault_get(&name, crate::signin::GUARD);
    let mut s = begin(&name, password, guard.as_deref()).map_err(|f| say(f, &acct.persona))?;
    accepted();
    CODE.lock().unwrap().take();
    let kinds: Vec<&str> = s
        .kinds
        .iter()
        .filter_map(|k| match k {
            2 => Some("email"),
            3 => Some("code"),
            4 => Some("approve"),
            5 => Some("email-link"),
            _ => None,
        })
        .collect();
    let ask = !kinds.is_empty() && !s.kinds.iter().any(|k| *k == 1 || *k == 6);
    let prompt = |wrong: bool| app.emit("steam-guard", serde_json::json!({ "id64": acct.id64, "persona": acct.persona, "kinds": kinds, "wrong": wrong }));
    if ask {
        prompt(false);
    }
    let _close = Prompt(app, ask);
    let every = Duration::from_secs_f32(s.interval.clamp(1.0, 10.0));
    let until = Instant::now() + Duration::from_secs(300);
    loop {
        if let Some((token, new_guard)) = poll(&mut s).map_err(|f| say(f, &acct.persona))? {
            if let Some(g) = new_guard {
                let _ = crate::signin::vault_put(&name, crate::signin::GUARD, &g);
            }
            return Ok(Some(token));
        }
        if Instant::now() > until {
            return Err("Steam's sign-in request ran out. Try again.".into());
        }
        // nothing tells nogames when the user approves in the Steam app, so it asks Steam again after Steam's interval
        match win::wait_any(&[stop.handle(), code_typed().handle()], Some(every)) {
            Some(0) => return Ok(None),
            Some(1) => {
                let Some(code) = CODE.lock().unwrap().take().filter(|c| !c.is_empty()) else { continue };
                let kind = if s.kinds.contains(&3) { 3 } else { 2 };
                match send_code(&s, &code, kind) {
                    // 29: Steam already took a code for this sign-in
                    Ok(()) | Err(Fail::Steam(29)) => {}
                    Err(Fail::Steam(65 | 88)) => prompt(true),
                    Err(f) => return Err(say(f, &acct.persona)),
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protobuf() {
        let m = Msg::default().int(1, 300).text(2, "ab").fixed64(3, 7).int(4, 1);
        let f = fields(&m.0);
        assert!(matches!(f[0], (1, Val::Int(300))));
        assert!(matches!(f[1], (2, Val::Bytes(b"ab"))));
        assert!(matches!(f[2], (3, Val::Fixed(7))));
        assert!(matches!(f[3], (4, Val::Int(1))));
        assert_eq!(unhex("0a10ff"), Some(vec![10, 16, 255]));
    }
}
