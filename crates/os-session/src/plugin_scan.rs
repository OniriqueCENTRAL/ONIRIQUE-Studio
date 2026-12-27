// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Plugin scanning (spec: ui/plugin-manager.md §4): each plugin file is loaded in a separate scanner process (this
//! program started with `--scan-plugin`), so a plugin that crashes, hangs or opens a window while it loads cannot harm
//! the app; the sweep runs on a background thread and hands its results to the UI thread.
// spec: ui/plugin-manager.md

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use os_host::Format;

use crate::plugin_db::{self as db, Cache, Mode, Record, Scanned, Status};

/// The scanner's command-line switch: `lemonstudio --scan-plugin <format> <path>`.
pub const ARG: &str = "--scan-plugin";
/// The scanner's one line on standard output starts with this.
const TAG: &str = "OSSCAN ";
/// A scanner still running after this is ended (status `timed out`).
const TIMEOUT: Duration = Duration::from_secs(30);
/// The time of a second try (`Mode::Failed`), one file at a time.
const LONG_TIMEOUT: Duration = Duration::from_secs(60);
/// A scanner whose plugin shows a window for this long is ended: the plugin asks for its licence, and would wait for
/// an answer until the time is up.
#[cfg(windows)]
const ASKING: Duration = Duration::from_secs(6);
/// Scanners running at the same time.
pub const WORKERS: usize = 4;

/// The scanner process: loads one plugin file, prints its plugin list as one `OSSCAN <json>` line and ends at once,
/// without unloading the plugin (its clean-up code never runs).
pub fn child_main(args: &[String]) -> ! {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX};
        // No error boxes (a missing DLL, a crash): the app reads the outcome from the exit code.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        // The same thread model as the app's UI thread, where plugins are loaded for use.
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
    // The app ends a scanner that hangs; this one ends itself when the app is gone before that. The thread is running
    // before the plugin loads: one started later would wait for a load that never ends.
    let (on, started) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = on.send(());
        std::thread::sleep(LONG_TIMEOUT + Duration::from_secs(5));
        end_now(1)
    });
    let _ = started.recv();
    let format = args.first().and_then(|f| Format::parse(f));
    let path = args.get(1).map(PathBuf::from);
    let out = match (format, path) {
        (Some(format), Some(path)) => match crate::plugins::load_file(&path, format) {
            Ok(lib) => {
                let out = serde_json::json!({ "ok": true, "plugins": lib.plugins().iter().map(Record::of).collect::<Vec<_>>() });
                // Dropping it would unload the plugin (on Windows), running the clean-up code this process skips.
                std::mem::forget(lib);
                out
            }
            Err(e) => serde_json::json!({ "ok": false, "error": e, "crashed": os_host::guard::tripped() }),
        },
        _ => serde_json::json!({ "ok": false, "error": format!("usage: {ARG} clap|vst3|vst2|native <path>") }),
    };
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{TAG}{out}");
    let _ = stdout.flush();
    end_now(0)
}

/// Ends this process without running anything else (no plugin clean-up code).
fn end_now(code: u32) -> ! {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::exit(code as i32)
}

/// The outcome of a scanner's line.
fn parse(line: &str) -> Scanned {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { return Scanned::failed(Status::Error, "the scanner's answer was unreadable") };
    if v["ok"].as_bool() == Some(true) {
        let plugins = serde_json::from_value::<Vec<Record>>(v["plugins"].clone()).unwrap_or_default();
        return Scanned::ok(plugins);
    }
    let error = v["error"].as_str().unwrap_or("the plugin did not load").to_string();
    Scanned::failed(if v["crashed"].as_bool() == Some(true) { Status::Crashed } else { Status::Error }, error)
}

