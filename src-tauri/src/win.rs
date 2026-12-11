//! Windows helpers: processes, starting things, shortcuts, icons, drives and registry change events.

#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Threading::{
    CreateEventW, OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE,
};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ── windows of other programs ──

/// Calls `seen(true)` once, when a top-level window that `mine` accepts shows or comes to the front, and stops there.
/// It gives up after `limit` with `seen(false)`. `mine` gets the window's process and whether the window came to the front. Windows tells
/// of each window as it shows (a WinEvent hook on a thread of its own), so nothing is asked on a timer.
pub fn when_window_shows(limit: Duration, mine: impl Fn(u32, bool) -> bool + Send + 'static, seen: impl FnOnce(bool) + Send + 'static) {
    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GetMessageW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, PostQuitMessage, SetTimer, EVENT_OBJECT_SHOW,
        EVENT_SYSTEM_FOREGROUND, GA_ROOT, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_TIMER,
    };
    type Test = Box<dyn Fn(u32, bool) -> bool>;
    thread_local! {
        static TEST: RefCell<Option<Test>> = const { RefCell::new(None) };
        static FOUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    /// A window the user can see: top-level, visible, and bigger than a splash of a few pixels.
    unsafe fn check(hwnd: HWND, front: bool) {
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || GetAncestor(hwnd, GA_ROOT) != hwnd {
            return;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut r) == 0 || r.right - r.left < 200 || r.bottom - r.top < 120 {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 && TEST.with(|t| t.borrow().as_ref().is_some_and(|t| t(pid, front))) {
            FOUND.set(true);
            PostQuitMessage(0);
        }
    }
    unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, _child: i32, _thread: u32, _time: u32) {
        // object 0 is the window itself, not a control inside it
        if object == 0 {
            check(hwnd, event == EVENT_SYSTEM_FOREGROUND);
        }
    }
    std::thread::spawn(move || unsafe {
        TEST.with(|t| *t.borrow_mut() = Some(Box::new(mine)));
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hooks = [
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_event), 0, 0, flags),
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, null_mut(), Some(on_event), 0, 0, flags),
        ];
        // it may be up already
        check(GetForegroundWindow(), true);
        if !FOUND.get() {
            SetTimer(null_mut(), 0, limit.as_millis().min(u32::MAX as u128) as u32, None);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_TIMER {
                    break;
                }
            }
        }
        for h in hooks {
            if !h.is_null() {
                UnhookWinEvent(h);
            }
        }
        TEST.with(|t| *t.borrow_mut() = None);
        seen(FOUND.get());
    });
}

/// Calls `f` with the process behind each window that comes to the front, for as long as nogames runs (a WinEvent
/// hook on a thread of its own). nogames' own windows don't count.
pub fn on_foreground(f: impl Fn(u32) + Send + 'static) {
    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, GetWindowThreadProcessId, EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS};
    thread_local! {
        static SEEN: RefCell<Option<Box<dyn Fn(u32)>>> = const { RefCell::new(None) };
    }
    unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, _object: i32, _child: i32, _thread: u32, _time: u32) {
        let mut pid = 0u32;
        if !hwnd.is_null() && GetWindowThreadProcessId(hwnd, &mut pid) != 0 && pid != 0 {
            SEEN.with(|s| {
                if let Some(f) = s.borrow().as_ref() {
                    f(pid)
                }
            });
        }
    }
    std::thread::spawn(move || unsafe {
        SEEN.with(|s| *s.borrow_mut() = Some(Box::new(f)));
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
    });
}

/// Asks every visible top-level window of these processes to close, as its own X button does. Returns how many took
/// the message: a window of a program running as administrator refuses one from nogames.
pub fn close_windows(pids: &[u32]) -> usize {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};
    struct Ask<'a> {
        pids: &'a [u32],
        took: usize,
    }
    unsafe extern "system" fn each(hwnd: HWND, ask: LPARAM) -> BOOL {
        let ask = &mut *(ask as *mut Ask);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if IsWindowVisible(hwnd) != 0 && ask.pids.contains(&pid) && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 {
            ask.took += 1;
        }
        1
    }
    let mut ask = Ask { pids, took: 0 };
    unsafe { EnumWindows(Some(each), &mut ask as *mut Ask as LPARAM) };
    ask.took
}

