// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A session exported as AAF (`crate::aaf`) opened as a new project: a track of the arranger and a mixer track for each
//! of its tracks, its clips where they were with their fades, and the notes and the tempo of the MIDI file beside it.
//! That is how a LUNA session comes in: its own files are encrypted.

use std::path::{Path, PathBuf};

use os_model::{ClipSource, MixerTrack};

use crate::aaf::Track;
use crate::app::App;
use crate::dialog::{spans, Kind, Then};
use crate::edit::playlist as ed;

pub const EXT: &str = "aaf";
pub const LABEL: &str = "LUNA session (exported as AAF)...";
const TITLE: &str = "Open session";
/// Fine enough for the bars; what is left of a clip's place goes into where it starts in its file.
const PPQ: u16 = 960;

pub fn dialog(app: &mut App) {
    use crate::filedlg::{FileDlg, Mode};
    app.file_dialog(FileDlg::new(Mode::Open, "Open an exported session", "exported session", Then::OpenProject).filter("Exported session", &[EXT]));
}

/// Whether `path` is a LUNA session, which only LUNA reads: says how to get it out of there.
pub fn is_luna(app: &mut App, path: &Path) -> bool {
    let luna = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("luna"));
    if luna {
        app.tell(Kind::Info, TITLE, spans(&["LUNA encrypts its sessions: only LUNA can read ", &shown(path), ".\n\nIn LUNA, choose File > Export Session, then open the .aaf file it writes here."]));
    }
    luna
}

