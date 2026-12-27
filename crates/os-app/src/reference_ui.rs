// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The REF button by the output's loudness: the reference track in place of the mix, as loud as it
//! (`crate::reference`). The project keeps its file.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

use crate::app::{App, State};
use crate::control::command::Region;
use crate::dialog::Then;
use crate::playlist::{Cmd, PItem};
use crate::reference::{Choice, Sound};

pub const LABEL: &str = "Reference track";
pub const CHOOSE: &str = "Choose the reference track...";
const REMOVE: &str = "Remove the reference track";

#[derive(Default)]
pub struct RefUi {
    /// The file loaded, or being loaded.
    path: String,
    loading: Option<mpsc::Receiver<Result<Sound, String>>>,
    choice: Choice,
}

/// Whether the button is lit, and what the mouse reads on it.
pub fn button(s: &State) -> (bool, String) {
    let name = Path::new(&s.reference.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match (&s.reference.choice, name) {
        (_, n) if n.is_empty() => (false, "Reference: choose a finished song to compare your mix with".into()),
        (Choice { on: true, .. }, n) => (true, format!("Hearing the reference {n}, as loud as your mix: click for your mix")),
        (_, n) => (false, format!("Hear the reference {n}, as loud as your mix (right-click for another)")),
    }
}

/// There is one to compare with.
pub fn chosen(s: &State) -> bool {
    !s.reference.path.is_empty()
}

impl App {
    pub fn reference_press(&mut self, right: bool) {
        if !chosen(&self.state) {
            return self.reference_choose();
        }
        if right {
            return crate::lune_tracks::popup(self, vec![PItem::head(LABEL), PItem::new(CHOOSE, Cmd::Reference(true)), PItem::new(REMOVE, Cmd::Reference(false))]);
        }
        self.reference_on(!self.state.reference.choice.on);
    }

    fn reference_on(&mut self, on: bool) {
        let r = &mut self.state.reference;
        r.choice.on = on && r.choice.sound.is_some();
        let c = r.choice.clone();
        self.state.message = match (on, &r.loading, c.on) {
            (true, Some(_), _) => Some("Reference: still loading".into()),
            (true, None, false) => Some("Reference: the file could not be read".into()),
            _ => None,
        };
        self.state.session.transport.set_reference(c);
        self.invalidate();
    }

    pub fn reference_choose(&mut self) {
        let dlg = crate::filedlg::FileDlg::new(crate::filedlg::Mode::Open, LABEL, "reference", Then::Reference).filter("Audio (*.wav, *.mp3, *.flac, *.ogg, *.aif)", &["wav", "mp3", "flac", "ogg", "aif", "aiff"]);
        self.file_dialog(dlg);
    }

    /// The file chosen, or none any more.
    pub fn reference_file(&mut self, file: Option<PathBuf>) {
        let path = file.map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        crate::control_ui::edit(&mut self.state, LABEL, Region::Settings, |s| os_session::projects::set_reference(&mut s.session, path));
        self.state.session.dirty = true;
    }

    /// Every tick: the project's reference is loaded, off the window's thread.
    pub fn reference_tick(&mut self) {
        let want = &self.state.session.project.reference;
        if *want != self.state.reference.path {
            let (path, tx) = (want.clone(), mpsc::channel());
            self.state.reference = RefUi { path: path.clone(), ..Default::default() };
            self.reference_on(false);
            if !path.is_empty() {
                self.state.reference.loading = Some(tx.1);
                let rate = crate::device::rate().unwrap_or(48_000);
                std::thread::spawn(move || tx.0.send(crate::reference::load(Path::new(&path), rate)));
            }
        }
        let Some(done) = self.state.reference.loading.as_ref().and_then(|l| l.try_recv().ok()) else { return };
        self.state.reference.loading = None;
        match done {
            Ok(sound) => {
                let loud = sound.reading.integrated;
                self.state.reference.choice = Choice { sound: Some(Arc::new(sound)), on: false };
                self.reference_on(false);
                self.state.message = Some(format!("Reference ready ({loud:.1} LUFS): REF switches between it and your mix"));
            }
            Err(e) => self.state.message = Some(format!("Reference: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_is_loaded_kept_and_removed() {
        let mut app = App::new(None);
        let path = std::env::temp_dir().join(format!("reference-{}.wav", std::process::id()));
        os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&path).unwrap(), 44_100, &vec![0.2; 44_100 * 2]).unwrap();
        app.reference_file(Some(path.clone()));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.state.reference.choice.sound.is_none() && std::time::Instant::now() < until {
            app.reference_tick();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.reference_press(false);
        assert!(button(&app.state).0);
        app.reference_press(false);
        assert!(!button(&app.state).0);
        crate::history_ui::undo(&mut app.state);
        app.reference_tick();
        assert!(!chosen(&app.state));
        let _ = std::fs::remove_file(path);
    }
}
