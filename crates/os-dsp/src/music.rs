// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A whole song's tempo and key: what its file's name says, else what its sound says.
//!
//! - **Tempo**: the rises of the spectrum every 10 ms in four bands, compared with themselves some beats later (up to 32
//!   for the decimals); tempos around 125 BPM are preferred, so a half or a double loses.
//! - Measured on 149 finished songs and beats whose names tell both (2026-12-27): `real_songs`.
//! - **Key**: how much each of the 12 notes sounds, matched with what a major and a minor key's notes weigh.

use crate::tone::Fft;

/// A key: its root (0: C) and whether it is minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub root: u8,
    pub minor: bool,
}

pub const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} {}", NOTES[usize::from(self.root % 12)], if self.minor { "minor" } else { "major" })
    }
}

/// What a file's name says: "123bpm Amin", "BPM 140 - C# Maj", "Gm".
pub fn from_name(name: &str) -> (Option<f64>, Option<Key>) {
    let c: Vec<char> = name.chars().collect();
    let low: Vec<char> = c.iter().map(|x| x.to_ascii_lowercase()).collect();
    let gap = |x: char| x == ' ' || x == '_' || x == '-' || x == ':';
    let bpm = (0..c.len()).filter(|&i| low[i..].starts_with(&['b', 'p', 'm'])).find_map(|i| {
        let end = (0..i).rev().find(|&k| !gap(c[k])).map_or(0, |k| k + 1);
        let from = (0..end).rev().take_while(|&k| c[k].is_ascii_digit() || c[k] == '.').last().unwrap_or(end);
        let start = (i + 3..c.len()).find(|&k| !gap(c[k])).unwrap_or(c.len());
        let to = (start..c.len()).take_while(|&k| c[k].is_ascii_digit() || c[k] == '.').last().map_or(start, |k| k + 1);
        let read = |r: &[char]| r.iter().collect::<String>().trim_matches('.').parse::<f64>().ok().filter(|b| (40.0..=260.0).contains(b));
        read(&c[from..end]).or_else(|| read(&c[start..to]))
    });
    let key = (0..c.len()).filter(|&i| i == 0 || !c[i - 1].is_alphabetic()).find_map(|i| {
        let root = [9, 11, 0, 2, 4, 5, 7][(low[i] as usize).checked_sub('a' as usize).filter(|&k| k < 7)?];
        let (root, mut k) = match low.get(i + 1) {
            Some('#' | '♯') => (root + 1, i + 2),
            Some('b' | '♭') => (root + 11, i + 2),
            _ => (root, i + 1),
        };
        while k < c.len() && gap(c[k]) {
            k += 1;
        }
        let word: String = low[k..].iter().take_while(|x| x.is_alphabetic()).collect();
        let minor = match word.as_str() {
            "min" | "minor" => true,
            "maj" | "major" => false,
            // "Am", not "am", and stuck to its note.
            "m" if c[i].is_uppercase() && c[k] == 'm' && !gap(c[k - 1]) => true,
            _ => return None,
        };
        Some(Key { root: (root % 12) as u8, minor })
    });
    (bpm, key)
}

/// The rate the sound is analysed at, about; and its length, seconds.
const RATE: u32 = 22_050;
const SECS: usize = 150;

/// The tempo (none: no steady beat) and the key (none: nothing with a pitch) of a sound.
pub fn analyse(left: &[f32], right: &[f32], rate: u32) -> (Option<f64>, Option<Key>) {
    let by = (rate / RATE).max(1) as usize;
    let n = left.len().min(right.len()) / by;
    let len = n.min(SECS * RATE as usize);
    // The middle: intros and endings often have no drums.
    let from = (n - len) / 2;
    let x: Vec<f32> = (from..from + len).map(|i| (i * by..(i + 1) * by).map(|k| left[k] + right[k]).sum::<f32>() / (2 * by) as f32).collect();
    let rate = f64::from(rate) / by as f64;
    (tempo(&x, rate), key(&x, rate))
}

