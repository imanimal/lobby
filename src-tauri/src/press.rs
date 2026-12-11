//! Presses a button in a launcher's window on a hidden desktop, for launchers that run as administrator (GRYPHLINK,
//! HoYoPlay). Windows only shows a program's buttons to a program running at the same level, so nogames starts a
//! second copy of itself as administrator for this one job (`--press`). That copy:
//!
//! - works only on a desktop nogames made (its name starts with "nogames-"), never the one the user sees;
//! - looks only at windows of programs running from the one launcher folder it was given;
//! - finds a button by its name through UI Automation, the interface screen readers use, presses it, and exits.
//!
//! It sends no mouse or keyboard input and stays for at most the time it was given.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The argument that makes this run of nogames the helper.
const ARG: &str = "--press";
/// The argument for its second job: closing a game that runs as administrator.
const STOP: &str = "--stop-game";
const PRESSED: i32 = 0;
const NOT_FOUND: i32 = 2;
const REFUSED: i32 = 3;
const BAD_ASK: i32 = 4;

/// Asks the administrator copy to press the first button on `desktop` named one of `names`, in a window of a program
/// from `under`. It keeps looking for `limit`. `list`: a file to write every named control it saw to, for finding out
/// what a launcher calls its buttons. Ok(true) when it pressed one.
pub fn press(desktop: &str, under: &Path, names: &[&str], limit: Duration, list: Option<&Path>) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    ask(&exe, desktop, under, names, limit, list)
}

fn ask(exe: &Path, desktop: &str, under: &Path, names: &[&str], limit: Duration, list: Option<&Path>) -> Result<bool, String> {
    let mut params = vec![ARG.to_string(), quote(desktop), limit.as_secs().to_string(), quote(&under.to_string_lossy()), quote(&list.map(|l| l.to_string_lossy().into_owned()).unwrap_or_default())];
    params.extend(names.iter().map(|n| quote(n)));
    match elevated(exe, &params.join(" "), limit + Duration::from_secs(15), "press the launcher's Update button")? {
        PRESSED => Ok(true),
        NOT_FOUND => Ok(false),
        code => Err(format!("nogames' helper couldn't look at the launcher's window (code {code}).")),
    }
}

/// Asks the administrator copy to close the programs running from `under` (a game's folder): their windows are
/// asked to close, or with `force` the programs are ended. For games that run as administrator.
pub fn stop(under: &Path, force: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let params = format!("{STOP} {} {}", quote(&under.to_string_lossy()), if force { 1 } else { 0 });
    match elevated(&exe, &params, Duration::from_secs(20), "close a game that runs as administrator")? {
        PRESSED => Ok(()),
        NOT_FOUND => Err("It isn't running any more.".into()),
        code => Err(format!("nogames' helper couldn't close it (code {code}).")),
    }
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', ""))
}

/// Runs this program again as administrator with `params`, hidden, and gives its exit code. `to` finishes "nogames
/// needs administrator rights to ...".
fn elevated(exe: &Path, params: &str, limit: Duration, to: &str) -> Result<i32, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let (verb, file, params) = (crate::win::wide("runas"), crate::win::wide(exe), crate::win::wide(params));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(format!("nogames needs administrator rights to {to}, and Windows didn't give them."));
        }
        let waited = WaitForSingleObject(info.hProcess, limit.as_millis() as u32);
        let mut code = 0u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if waited != WAIT_OBJECT_0 {
            return Err("nogames' helper didn't finish.".into());
        }
        Ok(code as i32)
    }
}

/// The helper's second job: close what runs from one game's folder. Only a real folder that isn't Windows' own or a
/// whole drive.
fn stop_here(rest: &[String]) -> i32 {
    let (Some(under), Some(force)) = (rest.first(), rest.get(1)) else { return BAD_ASK };
    let dir = Path::new(under);
    let windows = std::env::var("SystemRoot").unwrap_or_default().to_lowercase();
    let key = format!("{}\\", under.to_lowercase().trim_end_matches('\\'));
    if !dir.is_dir() || key.len() < 8 || (!windows.is_empty() && key.starts_with(&windows)) {
        return BAD_ASK;
    }
    let pids: Vec<u32> = crate::win::processes().into_iter().filter(|p| p.path.as_ref().is_some_and(|pp| pp.to_string_lossy().to_lowercase().starts_with(&key))).map(|p| p.pid).collect();
    if pids.is_empty() {
        return NOT_FOUND;
    }
    if force == "1" {
        for p in &pids {
            crate::win::kill(*p);
        }
    } else {
        crate::win::close_windows(&pids);
    }
    PRESSED
}

/// When this run of nogames is the helper: does the job and gives the exit code. None for a normal start.
pub fn helper(args: &[String]) -> Option<i32> {
    if let Some(at) = args.iter().position(|a| a == STOP) {
        return Some(stop_here(&args[at + 1..]));
    }
    let at = args.iter().position(|a| a == ARG)?;
    let rest = &args[at + 1..];
    let (Some(desktop), Some(limit), Some(under), Some(list)) = (rest.first(), rest.get(1).and_then(|s| s.parse::<u64>().ok()), rest.get(2), rest.get(3)) else { return Some(BAD_ASK) };
    let names: Vec<String> = rest[4..].iter().map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect();
    // only a desktop nogames made, and only a real launcher folder
    if !desktop.starts_with("nogames-") || !Path::new(under).is_dir() || under.len() < 8 {
        return Some(BAD_ASK);
    }
    let list = Some(PathBuf::from(list)).filter(|l| !l.as_os_str().is_empty());
    // on a thread of its own: a thread can only move to another desktop before it has any window, and the first
    // thread of a windowed program already does
    let (desktop, under) = (desktop.clone(), PathBuf::from(under));
    let work = std::thread::spawn(move || unsafe { run(&desktop, &under, &names, Duration::from_secs(limit.min(600)), list.as_deref()) });
    Some(work.join().unwrap_or(REFUSED))
}