// ── processes ──

#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub path: Option<PathBuf>,
}

/// Every running process, with its full path when Windows lets us read it.
pub fn processes() -> Vec<Proc> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let name = from_wide(&e.szExeFile);
                out.push(Proc { pid: e.th32ProcessID, name, path: None });
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    for p in &mut out {
        p.path = process_path(p.pid);
    }
    out
}

pub fn process_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

pub fn running(name: &str) -> Option<u32> {
    processes().into_iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| p.pid)
}

/// A handle that is signalled when the process ends.
pub struct ProcWait(HANDLE);
unsafe impl Send for ProcWait {}
impl Drop for ProcWait {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
impl ProcWait {
    pub fn open(pid: u32) -> Option<Self> {
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        (!h.is_null()).then_some(Self(h))
    }
    pub fn from_raw(h: HANDLE) -> Option<Self> {
        (!h.is_null()).then_some(Self(h))
    }
    pub fn handle(&self) -> HANDLE {
        self.0
    }
    /// Waits until the process ends; true when it did within `timeout` (None waits for ever).
    pub fn wait(&self, timeout: Option<Duration>) -> bool {
        let ms = timeout.map(|d| d.as_millis().min(u32::MAX as u128 - 1) as u32).unwrap_or(u32::MAX);
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}

pub fn kill(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return false;
        }
        let ok = TerminateProcess(h, 1) != 0;
        CloseHandle(h);
        ok
    }
}

// ── starting things ──

/// Opens a file, program, folder or link the way Explorer would. Programs that ask for admin get the UAC prompt.
/// Returns the new process (when there is one) so its end can be waited on.
pub fn shell_start(target: &str, args: &str, dir: Option<&Path>) -> Result<Option<ProcWait>, String> {
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb = wide("open");
    let file = wide(target);
    let params = wide(args);
    let dir_w = dir.map(|d| wide(d.as_os_str()));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = if args.is_empty() { null() } else { params.as_ptr() };
        info.lpDirectory = dir_w.as_ref().map_or(null(), |d| d.as_ptr());
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            let err = std::io::Error::last_os_error();
            return Err(format!("Windows couldn't open {target}: {err}"));
        }
        Ok(ProcWait::from_raw(info.hProcess))
    }
}

/// Opens a folder in Explorer, or shows a file selected in its folder.
pub fn reveal(path: &Path) {
    if path.is_dir() {
        let _ = shell_start(&path.to_string_lossy(), "", None);
    } else {
        let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", path.display())).spawn();
    }
}

// ── shortcuts ──

#[derive(Debug, Clone, Default)]
pub struct Lnk {
    pub target: String,
    pub args: String,
    pub dir: String,
    pub icon: String,
    pub icon_index: i32,
}

struct Com;
impl Com {
    fn init() -> Self {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        Com
    }
}

/// Reads a .lnk file.
pub fn read_lnk(path: &Path) -> Option<Lnk> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};
    let _com = Com::init();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        let p = wide(path.as_os_str());
        pf.Load(PCWSTR(p.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let target = expand_env(&from_wide(&buf));
        let mut a = [0u16; 2048];
        let _ = link.GetArguments(&mut a);
        let mut d = [0u16; 1024];
        let _ = link.GetWorkingDirectory(&mut d);
        let mut i = [0u16; 1024];
        let mut idx = 0i32;
        let _ = link.GetIconLocation(&mut i, &mut idx);
        Some(Lnk { target, args: from_wide(&a), dir: expand_env(&from_wide(&d)), icon: expand_env(&from_wide(&i)), icon_index: idx })
    }
}

