// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! What a plugin that works through ARA (Melodyne, VocAlign) is told of the project: the audio clips its mixer track
//! plays. It reads their files itself, shows them on the song's time line and plays them in their place; the rest of what
//! the track plays goes through ([`mix`]).

use std::sync::Arc;

use os_engine::Sample;

/// Among a descriptor's features: the plugin works through ARA.
pub const FEATURE: &str = "ARA";

/// How an instance made with [`crate::Library::create_ara`] starts its saved state ([`State`]).
const MAGIC: &[u8; 8] = b"ONIR-ARA";

/// An audio file, known in the plugin's saved edits by `id`.
pub struct Source {
    pub id: String,
    pub name: String,
    pub audio: Arc<Sample>,
    /// Both sides are the same.
    pub mono: bool,
}

impl Source {
    /// Its `id` is worked out from the sound: the edits stay when the file is moved or renamed.
    pub fn new(name: String, audio: Arc<Sample>) -> Source {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let n = audio.frames();
        // shortcut: 4096 samples spread over the file, all of them should two takes ever be told apart by fewer.
        for i in (0..n).step_by((n / 4096).max(1)) {
            for v in [audio.left[i], audio.right[i]] {
                h = (h ^ u64::from(v.to_bits())).wrapping_mul(0x0100_0000_01b3);
            }
        }
        Source { id: format!("{h:016x}-{n}-{}", audio.rate), name, mono: audio.left == audio.right, audio }
    }
}

impl PartialEq for Source {
    fn eq(&self, o: &Source) -> bool {
        self.id == o.id
    }
}

/// The level of a clip over its length: the plugin plays its sound alone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Left, right.
    pub gain: [f32; 2],
    /// Seconds, tension (`os_model::fade_curve`).
    pub fade_in: (f64, f64),
    pub fade_out: (f64, f64),
}

/// A clip: `len` seconds of `source` from `from` on, `start` seconds into the song.
#[derive(Clone, PartialEq)]
pub struct Region {
    /// Which clip it is, among the regions.
    pub key: u64,
    pub source: Arc<Source>,
    pub start: f64,
    pub len: f64,
    pub from: f64,
    pub shape: Shape,
}

/// What the instance is told.
#[derive(Clone, PartialEq, Default)]
pub struct Doc {
    /// The track's name.
    pub name: String,
    /// Quarter notes a minute.
    pub tempo: f64,
    pub signature: (i32, i32),
    /// Every file of the track, each once: those no clip plays now keep their edits.
    pub sources: Vec<Arc<Source>>,
    /// In the song's order, none over another, of `sources`.
    pub regions: Vec<Region>,
    /// A file of the track is not there now: its saved edits are kept for when it is.
    pub missing: bool,
}

/// What the plugin asks for (its own play button, a click on its time line), or tells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    Play,
    Stop,
    /// Seconds into the song.
    Seek(f64),
    /// The user edited something in it.
    Edited,
}

/// The edits of a document as the plugin writes them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Archive {
    /// The kind of archive (the plugin's `documentArchiveID`).
    pub kind: String,
    pub bytes: Vec<u8>,
}

/// An instance's saved state: the edits of its document, oldest archive first, and its own state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub archives: Vec<Archive>,
    pub plugin: Vec<u8>,
}

impl State {
    pub fn is(b: &[u8]) -> bool {
        b.starts_with(MAGIC)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = MAGIC.to_vec();
        b.push(self.archives.len() as u8);
        for part in self.archives.iter().flat_map(|a| [a.kind.as_bytes(), &a.bytes]) {
            b.extend((part.len() as u32).to_le_bytes());
            b.extend(part);
        }
        b.extend(&self.plugin);
        b
    }

    pub fn parse(b: &[u8]) -> Option<State> {
        fn part<'a>(b: &mut &'a [u8]) -> Option<&'a [u8]> {
            let (len, rest) = b.split_first_chunk::<4>()?;
            let (part, rest) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
            *b = rest;
            Some(part)
        }
        let (&n, mut b) = b.strip_prefix(MAGIC)?.split_first()?;
        let mut archives = Vec::new();
        for _ in 0..n {
            let kind = String::from_utf8_lossy(part(&mut b)?).into_owned();
            archives.push(Archive { kind, bytes: part(&mut b)?.to_vec() });
        }
        Some(State { archives, plugin: b.to_vec() })
    }
}

/// What the track plays, from `at` seconds into the song on: the plugin's sound at each clip's levels where a clip of
/// `regions` plays (in order, apart), and what came into the track, `dry`, everywhere else.
pub fn mix(regions: &[Region], at: f64, rate: u32, dry: &[[f32; 2]], left: &mut [f32], right: &mut [f32]) {
    let secs = 1.0 / f64::from(rate.max(1));
    let n = left.len();
    let frame = |t: f64| ((t - at) / secs).round().clamp(0.0, n as f64) as usize;
    let mut free = 0;
    let add = |from: usize, to: usize, left: &mut [f32], right: &mut [f32]| {
        for i in from..to {
            left[i] += dry[i][0];
            right[i] += dry[i][1];
        }
    };
    for r in regions {
        let (first, last) = (frame(r.start), frame(r.start + r.len));
        if first >= last {
            continue;
        }
        add(free, first, left, right);
        free = last;
        let (fi, fo) = (r.shape.fade_in, r.shape.fade_out);
        for i in first..last {
            let t = at + i as f64 * secs - r.start;
            let rest = r.len - t;
            let mut g = 1.0;
            if t < fi.0 {
                g *= os_model::fade_curve(t / fi.0, fi.1);
            }
            if rest < fo.0 {
                g *= os_model::fade_curve(rest / fo.0, fo.1);
            }
            left[i] *= r.shape.gain[0] * g as f32;
            right[i] *= r.shape.gain[1] * g as f32;
        }
    }
    add(free, n, left, right);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_read_back() {
        let s = State { archives: vec![Archive { kind: "com.essai".into(), bytes: vec![1, 2, 3] }; 2], plugin: vec![9; 5] };
        assert!(State::is(&s.to_bytes()));
        assert_eq!(State::parse(&s.to_bytes()), Some(s.clone()));
        assert_eq!(State::parse(&s.to_bytes()[..20]), None);
        assert_eq!(State::parse(b"autre chose"), None);
        assert_eq!(State::parse(&State::default().to_bytes()), Some(State::default()));
    }

    /// A clip from 1 s to 2 s at half level with a fade in of half a second, in blocks: elsewhere the track's own sound
    /// is heard.
    #[test]
    fn clips_keep_their_levels() {
        let source = Arc::new(Source::new("a".into(), Arc::new(Sample { rate: 100, left: vec![0.0; 4], right: vec![0.0; 4] })));
        let r = Region { key: 1, source, start: 1.0, len: 1.0, from: 0.0, shape: Shape { gain: [0.5, 1.0], fade_in: (0.5, 0.0), fade_out: (0.0, 0.0) } };
        let (mut l, mut rr) = (vec![1.0f32; 300], vec![1.0f32; 300]);
        for k in 0..6 {
            mix(std::slice::from_ref(&r), k as f64 * 0.5, 100, &[[2.0; 2]; 50], &mut l[k * 50..(k + 1) * 50], &mut rr[k * 50..(k + 1) * 50]);
        }
        let half = os_model::fade_curve(0.5, 0.0) as f32;
        assert_eq!([l[99], l[100], l[150], l[199], l[200]], [3.0, 0.0, 0.5, 0.5, 3.0]);
        assert!((l[125] - 0.5 * half).abs() < 1e-3 && (rr[125] - half).abs() < 1e-3);
    }
}
