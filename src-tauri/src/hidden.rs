//! Runs a launcher where the owner can't see it: on a private Windows desktop, inside a job that ends everything it
//! started when nogames lets go of it. Its windows exist but are never on the owner's screen, and nothing takes focus.
//!
//! HoYoPlay and GRYPHLINK run their real program elevated (it asks for admin, which this PC grants without a prompt),
//! so a program at nogames' level can't read their windows through UI Automation. The launchers here update games by
//! themselves once started; `update` starts one hidden and waits for the game's files to say it's done.


use crate::model::Status;
use crate::win::{wide, Event};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WPARAM};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, CreateDesktopW, EnumDesktopWindows, HDESK};
use windows_sys::Win32::System::Threading::{CreateProcessW, ResumeThread, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::System::IO::{CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextW, IsWindowVisible, PostMessageW, WM_CLOSE};

/// The job's message when its last process has ended.
const ACTIVE_PROCESS_ZERO: u32 = 4;

/// A top-level window on the private desktop.
#[derive(Debug, Clone)]
pub struct Window {
    pub hwnd: isize,
    /// The tests find a launcher's window by it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub title: String,
    pub visible: bool,
}

/// A program started on its own desktop. Dropping it ends every process it started.
pub struct Hidden {
    name: String,
    desk: HDESK,
    job: HANDLE,
    port: HANDLE,
    /// Set when the job's last process ends.
    gone: Arc<Event>,
    /// Whether a process was started, so its end is worth waiting for.
    live: bool,
}
unsafe impl Send for Hidden {}

impl Hidden {
    /// Starts `exe` with `args` on a new private desktop. `ended` runs (on another thread) when every process it
    /// started has ended, by itself or through `close`.
    pub fn start(exe: &Path, args: &str, ended: impl FnOnce() + Send + 'static) -> Result<Self, String> {
        static N: AtomicU32 = AtomicU32::new(0);
        let name = format!("nogames-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let fail = |what: &str| format!("Windows couldn't {what} for {}: {}", exe.file_name().unwrap_or_default().to_string_lossy(), std::io::Error::last_os_error());
        unsafe {
            // GENERIC_ALL: the processes on it need to make windows, hooks and so on
            let desk = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, 0x1000_0000, null());
            if desk.is_null() {
                return Err(fail("make a hidden desktop"));
            }
            let job = CreateJobObjectW(null(), null());
            let port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1);
            let mut me = Self { name, desk, job, port, gone: Arc::new(Event::new(true)), live: false };
            if job.is_null() || port.is_null() {
                return Err(fail("make a job"));
            }
            let mut limit: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let assoc = JOBOBJECT_ASSOCIATE_COMPLETION_PORT { CompletionKey: null_mut(), CompletionPort: port };
            if SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limit as *const _ as _, std::mem::size_of_val(&limit) as u32) == 0
                || SetInformationJobObject(job, JobObjectAssociateCompletionPortInformation, &assoc as *const _ as _, std::mem::size_of_val(&assoc) as u32) == 0
            {
                return Err(fail("set up a job"));
            }

            let mut desktop = wide(format!("WinSta0\\{}", me.name));
            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.lpDesktop = desktop.as_mut_ptr();
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
            let mut cmd = wide(format!("\"{}\" {args}", exe.display()));
            let dir = exe.parent().map(|d| wide(d.as_os_str()));
            let ok = CreateProcessW(
                wide(exe.as_os_str()).as_ptr(),
                cmd.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                null(),
                dir.as_ref().map_or(null(), |d| d.as_ptr()),
                &si,
                &mut pi,
            );
            if ok == 0 {
                return Err(fail("start the program"));
            }
            // in the job before it runs, so everything it starts is in it too (its elevated helpers included)
            let assigned = AssignProcessToJobObject(job, pi.hProcess) != 0;
            if !assigned {
                windows_sys::Win32::System::Threading::TerminateProcess(pi.hProcess, 1);
            } else {
                ResumeThread(pi.hThread);
            }
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            if !assigned {
                return Err(fail("hold the program in a job"));
            }

            // the job tells its port about each process; the last one ending is what `ended` waits for
            let (port, gone) = (port as usize, me.gone.clone());
            std::thread::spawn(move || loop {
                let (mut msg, mut key, mut ov) = (0u32, 0usize, null_mut::<OVERLAPPED>());
                // fails once the port is closed (Drop), which ends this thread
                if GetQueuedCompletionStatus(port as HANDLE, &mut msg, &mut key, &mut ov, u32::MAX) == 0 {
                    return;
                }
                if msg == ACTIVE_PROCESS_ZERO {
                    gone.set();
                    ended();
                    return;
                }
            });
            me.live = true;
            Ok(me)
        }
    }

    /// The desktop's name, for the helper that presses a button on it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The top-level windows on this desktop, hidden ones too.
    pub fn windows(&self) -> Vec<Window> {
        unsafe extern "system" fn each(hwnd: HWND, list: LPARAM) -> BOOL {
            let list = &mut *(list as *mut Vec<Window>);
            let mut title = [0u16; 256];
            let t = GetWindowTextW(hwnd, title.as_mut_ptr(), 256).max(0) as usize;
            list.push(Window {
                hwnd: hwnd as isize,
                title: String::from_utf16_lossy(&title[..t]),
                visible: IsWindowVisible(hwnd) != 0,
            });
            1
        }
        let mut list = Vec::new();
        unsafe { EnumDesktopWindows(self.desk, Some(each), &mut list as *mut _ as LPARAM) };
        list
    }

    /// Asks its windows to close, gives them a few seconds, then ends whatever is left.
    pub fn close(self) {
        for w in self.windows().iter().filter(|w| w.visible) {
            unsafe { PostMessageW(w.hwnd as HWND, WM_CLOSE, 0 as WPARAM, 0) };
        }
        // launchers often go to the tray instead of closing; Drop ends them after this
        crate::win::wait_any(&[self.gone.handle()], Some(Duration::from_secs(5)));
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        unsafe {
            TerminateJobObject(self.job, 1);
            // let the port report the end (so `ended` runs) before closing it
            if self.live {
                crate::win::wait_any(&[self.gone.handle()], Some(Duration::from_secs(5)));
            }
            CloseHandle(self.job);
            CloseHandle(self.port);
            CloseDesktop(self.desk);
        }
    }
}