/// Writes a .lnk file.
pub fn write_lnk(path: &Path, l: &Lnk) -> Result<(), String> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let _com = Com::init();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        let t = wide(&l.target);
        let a = wide(&l.args);
        let d = wide(&l.dir);
        let i = wide(&l.icon);
        link.SetPath(PCWSTR(t.as_ptr())).map_err(|e| e.to_string())?;
        let _ = link.SetArguments(PCWSTR(a.as_ptr()));
        if !l.dir.is_empty() {
            let _ = link.SetWorkingDirectory(PCWSTR(d.as_ptr()));
        }
        if !l.icon.is_empty() {
            let _ = link.SetIconLocation(PCWSTR(i.as_ptr()), l.icon_index);
        }
        let pf: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let p = wide(path.as_os_str());
        pf.Save(PCWSTR(p.as_ptr()), true).map_err(|e| e.to_string())
    }
}

/// %VAR% expanded with the environment.
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) => {
                let name = &after[..b];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[b + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A shell folder such as the desktop. `which`: "desktop", "publicDesktop", "programs", "commonPrograms".
pub fn known_folder(which: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let id = match which {
        "desktop" => FOLDERID_Desktop,
        "publicDesktop" => FOLDERID_PublicDesktop,
        "programs" => FOLDERID_Programs,
        "commonPrograms" => FOLDERID_CommonPrograms,
        _ => return None,
    };
    unsafe {
        let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

// ── icons ──

/// Gives a window the exe's own icon as its large icon. Tauri only sets the small one, and without a large one the
/// taskbar shows whatever icon Windows cached for this exe's path, which can be an older version's.
pub fn set_big_icon(hwnd: *mut c_void) {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CYICON, WM_SETICON};
    // the icon tauri-build puts in the exe (tauri_utils::platform::WINDOWS_APP_ICON_RESOURCE_ID)
    const APP_ICON: usize = 32512;
    unsafe {
        let icon = LoadImageW(GetModuleHandleW(null()), APP_ICON as *const u16, IMAGE_ICON, GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_DEFAULTCOLOR);
        if !icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
        }
    }
}

/// The icon Explorer shows for a file (an exe's own icon, an .ico, a shortcut's icon) as a PNG, up to `size` px.
pub fn file_icon_png(path: &Path, size: i32) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};
    let _com = Com::init();
    let p = wide(path.as_os_str());
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(p.as_ptr()), None).ok()?;
        let hbmp = f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let raw = hbmp.0 as windows_sys::Win32::Graphics::Gdi::HBITMAP;
        let png = bitmap_png(raw);
        windows_sys::Win32::Graphics::Gdi::DeleteObject(raw as _);
        png
    }
}

unsafe fn bitmap_png(hbmp: windows_sys::Win32::Graphics::Gdi::HBITMAP) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::*;
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(hbmp as _, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut c_void) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    if w <= 0 || h <= 0 || w > 4096 || h > 4096 {
        return None;
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h; // top-down rows
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(null_mut());
    let rows = GetDIBits(dc, hbmp, 0, h as u32, px.as_mut_ptr() as *mut c_void, &mut info, DIB_RGB_COLORS);
    ReleaseDC(null_mut(), dc);
    if rows == 0 {
        return None;
    }
    // BGRA with premultiplied alpha to straight RGBA; a bitmap with no alpha at all is opaque
    let any_alpha = px.chunks(4).any(|c| c[3] != 0);
    for c in px.chunks_mut(4) {
        let (b, g, r, a) = (c[0], c[1], c[2], if any_alpha { c[3] } else { 255 });
        let un = |v: u8| if a == 0 || a == 255 { v } else { ((v as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
        c[0] = un(r);
        c[1] = un(g);
        c[2] = un(b);
        c[3] = a;
    }
    encode_png(&Rgba { w: w as u32, h: h as u32, px })
}

/// Straight (not premultiplied) RGBA pixels, top row first.
struct Rgba {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

fn encode_png(img: &Rgba) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.w, img.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(&img.px).ok()?;
    }
    Some(out)
}

fn decode_png(data: &[u8]) -> Option<Rgba> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    let n = (w * h) as usize;
    let src = &buf[..info.buffer_size()];
    let px: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        _ => return None,
    };
    (px.len() == n * 4).then_some(Rgba { w, h, px })
}

