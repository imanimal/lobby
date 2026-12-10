//! Valve's KeyValues files. Text: libraryfolders.vdf, appmanifest_*.acf, loginusers.vdf, localconfig.vdf.
//! Binary: shortcuts.vdf (string keys) and appinfo.vdf (v29, keys from a string table).

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Map(Vec<(String, Vdf)>),
}

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Vdf> {
        match self {
            Vdf::Map(m) => m.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }
    pub fn path(&self, keys: &[&str]) -> Option<&Vdf> {
        keys.iter().try_fold(self, |v, k| v.get(k))
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Map(_) => None,
        }
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }
    pub fn num<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.str(key)?.trim().parse().ok()
    }
    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Map(m) => m,
            Vdf::Str(_) => &[],
        }
    }
    /// Sets a string value, adding the key when it is missing.
    pub fn set(&mut self, key: &str, value: &str) {
        if let Vdf::Map(m) = self {
            if let Some((_, v)) = m.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                *v = Vdf::Str(value.to_string());
            } else {
                m.push((key.to_string(), Vdf::Str(value.to_string())));
            }
        }
    }
}

/// Parses text KeyValues into a map of the top-level entries.
pub fn parse(text: &str) -> Option<Vdf> {
    let mut p = Parser { s: text.as_bytes(), i: 0 };
    let m = p.map(true)?;
    Some(Vdf::Map(m))
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

enum Tok {
    Open,
    Close,
    Text(String),
}

impl Parser<'_> {
    fn skip(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"//") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                continue;
            }
            break;
        }
    }

    fn token(&mut self) -> Option<Tok> {
        self.skip();
        let c = *self.s.get(self.i)?;
        match c {
            b'{' => {
                self.i += 1;
                Some(Tok::Open)
            }
            b'}' => {
                self.i += 1;
                Some(Tok::Close)
            }
            b'"' => {
                self.i += 1;
                let mut out = Vec::new();
                while self.i < self.s.len() {
                    let b = self.s[self.i];
                    self.i += 1;
                    match b {
                        b'"' => break,
                        b'\\' if self.i < self.s.len() => {
                            let e = self.s[self.i];
                            self.i += 1;
                            match e {
                                b'n' => out.push(b'\n'),
                                b't' => out.push(b'\t'),
                                b'\\' => out.push(b'\\'),
                                b'"' => out.push(b'"'),
                                other => {
                                    out.push(b'\\');
                                    out.push(other);
                                }
                            }
                        }
                        _ => out.push(b),
                    }
                }
                Some(Tok::Text(String::from_utf8_lossy(&out).into_owned()))
            }
            _ => {
                let start = self.i;
                while self.i < self.s.len() && !self.s[self.i].is_ascii_whitespace() && !matches!(self.s[self.i], b'{' | b'}' | b'"') {
                    self.i += 1;
                }
                Some(Tok::Text(String::from_utf8_lossy(&self.s[start..self.i]).into_owned()))
            }
        }
    }

    fn map(&mut self, top: bool) -> Option<Vec<(String, Vdf)>> {
        let mut out = Vec::new();
        loop {
            let key = match self.token() {
                None => return if top { Some(out) } else { None },
                Some(Tok::Close) => return Some(out),
                Some(Tok::Open) => return None,
                Some(Tok::Text(k)) => k,
            };
            if key.starts_with('[') {
                continue; // a platform condition after a value
            }
            match self.token()? {
                Tok::Open => out.push((key, Vdf::Map(self.map(false)?))),
                Tok::Text(v) => out.push((key, Vdf::Str(v))),
                Tok::Close => return Some(out),
            }
        }
    }
}

/// Writes text KeyValues the way Steam does (tabs, quoted keys and values).
pub fn write(v: &Vdf) -> String {
    fn esc(s: &str) -> String {
        s.replace('\\', "\\\\").replace('"', "\\\"")
    }
    fn go(m: &[(String, Vdf)], depth: usize, out: &mut String) {
        let pad = "\t".repeat(depth);
        for (k, v) in m {
            match v {
                Vdf::Str(s) => out.push_str(&format!("{pad}\"{}\"\t\t\"{}\"\n", esc(k), esc(s))),
                Vdf::Map(c) => {
                    out.push_str(&format!("{pad}\"{}\"\n{pad}{{\n", esc(k)));
                    go(c, depth + 1, out);
                    out.push_str(&format!("{pad}}}\n"));
                }
            }
        }
    }
    let mut out = String::new();
    go(v.entries(), 0, &mut out);
    out
}

// ── binary ──

/// A value in a binary KeyValues tree.
#[derive(Debug, Clone)]
pub enum Bin {
    Map(Vec<(String, Bin)>),
    Str(String),
    Int(i64),
    Float,
}

