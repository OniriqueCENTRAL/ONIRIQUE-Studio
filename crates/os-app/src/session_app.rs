// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! FILE > ONIRIQUE Session...: the program that names a song's tracks and prepares its project, a program of its own.
//! It is told which window to float over (`ONIRIQUE_STUDIO_WINDOW`) and where to write the project to open
//! (`ONIRIQUE_STUDIO_OPEN`, a file with its path): the project opens here, after the question about unsaved changes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use crate::app::App;

pub const LABEL: &str = "ONIRIQUE Session...";
const EXE: &str = "ONIRIQUE Session.exe";

/// Session under way (`App::session_app`).
pub struct Running {
    child: Option<Child>,
    /// Where it writes the project to open.
    answer: PathBuf,
    looked: Instant,
}

/// Beside this program, else where its own installer puts it.
fn find(here: Option<&Path>, local: Option<&Path>) -> Option<PathBuf> {
    let places = [here.map(|d| d.join("ONIRIQUE Session").join(EXE)), local.map(|d| d.join("Programs").join("Onirique").join(EXE))];
    places.into_iter().flatten().find(|p| p.is_file())
}

impl App {
    pub fn open_session_app(&mut self) {
        if self.session_app.is_some() {
            return to_front();
        }
        let here = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from));
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let Some(exe) = find(here.as_deref(), local.as_deref()) else {
            self.state.message = Some("ONIRIQUE Session is not installed: its page is open in the browser".into());
            return self.open_web(crate::help_links::SESSION_URL);
        };
        let answer = std::env::temp_dir().join(format!("onirique-session-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&answer);
        let window = self.state.session.plugins.owner.to_string();
        match Command::new(&exe).env("ONIRIQUE_STUDIO_WINDOW", window).env("ONIRIQUE_STUDIO_OPEN", &answer).spawn() {
            Ok(child) => {
                self.session_app = Some(Running { child: Some(child), answer, looked: Instant::now() });
                self.state.message = Some("ONIRIQUE Session is opening...".into());
            }
            Err(e) => self.state.message = Some(format!("ONIRIQUE Session: {e}")),
        }
        self.invalidate();
    }

    /// Every tick, a look four times a second while Session is open: the project it made, and whether it closed.
    pub fn session_app_tick(&mut self) {
        let Some(run) = self.session_app.as_mut().filter(|r| r.looked.elapsed() > Duration::from_millis(250)) else { return };
        run.looked = Instant::now();
        // Asked before the file is read: what it wrote just before it closed is not missed.
        let closed = run.child.as_mut().is_none_or(|c| !matches!(c.try_wait(), Ok(None)));
        let project = std::fs::read_to_string(&run.answer).ok().map(|s| PathBuf::from(s.trim()));
        if project.is_some() {
            let _ = std::fs::remove_file(&run.answer);
        }
        if closed {
            self.session_app = None;
        }
        if let Some(p) = project.filter(|p| p.is_file() && crate::project_files::is_project(p)) {
            self.ask_discard("opening the prepared project", crate::dialog::Next::Open(p));
        }
    }
}

/// Session's window over the others, when it is open already.
fn to_front() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
        let title: Vec<u16> = "ONIRIQUE Session\0".encode_utf16().collect();
        // SAFETY: plain calls; the title is null-terminated and outlives them, and a null window is not used.
        unsafe {
            let w = FindWindowW(std::ptr::null(), title.as_ptr());
            if !w.is_null() {
                if IsIconic(w) != 0 {
                    ShowWindow(w, SW_RESTORE);
                }
                SetForegroundWindow(w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_found_and_its_project_opens() {
        let dir = std::env::temp_dir().join(format!("onirique-session-test-{}", std::process::id()));
        let own = dir.join("Programs").join("Onirique");
        std::fs::create_dir_all(&own).unwrap();
        assert_eq!(find(Some(&dir), Some(&dir)), None);
        std::fs::write(own.join(EXE), b"").unwrap();
        assert_eq!(find(Some(&dir), Some(&dir)), Some(own.join(EXE)));

        let mut a = App::new(None);
        let project = dir.join("Prepared.flp");
        a.save_to(project.clone());
        let mut a = App::new(None);
        let answer = dir.join("answer.txt");
        std::fs::write(&answer, project.to_string_lossy().as_bytes()).unwrap();
        // It closed right after it answered.
        a.session_app = Some(Running { child: None, answer: answer.clone(), looked: Instant::now().checked_sub(Duration::from_secs(1)).unwrap() });
        a.session_app_tick();
        assert_eq!(a.state.session.path.as_deref(), Some(project.as_path()), "{:?}", a.state.message);
        assert!(a.session_app.is_none() && !answer.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