/// One frame of an icon: a PNG, or a bitmap with its height doubled for the transparency mask under it.
fn decode_icon_frame(data: &[u8]) -> Option<Rgba> {
    if data.starts_with(b"\x89PNG") {
        return decode_png(data);
    }
    let u16_at = |o: usize| data.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let head = u32_at(0)? as usize;
    let w = u32_at(4)? as i32;
    let h = (u32_at(8)? as i32).abs() / 2;
    let bpp = u16_at(14)? as u32;
    let used = u32_at(32)? as usize;
    if w <= 0 || h <= 0 || w > 1024 || h > 1024 {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let colors = if bpp <= 8 { if used > 0 { used } else { 1 << bpp } } else { 0 };
    let pal = head;
    let xor = pal + colors * 4;
    let stride = (w * bpp as usize).div_ceil(32) * 4;
    let mask = xor + stride * h;
    let mstride = w.div_ceil(32) * 4;
    if data.len() < mask {
        return None;
    }
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        // bitmap rows run bottom up
        let row = &data[xor + (h - 1 - y) * stride..];
        for x in 0..w {
            let o = (y * w + x) * 4;
            let (b, g, r, a) = match bpp {
                32 => (row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]),
                24 => (row[x * 3], row[x * 3 + 1], row[x * 3 + 2], 255),
                1 | 4 | 8 => {
                    let bit = x * bpp as usize;
                    let i = (row[bit / 8] >> (8 - bpp as usize - bit % 8)) & ((1u16 << bpp) - 1) as u8;
                    let c = data.get(pal + i as usize * 4..pal + i as usize * 4 + 3)?;
                    (c[0], c[1], c[2], 255)
                }
                _ => return None,
            };
            px[o..o + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    // without alpha of its own, the mask says which pixels show
    if bpp != 32 || px.chunks(4).all(|c| c[3] == 0) {
        for y in 0..h {
            let row = data.get(mask + (h - 1 - y) * mstride..mask + (h - y) * mstride);
            for x in 0..w {
                let hidden = row.is_some_and(|r| r[x / 8] & (0x80 >> (x % 8)) != 0);
                px[(y * w + x) * 4 + 3] = if hidden { 0 } else { 255 };
            }
        }
    }
    Some(Rgba { w: w as u32, h: h as u32, px })
}

/// The frames an icon group lists, biggest first: (width, colour depth, frame number or offset, bytes).
fn icon_entries(dir: &[u8], entry: usize) -> Vec<(u32, u16, u32, u32)> {
    let count = dir.get(4..6).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).unwrap_or(0);
    let mut out: Vec<(u32, u16, u32, u32)> = (0..count)
        .filter_map(|i| {
            let e = dir.get(6 + i * entry..6 + (i + 1) * entry)?;
            let w = if e[0] == 0 { 256 } else { e[0] as u32 };
            let bpp = u16::from_le_bytes([e[6], e[7]]);
            let bytes = u32::from_le_bytes([e[8], e[9], e[10], e[11]]);
            // an .ico gives each frame's offset, an exe's group gives its resource number
            let at = if entry == 16 { u32::from_le_bytes([e[12], e[13], e[14], e[15]]) } else { u16::from_le_bytes([e[12], e[13]]) as u32 };
            Some((w, bpp, at, bytes))
        })
        .collect();
    out.sort_by_key(|(w, bpp, _, _)| std::cmp::Reverse((*w, *bpp)));
    out
}

fn ico_image(data: &[u8]) -> Option<Rgba> {
    if data.get(..4)? != [0, 0, 1, 0] {
        return None;
    }
    icon_entries(data, 16).into_iter().find_map(|(_, _, at, bytes)| decode_icon_frame(data.get(at as usize..at as usize + bytes as usize)?))
}

/// The largest frame of an exe's or dll's icon. `index` counts icon groups from 0; a negative one is a resource number.
fn pe_icon_image(path: &Path, index: i32) -> Option<Rgba> {
    use windows_sys::Win32::Foundation::{FreeLibrary, BOOL, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};
    unsafe extern "system" fn each(_: HMODULE, _: *const u16, name: *const u16, out: isize) -> BOOL {
        let names = &mut *(out as *mut Vec<Vec<u16>>);
        // a number when it fits in 16 bits, otherwise a name that only lives during this call
        if (name as usize) >> 16 == 0 {
            names.push(vec![name as usize as u16]);
        } else {
            let mut n = 0;
            while *name.add(n) != 0 {
                n += 1;
            }
            let mut s = std::slice::from_raw_parts(name, n).to_vec();
            s.push(0);
            names.push(s);
        }
        1
    }
    unsafe fn bytes(m: HMODULE, name: *const u16, kind: *const u16) -> Option<Vec<u8>> {
        let r = FindResourceW(m, name, kind);
        if r.is_null() {
            return None;
        }
        let g = LoadResource(m, r);
        let p = LockResource(g) as *const u8;
        let n = SizeofResource(m, r) as usize;
        (!p.is_null() && n > 0).then(|| std::slice::from_raw_parts(p, n).to_vec())
    }
    let name_ptr = |n: &Vec<u16>| if n.len() == 1 { n[0] as usize as *const u16 } else { n.as_ptr() };
    let p = wide(path.as_os_str());
    unsafe {
        let m = LoadLibraryExW(p.as_ptr(), null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE);
        if m.is_null() {
            return None;
        }
        let mut names: Vec<Vec<u16>> = Vec::new();
        EnumResourceNamesW(m, RT_GROUP_ICON, Some(each), &mut names as *mut _ as isize);
        let pick = if index < 0 { names.iter().find(|n| n.len() == 1 && n[0] as i32 == -index) } else { names.get(index as usize).or(names.first()) };
        let img = pick.and_then(|n| bytes(m, name_ptr(n), RT_GROUP_ICON)).and_then(|dir| {
            icon_entries(&dir, 14).into_iter().find_map(|(_, _, id, _)| decode_icon_frame(&bytes(m, id as usize as *const u16, RT_ICON)?))
        });
        FreeLibrary(m);
        img
    }
}

/// Cuts the see-through border off a picture and centres what's left in a square, so a small icon drawn in the
/// middle of a big frame fills its tile like the others. None when nothing in it shows.
fn trim(img: &Rgba) -> Option<Rgba> {
    let (w, h) = (img.w as usize, img.h as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if img.px[(y * w + x) * 4 + 3] > 16 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let side = (x1 - x0).max(y1 - y0);
    let (ox, oy) = ((side - (x1 - x0)) / 2, (side - (y1 - y0)) / 2);
    let mut px = vec![0u8; side * side * 4];
    for y in y0..y1 {
        let from = (y * w + x0) * 4..(y * w + x1) * 4;
        let to = ((y - y0 + oy) * side + ox) * 4;
        px[to..to + from.len()].copy_from_slice(&img.px[from]);
    }
    Some(Rgba { w: side as u32, h: side as u32, px })
}

/// A file's icon as a PNG, as large as the file has it and without empty space around it. An .ico or an exe's own
/// icon is read straight from the file, since Explorer hands back small icons centred in a big empty square. Other
/// files (shortcuts, files with an icon from their type) get Explorer's icon, trimmed the same way.
pub fn icon_image(path: &Path, index: i32) -> Option<Vec<u8>> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let own = match ext.as_str() {
        "ico" => std::fs::read(path).ok().and_then(|d| ico_image(&d)),
        "exe" | "dll" => pe_icon_image(path, index),
        _ => None,
    };
    let img = own.and_then(|i| trim(&i)).or_else(|| trim(&decode_png(&file_icon_png(path, 256)?)?))?;
    encode_png(&img)
}

// ── drives ──

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
}