/// Scans file `path` in a scanner process (§4), which gets `time` to load it.
pub fn scan_in_child(path: &Path, format: Format, time: Duration) -> Scanned {
    let Ok(exe) = std::env::current_exe() else { return Scanned::failed(Status::Error, "no scanner program") };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(ARG).arg(format.as_str()).arg(path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Scanned::failed(Status::Error, format!("the scanner did not start: {e}")),
    };
    let (tx, rx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        // Plugins may print anything while they load: only the tagged line counts.
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(rest) = line.strip_prefix(TAG) {
                    let _ = tx.send(rest.to_string());
                    break;
                }
            }
        });
    }
    let start = Instant::now();
    // Since when a window of the plugin has been on the screen.
    #[cfg(windows)]
    let mut asking: Option<Instant> = None;
    let line = loop {
        match rx.recv_timeout(time.saturating_sub(start.elapsed()).min(Duration::from_millis(500))) {
            Ok(l) => break Some(l),
            Err(mpsc::RecvTimeoutError::Disconnected) => break None,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        #[cfg(windows)]
        {
            let family = win::family(child.id());
            asking = win::shows_a_window(&family).then(|| asking.unwrap_or_else(Instant::now));
            if asking.is_some_and(|t| t.elapsed() >= ASKING) {
                let _ = child.kill();
                win::end(&family[1..]);
                let _ = child.wait();
                // Not a failure to try again: listed with the reason, scanned again when its file changes or on demand.
                return Scanned::failed(Status::Unsupported, "it opened a window while loading (its licence?): not listed until it is scanned again");
            }
        }
        if start.elapsed() >= time {
            let _ = child.kill();
            let _ = child.wait();
            return Scanned::failed(Status::Timeout, format!("still loading after {} s", time.as_secs()));
        }
    };
    // The scanner ends itself after its line; one that does not is ended.
    let end = Instant::now() + Duration::from_secs(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                break child.wait().ok();
            }
        }
    };
    match line {
        Some(l) => parse(&l),
        None => {
            let code = status.and_then(|s| s.code()).map_or(0, |c| c as u32);
            Scanned::failed(Status::Crashed, format!("the scanner ended with {} while loading it", os_host::guard::describe(code)))
        }
    }
}

/// The windows a scanner's plugin puts on the screen, from its process or from one it started (a licence manager).
#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible};

    /// `pid`, then the running processes it started, at any depth.
    pub fn family(pid: u32) -> Vec<u32> {
        let mut all = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap != INVALID_HANDLE_VALUE {
                let mut e: PROCESSENTRY32W = std::mem::zeroed();
                e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
                let mut more = Process32FirstW(snap, &mut e);
                while more != 0 {
                    all.push((e.th32ProcessID, e.th32ParentProcessID));
                    more = Process32NextW(snap, &mut e);
                }
                CloseHandle(snap);
            }
        }
        let mut out = vec![pid];
        let mut i = 0;
        while i < out.len() {
            let children: Vec<u32> = all.iter().filter(|&&(p, parent)| parent == out[i] && !out.contains(&p)).map(|&(p, _)| p).collect();
            out.extend(children);
            i += 1;
        }
        out
    }

    /// Whether one of `pids` shows a window someone could see.
    pub fn shows_a_window(pids: &[u32]) -> bool {
        struct Look<'a>(&'a [u32], bool);
        unsafe extern "system" fn look(w: HWND, l: LPARAM) -> i32 {
            unsafe {
                let look = &mut *(l as *mut Look);
                let mut pid = 0;
                GetWindowThreadProcessId(w, &mut pid);
                let mut r: RECT = std::mem::zeroed();
                if look.0.contains(&pid) && IsWindowVisible(w) != 0 && GetWindowRect(w, &mut r) != 0 && r.right - r.left > 80 && r.bottom - r.top > 40 {
                    look.1 = true;
                    return 0;
                }
                1
            }
        }
        let mut l = Look(pids, false);
        unsafe { EnumWindows(Some(look), &mut l as *mut Look as LPARAM) };
        l.1
    }

    /// Ends the processes `pids`.
    pub fn end(pids: &[u32]) {
        for &p in pids {
            unsafe {
                let h = OpenProcess(PROCESS_TERMINATE, 0, p);
                if !h.is_null() {
                    TerminateProcess(h, 1);
                    CloseHandle(h);
                }
            }
        }
    }
}

/// Scans file `path` in this process (native files, whose libraries load nothing until used; tests).
pub fn scan_here(path: &Path, format: Format) -> Scanned {
    match crate::plugins::load_file(path, format) {
        Ok(lib) => Scanned::ok(lib.plugins().iter().map(Record::of).collect()),
        Err(e) => Scanned::failed(Status::Error, e),
    }
}