impl Bin {
    pub fn get(&self, key: &str) -> Option<&Bin> {
        match self {
            Bin::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn path(&self, keys: &[&str]) -> Option<&Bin> {
        keys.iter().try_fold(self, |v, k| v.get(k))
    }
    pub fn text(&self) -> Option<String> {
        match self {
            Bin::Str(s) => Some(s.clone()),
            Bin::Int(n) => Some(n.to_string()),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i64> {
        match self {
            Bin::Int(n) => Some(*n),
            Bin::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Bin)] {
        match self {
            Bin::Map(m) => m,
            _ => &[],
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.i)?;
        self.i += 1;
        Some(v)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(s)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn cstr(&mut self) -> Option<String> {
        let rest = self.b.get(self.i..)?;
        let end = rest.iter().position(|&c| c == 0)?;
        let s = String::from_utf8_lossy(&rest[..end]).into_owned();
        self.i += end + 1;
        Some(s)
    }

    /// One map's entries. `keys`: the v29 string table (keys are indexes into it), else keys are inline strings.
    fn map(&mut self, keys: Option<&[String]>, depth: usize) -> Option<Vec<(String, Bin)>> {
        if depth > 64 {
            return None;
        }
        let mut out = Vec::new();
        loop {
            let t = self.u8()?;
            if t == 0x08 {
                return Some(out);
            }
            let key = match keys {
                Some(table) => table.get(self.u32()? as usize).cloned().unwrap_or_default(),
                None => self.cstr()?,
            };
            let v = match t {
                0x00 => Bin::Map(self.map(keys, depth + 1)?),
                0x01 => Bin::Str(self.cstr()?),
                0x02 | 0x04 | 0x06 => Bin::Int(self.u32()? as i32 as i64),
                0x03 => {
                    self.take(4)?;
                    Bin::Float
                }
                0x07 | 0x0A => Bin::Int(self.u64()? as i64),
                0x05 => {
                    // a UTF-16 string ending in two zero bytes
                    let mut units = Vec::new();
                    loop {
                        let lo = self.u8()?;
                        let hi = self.u8()?;
                        let u = u16::from_le_bytes([lo, hi]);
                        if u == 0 {
                            break;
                        }
                        units.push(u);
                    }
                    Bin::Str(String::from_utf16_lossy(&units))
                }
                _ => return None,
            };
            out.push((key, v));
        }
    }
}

/// Steam's shortcuts.vdf (non-Steam games added to Steam): the "shortcuts" map of numbered entries.
pub fn parse_shortcuts(bytes: &[u8]) -> Option<Bin> {
    let mut r = Reader { b: bytes, i: 0 };
    Some(Bin::Map(r.map(None, 0)?))
}

/// appinfo.vdf (v28 and v29): app id to its tree ("appinfo" > "common", "extended", "config", ...).
pub fn parse_appinfo(bytes: &[u8]) -> HashMap<u32, Bin> {
    let mut out = HashMap::new();
    let mut r = Reader { b: bytes, i: 0 };
    let Some(magic) = r.u32() else { return out };
    let Some(_universe) = r.u32() else { return out };
    let v29 = magic == 0x0756_4429;
    if !v29 && magic != 0x0756_4428 {
        return out;
    }
    let table: Option<Vec<String>> = if v29 {
        let Some(off) = r.u64() else { return out };
        let mut t = Reader { b: bytes, i: off as usize };
        let Some(n) = t.u32() else { return out };
        let mut v = Vec::with_capacity(n as usize);
        for _ in 0..n {
            match t.cstr() {
                Some(s) => v.push(s),
                None => break,
            }
        }
        Some(v)
    } else {
        None
    };
    loop {
        let Some(appid) = r.u32() else { break };
        if appid == 0 {
            break;
        }
        let Some(size) = r.u32() else { break };
        let start = r.i;
        let end = start + size as usize;
        if end > bytes.len() {
            break;
        }
        // info state, last updated, PICS token, SHA-1, change number, binary SHA-1
        r.i += 4 + 4 + 8 + 20 + 4 + 20;
        let mut body = Reader { b: &bytes[..end], i: r.i };
        if let Some(m) = body.map(table.as_deref(), 0) {
            let tree = Bin::Map(m);
            let root = tree.get("appinfo").cloned().unwrap_or(tree);
            out.insert(appid, root);
        }
        r.i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip() {
        let src = "\"users\"\n{\n\t\"765\"\n\t{\n\t\t\"AccountName\"\t\t\"a\\\"b\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n";
        let v = parse(src).unwrap();
        assert_eq!(v.path(&["users", "765"]).unwrap().str("AccountName"), Some("a\"b"));
        assert_eq!(v.path(&["users", "765"]).unwrap().num::<u32>("mostrecent"), Some(1));
        assert_eq!(write(&v), src);
    }

    #[test]
    fn conditions_and_comments() {
        let v = parse("// hi\n\"a\" { \"b\" \"c\" [$WIN32] \"d\" { } }").unwrap();
        assert_eq!(v.path(&["a"]).unwrap().str("b"), Some("c"));
        assert!(v.path(&["a", "d"]).is_some());
    }
}