/// Free space on the drive a path is on, read from the nearest folder that exists.
pub fn free_space(p: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut dir = p;
    while !dir.exists() {
        dir = dir.parent()?;
    }
    let w = wide(dir);
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } != 0).then_some(avail)
}

pub fn drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW};
    let mut out = Vec::new();
    unsafe {
        let mut buf = [0u16; 512];
        let n = GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) as usize;
        for root in buf[..n.min(buf.len())].split(|&c| c == 0).filter(|s| !s.is_empty()) {
            let mut r: Vec<u16> = root.to_vec();
            r.push(0);
            let kind = GetDriveTypeW(r.as_ptr());
            // 2 removable, 3 fixed
            if kind != 2 && kind != 3 {
                continue;
            }
            let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
            if GetDiskFreeSpaceExW(r.as_ptr(), &mut avail, &mut total, &mut free) == 0 {
                continue;
            }
            let mut name = [0u16; 261];
            GetVolumeInformationW(r.as_ptr(), name.as_mut_ptr(), name.len() as u32, null_mut(), null_mut(), null_mut(), null_mut(), 0);
            out.push(Drive { root: String::from_utf16_lossy(root), label: from_wide(&name), total, free: avail, removable: kind == 2 });
        }
    }
    out
}

// ── registry change events ──