/// How the sweep scans one file: a plugin this program cannot load (its file tells) is not tried at all; native files
/// are scanned in this process (nothing is loaded), the others in a scanner process.
fn scan_file(path: &Path, format: Format, time: Duration) -> Scanned {
    if let Some(why) = unsupported(path, format) {
        return Scanned::failed(Status::Unsupported, why);
    }
    // Tests scan in this process (a test program is no scanner).
    if format == Format::Native || cfg!(any(test, feature = "test-util")) { scan_here(path, format) } else { scan_in_child(path, format, time) }
}

/// Why plugin file `path` cannot load in this program, when its file tells without loading it (`os_vst2::unsupported`).
#[cfg_attr(not(feature = "vst2"), allow(unused_variables))]
fn unsupported(path: &Path, format: Format) -> Option<String> {
    match format {
        #[cfg(feature = "vst2")]
        Format::Vst2 => os_vst2::unsupported(path),
        _ => None,
    }
}

/// The cache without the files it lists as not supported that this program can load now (a 32-bit plugin once the
/// 32-bit bridge is here): they are scanned again as new files.
pub fn forget_now_loadable(mut old: Cache) -> Cache {
    // Without VST 2 hosting in this build, no VST 2 file loads now that did not before.
    #[cfg(feature = "vst2")]
    old.files.retain(|f| !(f.status == Status::Unsupported && f.format == Format::Vst2.as_str() && os_vst2::unsupported(Path::new(&f.path)).is_none()));
    old
}

/// What the sweep thread tells the UI thread.
pub enum Msg {
    Progress { done: usize, total: usize, file: String },
    Done(Cache),
}

/// A running sweep. Dropped, it ends after the files it is on.
pub struct Sweep {
    pub rx: mpsc::Receiver<Msg>,
    pub mode: Mode,
}

impl Sweep {
    /// A sweep that never reports (tests: "a scan is running").
    #[cfg(any(test, feature = "test-util"))]
    pub fn idle() -> Sweep {
        let (tx, rx) = mpsc::channel();
        std::mem::forget(tx);
        Sweep { rx, mode: Mode::Changed }
    }
}

