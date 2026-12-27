// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! FILE ▸ Export for release...: the master, the instrumental, the a cappella and the separate tracks of a song, in one
//! go, in a folder of their own, and the master to ONIRIQUE CLOUD. The window asks which tracks are voices, guessed
//! from their names and microphones. All the files start with the song.

use std::collections::BTreeSet;
use std::path::PathBuf;

use os_model::{ChannelKind, Clip, ClipSource};

use crate::app::{App, State, Win};
use crate::edit::playlist::{clips, track_name, track_on};
use crate::playlist::{file_safe, Part};

pub const LABEL: &str = "Export for release...";
/// 24-bit (`export::WAV_DEPTHS`), 44.1 kHz.
pub const DEPTH: usize = 1;
pub const RATE: u32 = 44_100;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RelAct {
    /// One of `MAKES`.
    Make(usize),
    /// Playlist track `.0` is a voice, or not.
    Voice(u16),
    Export,
}

/// What it makes: the button, its hint.
pub const MAKES: [(&str, &str); 5] = [
    ("Master", "The whole song"),
    ("Instrumental", "The song without the voices"),
    ("A cappella", "The voices alone"),
    ("Tracks", "Every track alone, in a folder"),
    ("CLOUD", "The master goes to ONIRIQUE CLOUD, with its listening link"),
];
const CLOUD: usize = 4;

pub struct ReleaseUi {
    pub pos: (f32, f32),
    pub makes: [bool; 5],
    pub voices: BTreeSet<u16>,
    /// How far the list of tracks is scrolled, in rows.
    pub scroll: usize,
}

impl Default for ReleaseUi {
    fn default() -> ReleaseUi {
        ReleaseUi { pos: (180.0, 110.0), makes: [true, true, true, true, false], voices: BTreeSet::new(), scroll: 0 }
    }
}

/// A release being written (`App::release`): the master's file, and whether it goes to CLOUD.
pub struct Release {
    dir: PathBuf,
    title: String,
    master: Option<PathBuf>,
}

/// The song's name: the project's title, else its file's.
pub fn title(s: &State) -> String {
    let file = s.session.path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().into_owned());
    s.session.project.info.title.clone().filter(|t| !t.trim().is_empty()).or(file).unwrap_or_else(|| "Untitled".into())
}

/// What plays: the clips heard of the arrangement.
fn audible(s: &State) -> Vec<Clip> {
    clips(&s.session).iter().filter(|c| !c.muted && track_on(&s.session, c.track)).copied().collect()
}

fn is_automation(s: &State, c: &Clip) -> bool {
    matches!(c.source, ClipSource::Channel(ch) if s.session.project.channel(ch).is_some_and(|c| c.kind == ChannelKind::Automation))
}

/// The tracks that make sound, top to bottom.
pub fn tracks(s: &State) -> Vec<u16> {
    audible(s).iter().filter(|c| !is_automation(s, c)).map(|c| c.track).collect::<BTreeSet<_>>().into_iter().collect()
}

/// The tracks that look like voices: named so, they or the mixer track they play through, or through one that has a
/// microphone.
fn guess(s: &State) -> BTreeSet<u16> {
    const WORDS: [&str; 16] = ["voice", "voix", "vocal", "vox", "lead", "adlib", "ad lib", "ad-lib", "back", "double", "couplet", "refrain", "verse", "hook", "chant", "acap"];
    let on = tracks(s);
    let named = |n: &str| WORDS.iter().any(|w| n.to_lowercase().contains(w));
    // Of a pattern the name says little: a synth is a lead too.
    let recorded = |t: u16| audible(s).iter().any(|c| c.track == t && matches!(c.source, ClipSource::Channel(_)));
    on.iter()
        .zip(crate::lune::heard(s, &on))
        .filter(|&(&t, _)| recorded(t))
        .filter(|(t, m)| {
            let mixer = match m {
                crate::lune::Heard::On(n) if *n != 0 => crate::edit::mixer::track(&s.session, *n),
                _ => None,
            };
            named(&track_name(&s.session, **t)) || mixer.is_some_and(|m| m.audio_in >= 0 || m.name.as_deref().is_some_and(named))
        })
        .map(|(t, _)| *t)
        .collect()
}