/// Calls `f` every time something under HKCU\`key` changes (values or subkeys). Runs on its own thread for ever.
pub fn watch_hkcu(key: &'static str, f: impl Fn() + Send + 'static) {
    watch_key(false, key, f);
}

/// Calls `f` every time something under `key` changes, in HKLM when `machine` is set, else in HKCU. A change while `f`
/// runs calls it once more afterwards. Runs on its own thread for ever.
pub fn watch_key(machine: bool, key: &'static str, f: impl Fn() + Send + 'static) {
    use windows_sys::Win32::System::Registry::*;
    std::thread::spawn(move || unsafe {
        let mut hkey: HKEY = null_mut();
        let k = wide(key);
        let hive = if machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };
        // the key may not exist yet (Steam never ran): look again now and then
        loop {
            if RegOpenKeyExW(hive, k.as_ptr(), 0, KEY_NOTIFY | KEY_READ, &mut hkey) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_secs(60));
        }
        let ev = CreateEventW(null(), 0, 0, null());
        let arm = || RegNotifyChangeKeyValue(hkey, 1, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, ev, 1) == 0;
        while !arm() {
            std::thread::sleep(Duration::from_secs(5));
        }
        loop {
            WaitForSingleObject(ev, u32::MAX);
            while !arm() {
                std::thread::sleep(Duration::from_secs(5));
            }
            f();
        }
    });
}

// ── waiting on several things at once ──