unsafe fn run(desktop: &str, under: &Path, names: &[String], limit: Duration, list: Option<&Path>) -> i32 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, IUIAutomationLegacyIAccessiblePattern, TreeScope_Subtree, UIA_ButtonControlTypeId, UIA_InvokePatternId,
        UIA_LegacyIAccessiblePatternId,
    };
    use windows_sys::Win32::System::StationsAndDesktops::{EnumDesktopWindows, OpenDesktopW, SetThreadDesktop};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    // why it gave up goes in the list file, when one was asked for
    let fail = |what: &str| {
        write_list(list, &[format!("{what}: {}", std::io::Error::last_os_error())]);
        REFUSED
    };
    // GENERIC_ALL, as the desktop was made with: reading its windows needs most of it
    let desk = OpenDesktopW(crate::win::wide(desktop).as_ptr(), 0, 0, 0x1000_0000);
    if desk.is_null() {
        return fail("couldn't open the desktop");
    }
    if SetThreadDesktop(desk) == 0 {
        return fail("couldn't move to the desktop");
    }
    if let Err(e) = CoInitializeEx(None, COINIT_MULTITHREADED).ok() {
        return fail(&format!("COM didn't start ({e})"));
    }
    let uia = match CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) {
        Ok(u) => u,
        Err(e) => return fail(&format!("UI Automation didn't start ({e})")),
    };
    let Ok(all) = uia.CreateTrueCondition() else { return fail("UI Automation gave no condition") };
    let inside = format!("{}\\", under.to_string_lossy().to_lowercase().trim_end_matches('\\'));
    let end = Instant::now() + limit;
    let mut seen: Vec<String> = Vec::new();
    loop {
        unsafe extern "system" fn each(hwnd: windows_sys::Win32::Foundation::HWND, list: isize) -> i32 {
            (*(list as *mut Vec<isize>)).push(hwnd as isize);
            1
        }
        let mut windows: Vec<isize> = Vec::new();
        EnumDesktopWindows(desk, Some(each), &mut windows as *mut _ as isize);
        for hwnd in windows {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd as _, &mut pid);
            if !crate::win::process_path(pid).is_some_and(|p| p.to_string_lossy().to_lowercase().starts_with(&inside)) {
                continue;
            }
            let Ok(root) = uia.ElementFromHandle(HWND(hwnd as *mut _)) else { continue };
            let Ok(found) = root.FindAll(TreeScope_Subtree, &all) else { continue };
            for i in 0..found.Length().unwrap_or(0) {
                let Ok(el) = found.GetElement(i) else { continue };
                let name = el.CurrentName().map(|n| n.to_string()).unwrap_or_default();
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                let button = el.CurrentControlType().is_ok_and(|t| t == UIA_ButtonControlTypeId);
                let line = format!("{}\t{name}", if button { "button" } else { "other" });
                if !seen.contains(&line) {
                    seen.push(line);
                }
                if !names.iter().any(|n| name.to_lowercase() == *n) {
                    continue;
                }
                let pressed = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|p| p.Invoke()).is_ok()
                    || el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId).and_then(|p| p.DoDefaultAction()).is_ok();
                if pressed {
                    write_list(list, &seen);
                    return PRESSED;
                }
            }
        }
        if Instant::now() >= end {
            write_list(list, &seen);
            return NOT_FOUND;
        }
        // The window builds its page over several seconds, and events from a program on another desktop don't reach
        // this one reliably, so look again each second until the time is up.
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn write_list(list: Option<&Path>, seen: &[String]) {
    if let Some(l) = list {
        let _ = std::fs::write(l, seen.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_other_desktops() {
        let args = |desktop: &str| vec![ARG.to_string(), desktop.to_string(), "5".into(), std::env::temp_dir().to_string_lossy().into_owned(), String::new(), "update".into()];
        assert_eq!(helper(&args("Default")), Some(BAD_ASK));
        assert_eq!(helper(&args("Winlogon")), Some(BAD_ASK));
        assert_eq!(helper(&["--hidden".to_string()]), None);
    }

    /// Starts a launcher hidden and has the helper list what it can see in its window, pressing nothing (no control
    /// has the name asked for). Needs a release build first: the helper is the app itself.
    fn list(program: &str, stub: &str, also: &str) {
        let home = crate::sources::programs().into_iter().find(|p| p.name.eq_ignore_ascii_case(program)).and_then(|p| p.dir).expect("it isn't installed");
        assert!(!crate::hidden::running(also, Some(&home)) && !crate::hidden::running(stub, Some(&home)), "it's open");
        let h = crate::hidden::Hidden::start(&home.join(stub), "", || {}).unwrap();
        let out = std::env::temp_dir().join("nogames-press-list.txt");
        let _ = std::fs::remove_file(&out);
        let exe = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("release").join("lobby.exe");
        let r = ask(&exe, h.name(), &home, &["a name no control has"], Duration::from_secs(30), Some(&out));
        h.close();
        println!("helper: {r:?}");
        let seen = std::fs::read_to_string(&out).unwrap_or_default();
        println!("{} named controls", seen.lines().count());
        println!("{seen}");
        assert_eq!(r, Ok(false));
    }

    #[test]
    #[ignore]
    fn press_lists_gryphlink() {
        list("GRYPHLINK", "Launcher.exe", "Games.exe");
    }

    #[test]
    #[ignore]
    fn press_lists_hoyoplay() {
        list("HoYoPlay", "launcher.exe", "HYP.exe");
    }
}