/// The files to write. Automation clips go with every one of them.
fn parts(s: &State) -> Vec<Part> {
    let all = audible(s);
    let r = &s.release;
    let Some(end) = all.iter().map(|c| c.end()).max() else { return Vec::new() };
    let moves: Vec<u16> = all.iter().filter(|c| is_automation(s, c)).map(|c| c.track).collect();
    let on = tracks(s);
    let song = file_safe(&title(s));
    let with = |t: Vec<u16>, name: String| (!t.is_empty()).then(|| Part { tracks: t.into_iter().chain(moves.iter().copied()).collect(), name, end, ring: true, dry: false });
    let (voices, music): (Vec<u16>, Vec<u16>) = on.iter().partition(|t| r.voices.contains(t));
    let mut out = Vec::new();
    out.extend(with(on.clone(), format!("{song} (Master)")).filter(|_| r.makes[0] || r.makes[CLOUD]));
    // Without a voice, the instrumental is the master.
    out.extend(with(music, format!("{song} (Instrumental)")).filter(|_| r.makes[1] && !voices.is_empty()));
    out.extend(with(voices, format!("{song} (A cappella)")).filter(|_| r.makes[2]));
    if r.makes[3] {
        let folder = os_ui::lang::tr("Tracks").into_owned();
        out.extend(on.iter().enumerate().filter_map(|(i, &t)| with(vec![t], format!("{folder}/{:02} {}", i + 1, file_safe(&track_name(&s.session, t))))));
    }
    out
}

impl App {
    /// The window, with the voices guessed; `cloud`: for the master alone, to CLOUD.
    pub fn release_open(&mut self, cloud: bool) {
        let s = &mut self.state;
        s.release.voices = guess(s);
        s.release.scroll = 0;
        s.release.makes = if cloud { [false, false, false, false, true] } else { [true, true, true, true, false] };
        if !s.shown(Win::Release) {
            self.act(crate::app::Action::ToggleWin(Win::Release));
        }
        self.state.raise(Win::Release);
        self.invalidate();
    }

    pub fn release_act(&mut self, a: RelAct) {
        let r = &mut self.state.release;
        match a {
            RelAct::Make(i) => r.makes[i] = !r.makes[i],
            RelAct::Voice(t) => {
                if !r.voices.remove(&t) {
                    r.voices.insert(t);
                }
            }
            RelAct::Export => {
                if self.state.session.export.is_some() {
                    self.state.message = Some("Export: another render is running".into());
                } else if parts(&self.state).is_empty() {
                    self.state.message = Some("Export: nothing to export".into());
                } else {
                    let start = crate::playlist::render_dir(&self.state);
                    let dlg = crate::filedlg::FileDlg::new(crate::filedlg::Mode::Folder, "Where the release goes", "release", crate::dialog::Then::Release).start(start.is_dir().then_some(start.as_path()));
                    self.file_dialog(dlg);
                }
            }
        }
        self.invalidate();
    }

    /// The wheel over the list of tracks: true when it was over the window.
    pub fn release_wheel(&mut self, dy: f32) -> bool {
        let over = self.top_hit(self.mouse.0, self.mouse.1).and_then(|h| h.win) == Some(Win::Release);
        if over {
            let last = tracks(&self.state).len().saturating_sub(crate::views::release::ROWS);
            let at = &mut self.state.release.scroll;
            *at = if dy > 0.0 { at.saturating_sub(1) } else { (*at + 1).min(last) };
            self.invalidate();
        }
        over
    }