/// Starts a sweep on a background thread: finds the plugin files of `prefs`' folders, scans what `mode` asks for
/// (keeping `old`'s results for the rest) and sends the new cache. `fl`: FL Studio's plugin database, when it is
/// installed (`db::add_known_to_fl`).
pub fn start(prefs: &db::Prefs, old: Cache, mode: Mode, fl: Option<PathBuf>) -> Sweep {
    let (tx, rx) = mpsc::channel();
    let mut dirs = db::search_dirs(prefs);
    let rescan_errors = prefs.rescan_errors;
    let mut native = crate::plugins::native_files();
    // Tests never search the machine's own plugin folders, only the folders a test added.
    if cfg!(any(test, feature = "test-util")) {
        dirs.retain(|d| d.kind == db::DirKind::Added);
        native.clear();
    }
    std::thread::Builder::new()
        .name("plugin scan".into())
        .spawn(move || {
            let mut found = db::discover(&dirs, native);
            if let Some(fl) = fl {
                db::add_known_to_fl(&mut found, &dirs, &fl);
            }
            let _ = tx.send(Msg::Progress { done: 0, total: 0, file: String::new() });
            let dropped = std::sync::atomic::AtomicBool::new(false);
            let order = std::sync::atomic::Ordering::Relaxed;
            let progress = |done: usize, total: usize, p: &Path| {
                let file = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
                if tx.send(Msg::Progress { done, total, file }).is_err() {
                    dropped.store(true, order);
                }
                os_host::wake();
            };
            let (workers, time) = if mode == Mode::Failed { (1, LONG_TIMEOUT) } else { (WORKERS, TIMEOUT) };
            let scan = |p: &Path, f: Format| if dropped.load(order) { Scanned::failed(Status::Timeout, "stopped") } else { scan_file(p, f, time) };
            let old = forget_now_loadable(old);
            let cache = db::sweep(&found, &old, mode, rescan_errors, workers, &scan, &progress);
            let _ = tx.send(Msg::Done(cache));
            os_host::wake();
        })
        .expect("plugin scan thread");
    Sweep { rx, mode }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_lines_parse() {
        let ok = parse(r#"{"ok":true,"plugins":[{"id":"a","name":"A","vendor":"V","version":"1","features":["instrument"],"kind":"instrument"}]}"#);
        assert_eq!(ok.status, Status::Ok);
        assert_eq!(ok.plugins[0].name, "A");
        let bad = parse(r#"{"ok":false,"error":"no clap_entry","crashed":false}"#);
        assert_eq!((bad.status, bad.error.as_str()), (Status::Error, "no clap_entry"));
        assert_eq!(parse(r#"{"ok":false,"error":"x","crashed":true}"#).status, Status::Crashed);
        assert_eq!(parse("garbage").status, Status::Error);
    }

    /// A VST2 file the cache lists as not supported is scanned again once this program can load it (a 32-bit plugin
    /// with the 32-bit bridge here): a file it still cannot load, and other results, stay.
    #[cfg(feature = "vst2")]
    #[test]
    fn files_that_load_now_are_scanned_again() {
        let d = std::env::temp_dir().join(format!("os_scan_now_loadable_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // Tells nothing about its machine: loadable as far as its file says.
        std::fs::write(d.join("Was32.dll"), b"plugin").unwrap();
        let rec = |name: &str, format: Format, status: Status| db::FileScan {
            path: d.join(name).to_string_lossy().into_owned(),
            format: format.as_str().into(),
            size: 6,
            modified: 0,
            status,
            error: String::new(),
            plugins: Vec::new(),
            retried: String::new(),
        };
        let old = Cache { files: vec![rec("Was32.dll", Format::Vst2, Status::Unsupported), rec("Fine.clap", Format::Clap, Status::Ok), rec("Bad.dll", Format::Vst2, Status::Error)], ..Cache::default() };
        let kept: Vec<String> = forget_now_loadable(old).files.iter().map(|f| f.path.clone()).collect();
        assert_eq!(kept.len(), 2);
        assert!(!kept.iter().any(|p| p.ends_with("Was32.dll")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A VST2 plugin built for Intel Macs only is listed as not supported on Apple silicon without being tried; a file
    /// that tells nothing is scanned as usual.
    #[cfg(feature = "vst2")]
    #[test]
    fn plugins_that_cannot_load_here_are_not_tried() {
        let d = std::env::temp_dir().join(format!("os_scan_unsupported_{}", std::process::id()));
        let bundle = d.join("Old.vst");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        let mut intel = 0xFEED_FACFu32.to_le_bytes().to_vec();
        intel.extend(os_vst2::CPU_X86_64.to_le_bytes());
        intel.extend([0; 32]);
        std::fs::write(bundle.join("Contents/MacOS/Old"), intel).unwrap();
        let r = scan_file(&bundle, Format::Vst2, TIMEOUT);
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            assert_eq!(r.status, Status::Unsupported);
            assert!(r.error.contains("Intel Macs only"), "{}", r.error);
        } else {
            assert_ne!(r.status, Status::Unsupported);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The processes a process started are found, and none of them shows a window (a console-less one here).
    #[cfg(windows)]
    #[test]
    fn a_scanner_s_family_is_found() {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd").args(["/c", "ping -n 4 127.0.0.1 >nul"]).creation_flags(0x0800_0000).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let f = win::family(c.id());
        assert!(f[0] == c.id() && f.len() >= 2, "{f:?}");
        assert!(!win::shows_a_window(&f));
        win::end(&f[1..]);
        let t = Instant::now();
        c.wait().unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "the child it waited for was ended");
    }

    /// A file that is not a plugin fails in this process without harm.
    #[test]
    fn a_broken_file_scans_as_an_error() {
        let p = std::env::temp_dir().join(format!("os_scan_broken_{}.clap", std::process::id()));
        std::fs::write(&p, b"not a plugin").unwrap();
        let r = scan_here(&p, Format::Clap);
        assert_eq!(r.status, Status::Error);
        let _ = std::fs::remove_file(p);
    }
}