/// The magnitudes of windows of `n` samples every `hop`, each given to `f`.
fn spectra(x: &[f32], n: usize, hop: f64, mut f: impl FnMut(&[f32])) {
    let fft = Fft::new(n);
    let window: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    let (mut re, mut im, mut mag) = (vec![0.0; n], vec![0.0; n], vec![0.0; n / 2]);
    let mut at = 0.0;
    while at as usize + n <= x.len() {
        let s = &x[at as usize..at as usize + n];
        (0..n).for_each(|i| (re[i], im[i]) = (s[i] * window[i], 0.0));
        fft.run(&mut re, &mut im);
        (0..n / 2).for_each(|k| mag[k] = (re[k] * re[k] + im[k] * im[k]).sqrt());
        f(&mag);
        at += hop;
    }
}

/// Onset frames a second.
const FPS: f64 = 100.0;

fn tempo(x: &[f32], rate: f64) -> Option<f64> {
    const N: usize = 1024;
    let bin = |hz: f64| ((hz / rate * N as f64) as usize).clamp(1, N / 2);
    let bands = [(bin(30.0), bin(150.0)), (bin(150.0), bin(600.0)), (bin(600.0), bin(3_000.0)), (bin(3_000.0), bin(10_000.0))];
    let mut last = vec![0.0f32; N / 2];
    let mut o: Vec<f64> = Vec::new();
    spectra(x, N, rate / FPS, |mag| {
        let mut sum = 0.0;
        for (a, b) in bands {
            let mut rise = 0.0;
            for k in a..b {
                let m = (1.0 + 10.0 * mag[k]).ln();
                rise += (m - last[k]).max(0.0);
                last[k] = m;
            }
            sum += f64::from(rise) / (b - a).max(1) as f64;
        }
        o.push(sum);
    });
    if o.len() < 4 * FPS as usize {
        return None;
    }
    // What stands out of the half second around it.
    let r = (FPS / 2.0) as usize;
    let mut acc = vec![0.0];
    o.iter().for_each(|v| acc.push(acc[acc.len() - 1] + v));
    let o: Vec<f64> = (0..o.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(r), (i + r).min(o.len()));
            (o[i] - (acc[b] - acc[a]) / (b - a) as f64).max(0.0)
        })
        .collect();
    let power: f64 = o.iter().map(|v| v * v).sum::<f64>() / o.len() as f64;
    if power < 1e-9 {
        return None;
    }
    let most = (o.len() / 2).min((32.0 * 60.0 / BPM.0 * FPS) as usize + 2);
    let same: Vec<f64> = (0..most).map(|lag| o[lag..].iter().zip(&o).map(|(a, b)| a * b).sum::<f64>() / (o.len() - lag) as f64 / power).collect();
    let at = |lag: f64| {
        let i = lag as usize;
        if i + 1 >= same.len() { return None }
        Some(same[i] + (same[i + 1] - same[i]) * (lag - i as f64))
    };
    // The likeness after each of `beats`, times its weight.
    let score = |bpm: f64, beats: &[(f64, f64)]| beats.iter().filter_map(|(b, w)| Some(at(b * 60.0 / bpm * FPS)? * w)).sum::<f64>();
    let best = |from: f64, to: f64, step: f64, f: &dyn Fn(f64) -> f64| {
        let n = ((to - from) / step).round() as usize;
        (0..=n).map(|i| from + i as f64 * step).map(|b| (b, f(b))).fold((0.0, f64::MIN), |m, v| if v.1 > m.1 { v } else { m })
    };
    let (coarse, _) = best(BPM.0, BPM.1, 0.25, &|b| {
        let w = (b / 125.0).log2() / 0.6;
        // Dotted rhythms make 3/2 and 4/3 of the tempo look right: its own thirds of a beat tell them apart.
        let like = score(b, &[(0.5, 0.5), (1.0, 1.0), (2.0, 1.0), (4.0, 2.0), (8.0, 2.0), (16.0, 1.0), (2.0 / 3.0, -0.5), (4.0 / 3.0, -1.0)]);
        like * (-0.5 * w * w).exp()
    });
    let (mid, _) = best(coarse * 0.99, coarse * 1.01, 0.02, &|b| score(b, &[(4.0, 1.0), (8.0, 1.0), (12.0, 1.0), (16.0, 1.0)]));
    let (fine, _) = best(mid * 0.997, mid * 1.003, 0.01, &|b| score(b, &[(8.0, 1.0), (16.0, 1.0), (24.0, 1.0), (32.0, 1.0)]));
    // Songs are made at whole tempos.
    let whole = fine.round();
    Some(if (fine - whole).abs() <= 0.12 { whole } else { (fine * 100.0).round() / 100.0 })
}