fn shown(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The MIDI file exported with the session: of the same name, else the only one there.
fn midi_beside(path: &Path) -> Option<os_smf::Smf> {
    let same = path.with_extension("mid");
    let file = if same.is_file() {
        same
    } else {
        let mut all = std::fs::read_dir(path.parent()?).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mid")));
        all.next().filter(|_| all.next().is_none())?
    };
    os_smf::read(&std::fs::read(file).ok()?).ok()
}

pub fn open(app: &mut App, path: &Path) {
    match std::fs::read(path).map_err(|e| e.to_string()).and_then(crate::aaf::read) {
        Ok(tracks) => set_up(app, path, &tracks),
        Err(e) => app.tell(Kind::Warning, TITLE, spans(&["Could not open ", &shown(path), &format!(": {e}.")])),
    }
}

/// A new project of `tracks`, the session of file `path`.
fn set_up(app: &mut App, path: &Path, tracks: &[Track]) {
    let notes = midi_beside(path).map(|f| crate::midi_file::per_track(&f, PPQ));
    let (tempo, changes, notes) = notes.map_or((120.0, false, Vec::new()), |n| (n.tempo.unwrap_or(120.0), n.changes, n.tracks));
    let beside = path.parent().unwrap_or(Path::new("."));

    app.leave_project();
    let s = &mut app.state;
    let mut p = crate::projects::empty_project(&crate::settings_file::store());
    (p.ppq, p.tempo) = (PPQ, Some(tempo));
    // The hidden last track is routed nowhere.
    let inserts = (tracks.len() + notes.len()).max(16) as u16;
    p.mixer = (0..inserts + 2).map(MixerTrack::new).collect();
    p.mixer.last_mut().expect("not empty").routes.clear();
    let names = tracks.iter().map(|t| &t.name).chain(notes.iter().map(|n| &n.0));
    for (m, name) in p.mixer[1..].iter_mut().zip(names.clone()) {
        m.name = Some(name.clone());
    }
    let names: Vec<String> = names.cloned().collect();
    s.session.project = crate::locked::Locked::new(p);
    crate::project_info_ui::created(s);
    (s.session.file, s.session.path) = (None, None);
    s.set_tempo(tempo);
    s.set_pattern(1);
    s.set_song_mode(true);
    s.session.control.event(&crate::control::By::User, "opened", "New project", Vec::new());
    crate::playlist::load_view(s);
    for (row, name) in ed::arr_mut(&mut s.session).tracks.iter_mut().zip(names) {
        row.name = Some(name);
    }

    let per_sec = tempo / 60.0 * f64::from(PPQ);
    let mut missing: Vec<String> = Vec::new();
    let mut clips = 0;
    let mut found: std::collections::HashMap<String, Option<PathBuf>> = Default::default();
    for (row, t) in (0u16..).zip(tracks) {
        let mut channels: Vec<(&str, ClipSource)> = Vec::new();
        for c in &t.clips {
            let start = (c.start * per_sec).round() as u32;
            let (known, ses) = (channels.iter().find(|x| x.0 == c.file).map(|x| x.1), &mut s.session);
            let i = match known {
                Some(src) => Some(ed::place_in(ses, src, row, start, None)),
                None => found.entry(c.file.clone()).or_insert_with(|| crate::aaf::find(&c.file, beside)).as_ref().and_then(|f| ed::add_audio_clip_on(ses, &f.to_string_lossy(), row, start, Some(row + 1), None)),
            };
            let Some(i) = i else {
                let name = c.file.rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or(&c.name).to_string();
                if !missing.contains(&name) {
                    missing.push(name);
                }
                continue;
            };
            let clip = &mut ed::arr_mut(ses).clips[i];
            if known.is_none() {
                channels.push((&c.file, clip.source));
            }
            // The rounding of its place, heard nowhere: it starts as much earlier or later in its file.
            let from = (c.from + f64::from(start) / per_sec - c.start).max(0.0);
            clip.length = (((c.start + c.len) * per_sec).round() as u32).saturating_sub(start).max(1);
            clip.window = Some((from * 1000.0, (from + f64::from(clip.length) / per_sec) * 1000.0));
            clip.set_fade_in(Some((c.fade_in as f32 * 1000.0, 0.0)));
            clip.set_fade_out(Some((c.fade_out as f32 * 1000.0, 0.0)));
            clips += 1;
        }
    }
    let audio = tracks.len() as u16;
    let instruments = notes.len();
    for (k, (name, imp)) in (0u16..).zip(notes) {
        crate::midi_file::place_track(s, imp, &name, k + 1, audio + k + 1);
        ed::place_in(&mut s.session, ClipSource::Pattern(k + 1), audio + k, 0, None);
    }
    s.set_pattern(1);
    ed::arr_mut(&mut s.session).clips.sort_by_key(|c| c.position);
    s.session.dirty = true;
    let plural = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    s.message = Some(format!("Opened {}: {}, {}, {}", shown(path), plural(tracks.len(), "audio track"), plural(clips, "clip"), plural(instruments, "instrument track")));
    app.invalidate();
    let mut said = String::new();
    if !missing.is_empty() {
        let n = missing.len();
        missing.truncate(12);
        said = format!("{} could not be found or read, and their clips are left out:\n{}{}\n\nPut the audio files beside the .aaf file, then open it again.", plural(n, "audio file"), missing.join("\n"), if n > 12 { "\n..." } else { "" });
    }
    if changes {
        said = format!("{said}{}The session changes tempo: its audio is in place, but the notes follow its first tempo.", if said.is_empty() { "" } else { "\n\n" });
    }
    if !said.is_empty() {
        app.tell(Kind::Info, TITLE, spans(&[&said]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session of an audio track and a MIDI file: its clips play what they did, to the sample.
    #[test]
    fn a_session_opens_as_it_was() {
        let dir = std::env::temp_dir().join(format!("onirique-aaf-ui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut wav = b"RIFF\x24\x77\x01\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\x80\xbb\0\0\x01\0\x08\0data\0\x77\x01\0".to_vec();
        wav.resize(wav.len() + 96_000, 90);
        std::fs::write(dir.join("Voix.wav"), wav).unwrap();
        let ev = |tick: u32, kind| os_smf::Event { tick, kind };
        use os_smf::Kind as K;
        let track = |events| os_smf::Track { events };
        let smf = os_smf::Smf {
            format: 1,
            ppq: 480,
            tracks: vec![
                track(vec![ev(0, K::Tempo(os_smf::tempo_of_bpm(140.0)))]),
                track(vec![ev(0, K::TrackName("Piano".into())), ev(480, K::NoteOn { channel: 0, key: 60, velocity: 100 }), ev(960, K::NoteOff { channel: 0, key: 60, velocity: 0 })]),
            ],
        };
        std::fs::write(dir.join("Session.mid"), os_smf::write(&smf)).unwrap();
        let mut a = App::new(None);
        let clip = |file: &str, start: f64, from: f64, fade_in: f64| crate::aaf::Clip { file: format!("file:///D:/Autre%20PC/{file}"), start, len: 0.5, from, fade_in, ..Default::default() };
        let lead = Track { name: "LEAD".into(), clips: vec![clip("Voix.wav", 0.7, 0.25, 0.1), clip("Perdu.wav", 1.0, 0.0, 0.0), clip("Voix.wav", 1.2345, 0.5, 0.0)] };
        set_up(&mut a, &dir.join("Session.aaf"), &[lead]);
        assert_eq!(a.state.message.as_deref(), Some("Opened Session.aaf: 1 audio track, 2 clips, 1 instrument track"));
        let p = &a.state.session.project;
        assert_eq!((p.tempo, p.ppq), (Some(140.0), PPQ));
        assert_eq!([1, 2].map(|k| p.mixer[k].name.clone().unwrap()), ["LEAD", "Piano"]);
        let arr = p.arrangement().unwrap();
        assert_eq!([0, 1].map(|k| arr.tracks[k].name.clone().unwrap()), ["LEAD", "Piano"]);
        // 0.7 s at 140: tick 1568, from 0.25 s on; then 1.2345 s, between two ticks.
        let of = |k: usize| arr.clips.iter().filter(|c| c.track == 0).nth(k).copied().unwrap();
        assert_eq!((of(0).position, of(0).fade_in().map(|f| f.0)), (1568, Some(100.0)));
        assert!((of(0).window.unwrap().0 - 250.0).abs() < 1e-6);
        let (place, from) = (f64::from(of(1).position) / 2240.0, of(1).window.unwrap().0 / 1000.0);
        assert!((place - from - 0.7345).abs() < 1e-9, "{place} {from}");
        let n = &p.patterns[0].notes;
        assert_eq!((n.len(), n[0].position, n[0].length, n[0].key), (1, 960, 960, 60));
        assert_eq!(p.channels.iter().map(|c| c.mixer_track).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(arr.clips.iter().filter(|c| c.track == 1).count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