/// What a launcher's files said after a change.
pub enum Step {
    /// Nothing about this update.
    Nothing,
    /// The update is under way.
    Going(Status),
    /// The game's version on disk is the new one.
    Done,
}

/// One hidden update: which program, what to watch, and how long to wait for it to begin.
pub struct Plan<'a> {
    pub launcher: &'a str,
    pub exe: PathBuf,
    pub args: String,
    /// Folders to watch, and whether to watch inside them too.
    pub watch: Vec<(PathBuf, bool)>,
    /// How long the launcher gets to begin the update after starting.
    pub begin: Duration,
    /// Said after "<launcher> didn't start the update." when it doesn't.
    pub hint: &'a str,
    /// The launcher only updates when its button is pressed: the names it goes by, and the launcher's folder. nogames'
    /// administrator helper presses it (press.rs).
    pub press: Option<(&'a [&'a str], PathBuf)>,
}

enum Seen {
    Changed(PathBuf),
    Ended,
}

/// Starts the launcher hidden and follows the update through `look`, which reads what a changed file means (None:
/// before the launcher starts, to see whether the game is already new). Closes the launcher at the end either way.
pub fn update(plan: Plan, tell: &(dyn Fn(Status) + Send + Sync), mut look: impl FnMut(Option<&Path>) -> Step) -> Result<(), String> {
    use notify::{RecursiveMode, Watcher};
    if let Step::Done = look(None) {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    let to = tx.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            for p in ev.paths {
                let _ = to.send(Seen::Changed(p));
            }
        }
    })
    .map_err(|e| format!("nogames couldn't watch the game's files: {e}"))?;
    for (dir, inside) in &plan.watch {
        watcher
            .watch(dir, if *inside { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive })
            .map_err(|e| format!("nogames couldn't watch {}: {e}", dir.display()))?;
    }
    let hidden = Hidden::start(&plan.exe, &plan.args, move || {
        let _ = tx.send(Seen::Ended);
    })?;
    tell(Status { state: "verifying".into(), note: Some(format!("{} is starting out of sight to update it", plan.launcher)), ..Default::default() });

    if let Some((names, under)) = &plan.press {
        // off this thread, which goes on to follow the game's files
        let (desktop, under, limit) = (hidden.name().to_string(), under.clone(), plan.begin);
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        std::thread::spawn(move || {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let _ = crate::press::press(&desktop, &under, &names, limit, None);
        });
    }

    // Nothing tells nogames that a launcher decided not to update, or that a download stopped moving, so these two
    // limits are timers: the launcher gets `begin` to start, and a started update that writes nothing for this long
    // has stalled.
    const STALL: Duration = Duration::from_secs(10 * 60);
    let mut going = false;
    let mut last = Instant::now();
    let result = loop {
        let limit = if going { STALL } else { plan.begin };
        let wait = limit.saturating_sub(last.elapsed());
        match rx.recv_timeout(wait) {
            Err(_) if going => break Err(format!("{}'s download stopped moving.", plan.launcher)),
            Err(_) => break Err(format!("{} didn't start the update. {}", plan.launcher, plan.hint)),
            Ok(Seen::Ended) => break Err(format!("{} closed before the update finished.", plan.launcher)),
            Ok(Seen::Changed(p)) => match look(Some(&p)) {
                Step::Nothing => {}
                Step::Going(mut st) => {
                    going = true;
                    last = Instant::now();
                    st.note.get_or_insert_with(|| format!("{} is updating it out of sight", plan.launcher));
                    tell(st);
                }
                Step::Done => break Ok(()),
            },
        }
    };
    drop(watcher);
    hidden.close();
    result
}

/// Whether a process from `exe_name` (or, when `under` is given, from that folder) is running.
pub fn running(exe_name: &str, under: Option<&Path>) -> bool {
    crate::win::processes().into_iter().any(|p| {
        p.name.eq_ignore_ascii_case(exe_name)
            && match (under, &p.path) {
                (Some(dir), Some(path)) => path.starts_with(dir),
                // a process whose path Windows won't give is counted, to be safe
                _ => true,
            }
    })
}
