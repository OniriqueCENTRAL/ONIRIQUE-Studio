// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A song or a beat dropped in the playlist: its tempo and key (`os_dsp::music`: its file's name first, else its
//! sound, read on a thread). An empty project takes them; in one already begun, a tempo the name gives is offered and
//! a heard one is only told.

use std::path::Path;
use std::sync::mpsc::Receiver;

use os_dsp::music::Key;
use os_model::ScaleHighlight;

use crate::app::App;
use crate::control::command::Command;
use crate::dialog::{spans, Answer, Kind, Msg, Then};

/// Shorter sounds are not songs, seconds.
const SONG: f64 = 30.0;
/// The scales a key highlights (`os_model::SCALES`): major, natural minor.
const SCALE: [i32; 2] = [0, 10];

/// A song dropped, its sound being read.
pub struct Heard {
    rx: Receiver<(Option<f64>, Option<Key>)>,
    named: (Option<f64>, Option<Key>),
    clip: u32,
    /// The project held only this.
    alone: bool,
}

fn said(bpm: Option<f64>, key: Option<Key>) -> String {
    let b = bpm.map(|b| format!("{} BPM", (b * 100.0).round() / 100.0));
    b.into_iter().chain(key.map(|k| k.to_string())).collect::<Vec<_>>().join(", ")
}

impl App {
    /// The sound `path` was dropped as clip `i`.
    pub fn song_dropped(&mut self, path: &str, i: usize) {
        let s = &self.state;
        let clips = crate::edit::playlist::clips(&s.session);
        let Some(clip) = clips.get(i).map(|c| c.id.0) else { return };
        let secs = s.session.samples.wave(&s.session.settings, path).map_or(0.0, |w| w.secs());
        if secs < SONG {
            return;
        }
        let alone = clips.len() == 1 && s.session.project.patterns.iter().all(|p| p.notes.is_empty());
        let named = os_dsp::music::from_name(&Path::new(path).file_stem().unwrap_or_default().to_string_lossy());
        let (tx, rx) = std::sync::mpsc::channel();
        let file = crate::plugins::resolve_sample(&s.session.settings, path);
        let run = move || {
            let r = match os_engine::sample::load_shared(Path::new(&file)) {
                Ok(w) if named.0.is_none() || named.1.is_none() => os_dsp::music::analyse(&w.left, &w.right, w.rate),
                _ => (None, None),
            };
            let _ = tx.send(r);
            crate::wake_ui();
        };
        if std::thread::Builder::new().name("song".into()).spawn(run).is_ok() {
            self.song = Some(Heard { rx, named, clip, alone });
        }
    }

    pub fn song_tick(&mut self) {
        let Some(h) = &self.song else { return };
        let r = match h.rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => (None, None),
        };
        let Some(h) = self.song.take() else { return };
        let (bpm, key) = (h.named.0.or(r.0), h.named.1.or(r.1));
        if bpm.is_none() && key.is_none() {
            return;
        }
        let words = said(bpm, key);
        let sure = h.named.0.is_some();
        let now = self.state.tempo();
        let other = bpm.filter(|b| (b - now).abs() > 0.005);
        self.state.message = Some(match other {
            _ if h.alone => {
                self.song_take(bpm, key, h.clip);
                format!("{}{words}: the project is set to it", if sure { "" } else { "Sounds like " })
            }
            Some(b) if sure => {
                let t = spans(&["This sound is at ", &words, &format!(". The project is at {} BPM.", (now * 100.0).round() / 100.0)]);
                let then = Then::Song(b.to_bits(), key.map(|k| (k.root, k.minor)), h.clip);
                self.show_msg(Msg::new(Kind::Question, "Tempo", t, &[Answer::No, Answer::Yes], then).labelled(&["Keep the project's tempo", "Use the sound's"]));
                words
            }
            _ => format!("{}{words}", if sure { "" } else { "Sounds like " }),
        });
        self.invalidate();
    }

    /// The project takes the tempo and the key; clip `clip` keeps its whole sound.
    pub fn song_take(&mut self, bpm: Option<f64>, key: Option<Key>, clip: u32) {
        if let Some(k) = key {
            if !self.state.session.project.scale_highlight.unwrap_or_default().is_scale() {
                let h = ScaleHighlight { mode: SCALE[usize::from(k.minor)], root: i32::from(k.root) };
                crate::edit::notes::put_scale_highlight(&mut self.state.session, h);
            }
        }
        let Some(b) = bpm else { return };
        let mut cmds = vec![Command::SetTempo { bpm: b.clamp(10.0, 522.0) }];
        // The clip lasts as long as before in time.
        if let Some(c) = crate::edit::playlist::clips(&self.state.session).iter().find(|c| c.id.0 == clip) {
            let length = (f64::from(c.length) * b / self.state.tempo().max(1.0)).round() as u32;
            cmds.push(Command::SetClip { clip, position: None, track: None, length: Some(length.max(1)), muted: None });
        }
        if let Err(e) = crate::control_ui::command(&mut self.state, crate::control::command::TEMPO, None, cmds) {
            self.state.message = Some(e.to_string());
        }
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dropped(app: &mut App, name: &str) {
        let dir = std::env::temp_dir().join(format!("song-ui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join(name);
        let mut bytes = Vec::new();
        os_engine::wav::write_f32_stereo(&mut bytes, 8_000, &vec![0.0; 2 * 31 * 8_000]).unwrap();
        std::fs::write(&wav, &bytes).unwrap();
        let path = wav.to_string_lossy().into_owned();
        let i = crate::playlist::add_audio_clip(&mut app.state, &path, 0, 0).unwrap();
        app.song_dropped(&path, i);
        for _ in 0..500 {
            if app.song.is_none() { break }
            app.song_tick();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.song.is_none());
    }

    /// An empty project takes a dropped beat's tempo and key, its clip still whole; one begun is asked first.
    #[test]
    fn a_dropped_beat_sets_an_empty_project() {
        let mut app = App::new(None);
        dropped(&mut app, "NO LIFE 142BPM A MINOR.wav");
        assert_eq!(app.state.tempo(), 142.0);
        assert_eq!(app.state.session.project.scale_highlight, Some(ScaleHighlight { mode: 10, root: 9 }));
        assert!(app.state.message.as_deref().unwrap().starts_with("142 BPM, A minor"), "{:?}", app.state.message);
        let c = crate::edit::playlist::clips(&app.state.session)[0];
        let whole = (31.0 * 142.0 / 60.0 * f64::from(app.state.session.project.ppq)).round() as u32;
        assert!(c.length.abs_diff(whole) <= 1, "{} {whole}", c.length);
        dropped(&mut app, "x 90 bpm Cm.wav");
        assert_eq!(app.state.tempo(), 142.0, "asked, not taken");
        app.dialog_click(crate::dialog::DHit::Button(1));
        assert_eq!(app.state.tempo(), 90.0);
        assert_eq!(app.state.session.project.scale_highlight.unwrap().root, 9, "the project's key stays");
        dropped(&mut app, "voice.wav");
        assert!(app.state.dialogs.is_empty() && app.state.tempo() == 90.0);
    }
}