    /// The folder chosen: a new one in it takes the files.
    pub fn release_export(&mut self, into: PathBuf) {
        let s = &self.state;
        let (title, todo) = (title(s), parts(s));
        let name = file_safe(&title);
        let dir = (1..).map(|n| into.join(if n == 1 { name.clone() } else { format!("{name} {n}") })).find(|d| !d.exists()).unwrap_or(into);
        let inner = todo.iter().filter_map(|p| p.name.split_once('/')).map(|p| dir.join(p.0)).next();
        if let Err(e) = std::fs::create_dir_all(inner.as_ref().unwrap_or(&dir)) {
            self.state.message = Some(format!("Export: {e}"));
            return;
        }
        let master = s.release.makes[CLOUD].then(|| dir.join(format!("{name} (Master).wav")));
        self.release = Some(Release { dir: dir.clone(), title, master });
        self.state.hide(Win::Release);
        let heard = audible(&self.state);
        self.state.message = Some(crate::playlist::start_parts(self, todo, heard, dir));
        self.invalidate();
    }

    /// All its files are written.
    pub fn release_done(&mut self, r: Release, files: usize) -> String {
        if !cfg!(test) {
            crate::theme_library::show_in_folder(&r.dir);
        }
        if let Some(file) = r.master {
            let said = self.cloud_send(file, r.title);
            self.state.message = Some(said.clone());
            return said;
        }
        format!("Release exported: {files} files in {}", r.dir.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song with a voice, a beat and an automation: four files and two tracks, the voice in its own, the automation
    /// in all of them.
    #[test]
    fn a_release_in_one_go() {
        let mut app = App::new(None);
        let dir = std::env::temp_dir().join(format!("release-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (k, name, level) in [(0u16, "Prod", 0.25f32), (1, "Lead voix", 0.5)] {
            let path = dir.join(format!("{name}.wav"));
            os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&path).unwrap(), 44_100, &vec![level; 44_100 * 2]).unwrap();
            crate::edit::playlist::add_audio_clip_on(&mut app.state.session, &path.to_string_lossy(), k, 0, None, None).unwrap();
            crate::edit::playlist::arr_mut(&mut app.state.session).tracks[usize::from(k)].name = Some(name.into());
        }
        app.state.session.project.get_mut().info.title = Some("Nuit: blanche".into());
        app.release_open(false);
        assert!(app.state.shown(Win::Release));
        assert_eq!(app.state.release.voices, BTreeSet::from([1]));
        let names = |app: &App| parts(&app.state).into_iter().map(|p| (p.name, p.tracks)).collect::<Vec<_>>();
        assert_eq!(names(&app).len(), 5);
        assert_eq!(names(&app)[1], ("Nuit_ blanche (Instrumental)".into(), vec![0]));
        assert_eq!(names(&app)[4], ("Tracks/02 Lead voix".into(), vec![1]));
        app.release_export(dir.clone());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while (app.state.session.export.is_some() || app.playlist_render.is_some()) && std::time::Instant::now() < until {
            app.export_tick();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let out = dir.join("Nuit_ blanche");
        let level = |f: &str| {
            let s = os_engine::sample::load(&out.join(f)).unwrap();
            assert_eq!(s.rate, RATE);
            s.left[20_000]
        };
        let (master, music, voice) = (level("Nuit_ blanche (Master).wav"), level("Nuit_ blanche (Instrumental).wav"), level("Nuit_ blanche (A cappella).wav"));
        assert!((voice / music - 2.0).abs() < 0.01 && (master - voice - music).abs() < 0.001, "{master} {music} {voice}");
        assert!((level("Tracks/01 Prod.wav") - music).abs() < 0.001);
        // Again: another folder, never over the first.
        app.release_open(false);
        app.release_export(dir.clone());
        assert!(dir.join("Nuit_ blanche 2").is_dir());
        app.state.session.transport.abort_export();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while (app.state.session.export.is_some() || app.playlist_render.is_some()) && std::time::Instant::now() < until {
            app.export_tick();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