/// A Windows event object, to wait on together with other handles (a process, a registry key, a folder).
pub struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
impl Event {
    /// `manual`: stays set until dropped; otherwise the wait that sees it clears it.
    pub fn new(manual: bool) -> Self {
        Self(unsafe { CreateEventW(null(), manual as i32, 0, null()) })
    }
    pub fn set(&self) {
        unsafe { windows_sys::Win32::System::Threading::SetEvent(self.0) };
    }
    pub fn is_set(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

fn millis(limit: Option<Duration>) -> u32 {
    limit.map_or(u32::MAX, |d| d.as_millis().min(u32::MAX as u128 - 1) as u32)
}

/// Waits until one of `handles` is signalled and returns its index, or None when `limit` passed first.
pub fn wait_any(handles: &[HANDLE], limit: Option<Duration>) -> Option<usize> {
    let r = unsafe { windows_sys::Win32::System::Threading::WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, millis(limit)) };
    ((r as usize) < handles.len()).then_some(r as usize)
}

/// Waits until every one of `handles` is signalled (at most 64), or `limit` passes.
pub fn wait_all(handles: &[HANDLE], limit: Duration) -> bool {
    if handles.is_empty() {
        return true;
    }
    let n = handles.len().min(64);
    unsafe { windows_sys::Win32::System::Threading::WaitForMultipleObjects(n as u32, handles.as_ptr(), 1, millis(Some(limit))) == WAIT_OBJECT_0 }
}

/// Signals when anything under HKCU\`key` changes. `arm` again after each signal, before reading the new values.
pub struct KeyWatch {
    key: windows_sys::Win32::System::Registry::HKEY,
    ev: Event,
}
unsafe impl Send for KeyWatch {}
impl Drop for KeyWatch {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::System::Registry::RegCloseKey(self.key) };
    }
}
impl KeyWatch {
    pub fn open(key: &str) -> Option<Self> {
        use windows_sys::Win32::System::Registry::*;
        let mut h: HKEY = null_mut();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, KEY_NOTIFY, &mut h) } != 0 {
            return None;
        }
        let w = Self { key: h, ev: Event::new(false) };
        w.arm().then_some(w)
    }
    pub fn arm(&self) -> bool {
        use windows_sys::Win32::System::Registry::*;
        unsafe { RegNotifyChangeKeyValue(self.key, 1, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, self.ev.handle(), 1) == 0 }
    }
    pub fn handle(&self) -> HANDLE {
        self.ev.handle()
    }
}

