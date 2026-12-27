// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Plugins that work through ARA (Melodyne, VocAlign): which they are, and the clips each is told of (`os_host::ara`).
//! An effect whose state starts as one of theirs plays the audio clips of its mixer track in their place; its edits are
//! in that state, so the project, an undo and a copy of the slot carry them.

use std::collections::HashMap;
use std::sync::Arc;

use os_host::ara::{Doc, Region, Request, Shape, Source, State};
use os_host::Descriptor;
use os_model::{Channel, ChannelKind, Clip, ClipSource, SampleFx};

use crate::edit::playlist as pl;
use crate::session::Session;

/// Those scanned before the scan told (a new scan opens every plugin again): how their names start.
const KNOWN: [&str; 14] = [
    "Melodyne", "Tonalic", "VocAlign", "RePitch", "Revoice Pro", "SpectraLayers", "Acoustica", "Auto-Align 2", "DynAssist", "VoiceAssist", "MTrackAlign",
    "Synthesizer V", "WaveLab", "Auto-Tune Pro",
];

/// Whether the plugin works through ARA.
pub fn works(d: &Descriptor) -> bool {
    d.format == os_host::Format::Vst3 && (d.features.iter().any(|f| f == os_host::ara::FEATURE) || KNOWN.iter().any(|k| d.name.starts_with(k)))
}

/// The state an effect starts from to work through ARA.
pub fn new_state() -> Vec<u8> {
    State::default().to_bytes()
}

/// What an instance was last told.
#[derive(Default)]
pub struct Told {
    plan: Option<Plan>,
    sources: HashMap<String, Arc<Source>>,
    requests: Vec<Request>,
}

impl Told {
    pub fn asked(&mut self, r: Vec<Request>) {
        self.requests.extend(r);
    }
}

/// A document whose files are not read yet: worked out on every tick.
#[derive(Clone, PartialEq)]
struct Plan {
    name: String,
    tempo: f64,
    signature: (i32, i32),
    /// Every file of the track: a muted clip keeps its edits.
    files: Vec<String>,
    parts: Vec<Part>,
}

/// A region and its file.
#[derive(Clone, PartialEq)]
struct Part {
    file: String,
    key: u64,
    start: f64,
    len: f64,
    from: f64,
    shape: Shape,
}

/// The instance's name for clip `c`, the `i`th.
pub fn key(i: usize, c: &Clip) -> u64 {
    if c.id.0 != 0 { u64::from(c.id.0) } else { 1 << 32 | i as u64 }
}

/// Whether clip `c` of channel `ch` plays its file as it is: a plugin that reads the file itself can take its place.
pub fn as_is(s: &Session, ch: &Channel, c: &Clip) -> bool {
    let (rate, reversed) = pl::clip_rate(s, c);
    let same_speed = (rate / (pl::secs_per_tick(s) * 1000.0) - 1.0).abs() < 1e-6;
    let main = ch.misc.main_pitch.then(|| i32::from(s.project.main_pitch.unwrap_or(0)));
    let pitch = f64::from(os_engine::laws::channel_pitch(f64::from(ch.pitch_cents), ch.misc.fine, ch.misc.root, main)) + 6000.0;
    same_speed && !reversed && c.pitch_cents() == 0 && pitch == 0.0 && ch.sound.stretch[1] == 0 && ch.sound.fx == SampleFx::default() && !ch.envelopes.iter().any(|e| e.enabled)
}

/// The channel of audio clip `c`.
pub fn channel_of<'a>(s: &'a Session, c: &Clip) -> Option<&'a Channel> {
    let ClipSource::Channel(ch) = c.source else { return None };
    pl::channel_of(s, ch).filter(|ch| ch.kind == ChannelKind::AudioClip && ch.sample_path.is_some())
}

/// The clips an instance on mixer track `track` plays.
fn plan(s: &Session, track: u16) -> Plan {
    let p = &s.project;
    let secs = pl::secs_per_tick(s);
    let clips = p.arrangement().map(|a| a.clips.as_slice()).unwrap_or_default();
    let on = |c: &Clip| !c.muted && p.arrangement().and_then(|a| a.tracks.get(usize::from(c.track))).is_none_or(|t| t.enabled);
    let mine = |c: &Clip| channel_of(s, c).filter(|ch| ch.enabled && ch.mixer_track == track && on(c));
    let file = |ch: &Channel| crate::plugins::resolve_sample(&s.settings, ch.sample_path.as_deref().unwrap_or_default());
    let mut files: Vec<String> = p.channels.iter().filter(|ch| ch.kind == ChannelKind::AudioClip && ch.mixer_track == track && ch.sample_path.is_some()).map(file).collect();
    files.sort();
    files.dedup();
    // A frozen track plays its render, which this plugin already played in.
    let frozen = crate::edit::mixer::track(s, track).is_some_and(|m| m.lune.frozen != 0);
    let mut parts = Vec::new();
    if !frozen && clips.iter().any(|c| mine(c).is_some()) {
        let fades = os_model::crossfade::playing(p, clips, s.tempo());
        for (i, (c, &(fade_in, fade_out))) in clips.iter().zip(&fades).enumerate() {
            let Some(ch) = mine(c).filter(|ch| as_is(s, ch, c)) else { continue };
            let gain = os_engine::laws::channel_gain(ch.volume) * f64::from(os_dsp::level::audio_clip_level()) * f64::from(c.gain());
            let pan = os_engine::laws::channel_pan_law(ch.pan + f64::from(c.clip_pan()), os_engine::laws::PanLaw::from_event(p.panning_law));
            let fade = |f: Option<(f32, f32)>| f.map_or((0.0, 0.0), |(ms, t)| (f64::from(ms) / 1000.0, f64::from(t)));
            parts.push(Part {
                file: file(ch),
                key: key(i, c),
                start: f64::from(c.position) * secs,
                len: f64::from(c.length) * secs,
                from: c.window.map_or(0.0, |w| w.0.max(0.0) / 1000.0),
                shape: Shape { gain: [(gain * pan.0) as f32, (gain * pan.1) as f32], fade_in: fade(fade_in), fade_out: fade(fade_out) },
            });
        }
    }
    parts.sort_by(|a, b| a.start.total_cmp(&b.start));
    apart(&mut parts);
    let (numerator, denominator) = p.signature().unwrap_or((4, 4));
    Plan { name: crate::edit::mixer::name(s, track), tempo: s.project.tick_tempo(s.tempo()), signature: (i32::from(numerator), i32::from(denominator)), files, parts }
}

