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
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(&px).ok()?;
    }
    Some(out)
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
    use windows_sys::Win32::System::Registry::*;
    std::thread::spawn(move || unsafe {
        let mut hkey: HKEY = null_mut();
        let k = wide(key);
        // the key may not exist yet (Steam never ran): look again now and then
        loop {
            if RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, KEY_NOTIFY | KEY_READ, &mut hkey) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_secs(60));
        }
        let ev = CreateEventW(null(), 0, 0, null());
        loop {
            if RegNotifyChangeKeyValue(hkey, 1, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, ev, 1) != 0 {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
            WaitForSingleObject(ev, u32::MAX);
            f();
        }
    });
}

// ── files ──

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