/// Signals when a file in a folder is written. `arm` again after each signal, before reading the files.
pub struct DirWatch(HANDLE);
unsafe impl Send for DirWatch {}
impl Drop for DirWatch {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::Storage::FileSystem::FindCloseChangeNotification(self.0) };
    }
}
impl DirWatch {
    pub fn open(dir: &Path) -> Option<Self> {
        use windows_sys::Win32::Storage::FileSystem::*;
        let h = unsafe { FindFirstChangeNotificationW(wide(dir.as_os_str()).as_ptr(), 0, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_FILE_NAME) };
        (!h.is_null() && h as isize != -1).then_some(Self(h))
    }
    pub fn arm(&self) {
        unsafe { windows_sys::Win32::Storage::FileSystem::FindNextChangeNotification(self.0) };
    }
    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

// ── secrets ──

fn blob(data: &[u8]) -> windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
    windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

/// Encrypts `data` for this Windows user (DPAPI), bound to `entropy`, the way Steam keeps its sign-in tokens.
pub fn protect(data: &[u8], entropy: &[u8], label: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    let (input, extra) = (blob(data), blob(entropy));
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    unsafe {
        if CryptProtectData(&input, wide(label).as_ptr(), &extra, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        windows_sys::Win32::Foundation::LocalFree(out.pbData as _);
        Some(v)
    }
}

/// Decrypts what `protect` encrypted with the same `entropy`.
pub fn unprotect(data: &[u8], entropy: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    let (input, extra) = (blob(data), blob(entropy));
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    unsafe {
        if CryptUnprotectData(&input, null_mut(), &extra, null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        windows_sys::Win32::Foundation::LocalFree(out.pbData as _);
        Some(v)
    }
}

/// Saves a secret in Windows Credential Manager (a generic credential, kept on this PC only).
pub fn cred_write(target: &str, user: &str, secret: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Security::Credentials::*;
    let (t, u) = (wide(target), wide(user));
    unsafe {
        let mut c: CREDENTIALW = std::mem::zeroed();
        c.Type = CRED_TYPE_GENERIC;
        c.TargetName = t.as_ptr() as *mut u16;
        c.UserName = u.as_ptr() as *mut u16;
        c.CredentialBlobSize = secret.len() as u32;
        c.CredentialBlob = secret.as_ptr() as *mut u8;
        c.Persist = CRED_PERSIST_LOCAL_MACHINE;
        if CredWriteW(&c, 0) == 0 {
            return Err(format!("Windows couldn't save it in Credential Manager: {}", std::io::Error::last_os_error()));
        }
    }
    Ok(())
}

pub fn cred_read(target: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Credentials::*;
    unsafe {
        let mut c: *mut CREDENTIALW = null_mut();
        if CredReadW(wide(target).as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 || c.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts((*c).CredentialBlob, (*c).CredentialBlobSize as usize).to_vec();
        CredFree(c as _);
        Some(v)
    }
}

pub fn cred_delete(target: &str) {
    use windows_sys::Win32::Security::Credentials::*;
    unsafe { CredDeleteW(wide(target).as_ptr(), CRED_TYPE_GENERIC, 0) };
}

/// The names of the saved credentials that match `filter` (a trailing * matches anything).
pub fn cred_list(filter: &str) -> Vec<String> {
    use windows_sys::Win32::Security::Credentials::*;
    let mut out = Vec::new();
    unsafe {
        let mut n = 0u32;
        let mut list: *mut *mut CREDENTIALW = null_mut();
        if CredEnumerateW(wide(filter).as_ptr(), 0, &mut n, &mut list) == 0 || list.is_null() {
            return out;
        }
        for i in 0..n as usize {
            let c = *list.add(i);
            if !c.is_null() && !(*c).TargetName.is_null() {
                let p = (*c).TargetName;
                let len = (0..).take_while(|&j| *p.add(j) != 0).count();
                out.push(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
            }
        }
        CredFree(list as _);
    }
    out
}

/// Encrypts `data` with an RSA public key (PKCS #1 v1.5 padding). `modulus` and `exponent` are big-endian bytes.
pub fn rsa_encrypt(modulus: &[u8], exponent: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    let modulus = &modulus[modulus.iter().position(|&b| b != 0)?..];
    let head = BCRYPT_RSAKEY_BLOB { Magic: BCRYPT_RSAPUBLIC_MAGIC, BitLength: (modulus.len() * 8) as u32, cbPublicExp: exponent.len() as u32, cbModulus: modulus.len() as u32, cbPrime1: 0, cbPrime2: 0 };
    let mut key_blob = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, std::mem::size_of::<BCRYPT_RSAKEY_BLOB>()) }.to_vec();
    key_blob.extend_from_slice(exponent);
    key_blob.extend_from_slice(modulus);
    unsafe {
        let mut alg: BCRYPT_ALG_HANDLE = null_mut();
        if BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_RSA_ALGORITHM, null(), 0) < 0 {
            return None;
        }
        let mut key: BCRYPT_KEY_HANDLE = null_mut();
        let mut out = None;
        if BCryptImportKeyPair(alg, null_mut(), BCRYPT_RSAPUBLIC_BLOB, &mut key, key_blob.as_ptr(), key_blob.len() as u32, 0) >= 0 {
            let mut buf = vec![0u8; modulus.len()];
            let mut n = 0u32;
            if BCryptEncrypt(key, data.as_ptr(), data.len() as u32, null(), null_mut(), 0, buf.as_mut_ptr(), buf.len() as u32, &mut n, BCRYPT_PAD_PKCS1) >= 0 {
                buf.truncate(n as usize);
                out = Some(buf);
            }
            BCryptDestroyKey(key);
        }
        BCryptCloseAlgorithmProvider(alg, 0);
        out
    }
}

// ── files ──

/// Moves a file or folder to the Recycle Bin. Windows asks first only when it's too big for the bin and would be
/// deleted for good.
pub fn recycle(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW};
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    unsafe {
        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING) as u16;
        let r = SHFileOperationW(&mut op);
        if r != 0 {
            return Err(format!("Windows couldn't move {} to the Recycle Bin (error {r}).", path.display()));
        }
        if op.fAnyOperationsAborted != 0 {
            return Err("Nothing was moved.".into());
        }
    }
    Ok(())
}

/// Bytes a folder takes, not following links. Stops early (returning what it has) once `stop` says so.
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    total
}