/// shortcut: two clips over each other change over in the middle, in 5 ms: the plugin plays their sum. Render each clip
/// on its own instance should crossfades between edited takes be missed.
fn apart(parts: &mut Vec<Part>) {
    const TURN: (f64, f64) = (0.005, 0.0);
    for i in 1..parts.len() {
        let (a, b) = parts.split_at_mut(i);
        let (a, b) = (&mut a[i - 1], &mut b[0]);
        let end = a.start + a.len;
        if end <= b.start {
            continue;
        }
        let cut = (b.start + end.min(b.start + b.len)) / 2.0;
        (a.len, a.shape.fade_out) = (cut - a.start, TURN);
        let late = cut - b.start;
        (b.start, b.len, b.from, b.shape.fade_in) = (cut, b.len - late, b.from + late, TURN);
    }
    parts.retain(|p| p.len > 0.0);
}

/// Every tick: each instance is told of its track's clips when they changed.
pub fn follow(s: &mut Session) {
    let keys: Vec<usize> = s.plugins.hosted.iter().filter(|(_, h)| h.ara.is_some()).map(|(&k, _)| k).collect();
    for k in keys {
        let Some((track, _)) = crate::plugins::fx_of(k) else { continue };
        let plan = plan(s, track);
        let Some(h) = s.plugins.hosted.get_mut(&k) else { continue };
        let Some(told) = h.ara.as_mut().filter(|t| t.plan.as_ref() != Some(&plan)) else { continue };
        let mut doc = Doc { name: plan.name.clone(), tempo: plan.tempo, signature: plan.signature, sources: Vec::new(), regions: Vec::new(), missing: false };
        let mut sources = HashMap::new();
        for file in &plan.files {
            let source = told.sources.get(file).cloned().or_else(|| {
                let path = std::path::Path::new(file);
                let audio = os_engine::sample::load_shared(path).ok()?;
                Some(Arc::new(Source::new(path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), audio)))
            });
            let Some(source) = source else {
                doc.missing = true;
                continue;
            };
            // Two files of one sound are one to the plugin.
            let source = doc.sources.iter().find(|s| **s == source).cloned().unwrap_or(source);
            if !doc.sources.contains(&source) {
                doc.sources.push(source.clone());
            }
            sources.insert(file.clone(), source);
        }
        for p in &plan.parts {
            let Some(source) = sources.get(&p.file) else { continue };
            let len = p.len.min(source.audio.frames() as f64 / f64::from(source.audio.rate.max(1)) - p.from);
            if len > 0.0 {
                doc.regions.push(Region { key: p.key, source: source.clone(), start: p.start, len, from: p.from, shape: p.shape });
            }
        }
        // Busy with a block: on the next tick.
        let Some(mut i) = h.lock_between_blocks() else { continue };
        i.ara_sync(&doc);
        drop(i);
        if let Some(told) = &mut h.ara {
            (told.plan, told.sources) = (Some(plan), sources);
        }
    }
}

/// What the plugins asked for since the last call; edits made in them count as the project's.
pub fn requests(s: &mut Session) -> Vec<Request> {
    let mut out = Vec::new();
    let mut edited = Vec::new();
    for (&k, h) in &mut s.plugins.hosted {
        for r in h.ara.as_mut().map(|t| std::mem::take(&mut t.requests)).unwrap_or_default() {
            match r {
                Request::Edited => edited.push(k),
                r => out.push(r),
            }
        }
    }
    s.dirty |= !edited.is_empty();
    edited.into_iter().for_each(|k| s.plugins.mark_edited(k));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(key: u64, start: f64, len: f64) -> Part {
        Part { file: String::new(), key, start, len, from: 1.0, shape: Shape { gain: [1.0; 2], fade_in: (0.0, 0.0), fade_out: (0.0, 0.0) } }
    }

    /// Two takes over each other change over in the middle; one inside another ends it there.
    #[test]
    fn clips_are_told_apart() {
        let mut v = vec![part(1, 0.0, 4.0), part(2, 3.0, 2.0), part(3, 5.0, 1.0), part(4, 5.5, 0.1)];
        apart(&mut v);
        let at: Vec<(f64, f64, f64)> = v.iter().map(|p| (p.start, p.len, p.from)).collect();
        assert_eq!(at[..2], [(0.0, 3.5, 1.0), (3.5, 1.5, 1.5)]);
        assert!((at[2].1 - 0.55).abs() < 1e-9 && (at[3].0 - 5.55).abs() < 1e-9 && (at[3].1 - 0.05).abs() < 1e-9);
        assert_eq!(v[0].shape.fade_out, v[1].shape.fade_in);
    }
}