const BPM: (f64, f64) = (60.0, 210.0);

/// What the 12 notes from the root weigh in a major and in a minor key.
/// (Temperley's, from the Kostka-Payne corpus).
const MAJOR: [f64; 12] = [0.748, 0.060, 0.488, 0.082, 0.670, 0.460, 0.096, 0.715, 0.104, 0.366, 0.057, 0.400];
const MINOR: [f64; 12] = [0.712, 0.084, 0.474, 0.618, 0.049, 0.460, 0.105, 0.747, 0.404, 0.067, 0.133, 0.330];
/// What a minor key is given over a major one: most of the songs made here are in one.
const MINOR_FIRST: f64 = 0.06;

fn key(x: &[f32], rate: f64) -> Option<Key> {
    const N: usize = 8192;
    /// Parts of a semitone the notes are heard in, for songs not tuned at 440 Hz.
    const FINE: usize = 5;
    let mut fine = [0.0f64; 12 * FINE];
    spectra(x, N, N as f64 / 2.0, |mag| {
        let mut one = [0.0f64; 12 * FINE];
        for k in 2..N / 2 - 1 {
            let hz = k as f64 * rate / N as f64;
            // Higher up, the notes' harmonics hide the root behind its fifth.
            if !(80.0..670.0).contains(&hz) || mag[k] < mag[k - 1] || mag[k] <= mag[k + 1] {
                continue;
            }
            // Between the bins, by the parabola through the three.
            let (a, b, c) = (f64::from(mag[k - 1]), f64::from(mag[k]), f64::from(mag[k + 1]));
            let hz = (k as f64 + 0.5 * (a - c) / (a - 2.0 * b + c).min(-1e-12)) * rate / N as f64;
            let note = (69.0 + 12.0 * (hz / 440.0).log2()).rem_euclid(12.0);
            one[(note * FINE as f64).round() as usize % (12 * FINE)] += b.sqrt();
        }
        let sum: f64 = one.iter().sum();
        if sum > 0.05 {
            fine.iter_mut().zip(one).for_each(|(f, o)| *f += o / sum);
        }
    });
    if fine.iter().sum::<f64>() <= 0.0 {
        return None;
    }
    // The tuning: where in the semitone most of it falls.
    let tuned = |t: usize| (0..12).map(|n| fine[(n * FINE + t) % (12 * FINE)]).sum::<f64>();
    let t = (0..FINE).max_by(|&a, &b| tuned(a).total_cmp(&tuned(b))).unwrap_or(0);
    let t = if t > FINE / 2 { t as i32 - FINE as i32 } else { t as i32 };
    let chroma: [f64; 12] = std::array::from_fn(|n| {
        (-1..=1).map(|d| fine[(n as i32 * FINE as i32 + t + d).rem_euclid(12 * FINE as i32) as usize]).sum()
    });
    let fit = |k: Key| {
        let p = if k.minor { MINOR } else { MAJOR };
        let (mc, mp) = (chroma.iter().sum::<f64>() / 12.0, p.iter().sum::<f64>() / 12.0);
        let (mut s, mut c2, mut p2) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let (c, p) = (chroma[(i + usize::from(k.root)) % 12] - mc, p[i] - mp);
            (s, c2, p2) = (s + c * p, c2 + c * c, p2 + p * p);
        }
        s / (c2 * p2).sqrt().max(1e-12) + if k.minor { MINOR_FIRST } else { 0.0 }
    };
    (0..24).map(|i| Key { root: i / 2, minor: i % 2 == 1 }).max_by(|&a, &b| fit(a).total_cmp(&fit(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(root: u8, minor: bool) -> Option<Key> {
        Some(Key { root, minor })
    }

    #[test]
    fn names_say_the_tempo_and_the_key() {
        for (name, want) in [
            ("123bpm Amin RISER @x.wav", (Some(123.0), k(9, true))),
            ("158BPM C Minor 'MGL' - euhZ.wav", (Some(158.0), k(0, true))),
            ("NYA @NoaN 90BPM.wav", (Some(90.0), None)),
            ("(prod. Qazers) EbMaj 105BPM.mp3", (Some(105.0), k(3, false))),
            ("Archive 32 - 125bpm Fm @sktsprod.wav", (Some(125.0), k(5, true))),
            ("GRY 145BPM BBMin @JEUNE.wav", (Some(145.0), k(10, true))),
            ("beat - BPM 98.5 - G# major.wav", (Some(98.5), k(8, false))),
            ("BISMOUS - V2 « moon river » 95 bpm key G min.mp3", (Some(95.0), k(7, true))),
            ("I am a minor thing 2024.wav", (None, k(9, true))),
            ("bpmless 999bpm am em.wav", (None, None)),
        ] {
            assert_eq!(from_name(name), want, "{name}");
        }
    }

    /// Clicks at 142 BPM over an A minor chord, then nothing at all.
    #[test]
    fn a_made_up_song_is_read() {
        let rate = 44_100u32;
        let n = 40 * rate as usize;
        let beat = 60.0 / 142.0 * f64::from(rate);
        let mut seed = 1u32;
        let x: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                let chord: f64 = [110.0, 220.0, 261.626, 329.628].iter().map(|f| (std::f64::consts::TAU * f * t).sin()).sum();
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = f64::from(seed >> 9) / f64::from(1u32 << 22) - 1.0;
                let k = (i as f64 / beat) as usize;
                let hit = (-(i as f64 - k as f64 * beat) / 600.0).exp() * if k % 2 == 0 { 1.0 } else { 0.5 };
                (0.05 * chord + 0.5 * noise * hit) as f32
            })
            .collect();
        assert_eq!(analyse(&x, &x, rate), (Some(142.0), k(9, true)));
        assert_eq!(analyse(&[0.0; 400_000], &[0.0; 400_000], rate), (None, None));
        assert_eq!(analyse(&[], &[], rate), (None, None));
    }

    /// Measures against real songs: `MUSIC_DIR` holds `<n>.raw` (mono, 16 bits, 22 050 Hz) and `list.txt`, a name a line.
    #[test]
    #[ignore = "needs a folder of songs"]
    fn real_songs() {
        let dir = std::path::PathBuf::from(std::env::var("MUSIC_DIR").unwrap());
        let list = std::fs::read_to_string(dir.join("list.txt")).unwrap();
        let (mut b, mut kk) = ([0; 4], [0; 5]);
        let names: Vec<&str> = list.lines().collect();
        let got = std::sync::Mutex::new(vec![(None, None); names.len()]);
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= names.len() { return }
                    let raw = std::fs::read(dir.join(format!("{i}.raw"))).unwrap_or_default();
                    let x: Vec<f32> = raw.chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32768.0).collect();
                    let r = analyse(&x, &x, 22_050);
                    got.lock().unwrap()[i] = r;
                });
            }
        });
        for (name, (got_b, got_k)) in names.iter().zip(got.into_inner().unwrap()) {
            let (want_b, want_k) = from_name(name);
            let mut said = String::new();
            if let Some(w) = want_b {
                let g = got_b.unwrap_or(0.0);
                let near = |m: f64| (g - w * m).abs() < 0.006 * w * m;
                let r = if near(1.0) { 0 } else if near(2.0) || near(0.5) { 1 } else if g == 0.0 { 3 } else { 2 };
                b[r] += 1;
                if r > 0 { said += &format!(" bpm {w} -> {g}") }
                else if (g - w).abs() > 0.02 { said += &format!(" (bpm {w} ~ {g})") }
            }
            if let Some(w) = want_k {
                let g = got_k.unwrap_or(Key { root: 99, minor: false });
                let up = (i32::from(g.root) - i32::from(w.root)).rem_euclid(12);
                let relative = g.minor != w.minor && up == if w.minor { 3 } else { 9 };
                let r = if g == w { 0 } else if relative { 1 } else if g.minor == w.minor && (up == 7 || up == 5) { 2 } else if up == 0 { 3 } else { 4 };
                kk[r] += 1;
                if r > 0 { said += &format!(" key {w} -> {g}") }
            }
            if !said.is_empty() { println!("{said}   {name}") }
        }
        println!("tempo: right {} double/half {} wrong {} none {}\nkey: right {} relative {} fifth {} parallel {} wrong {}", b[0], b[1], b[2], b[3], kk[0], kk[1], kk[2], kk[3], kk[4]);
    }
}
