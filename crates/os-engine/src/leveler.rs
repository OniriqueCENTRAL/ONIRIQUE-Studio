// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The voice leveler: the clip gain an engineer rides by hand before the compressor, ONIRIQUE Session's algorithm. A
//! take is cut into words and ends of phrases; each gets one gain, which keeps its shape (attack, end, stresses)
//! instead of compressing it, towards the usual level of its track. The gain changes in the gaps between words.
//!
//! - A word's level is measured on its vowels (voiced frames, 100 Hz to 5 kHz): an "s" or a pop doesn't make it louder.
//! - What has no voice (a breath, the room, a lone "s") is never raised.
//! - A word within 0.5 dB of the target is left alone.
//!
//! The length never changes by a sample: the levelled take goes in the place of the original.

/// A frame every 10 ms.
const HOP: f64 = 0.01;
/// The largest cut and boost, and the difference left as it is (dB).
const DOWN: f64 = 12.0;
const UP: f64 = 9.0;
const KEEP: f64 = 0.5;
/// A word is cut at its deepest dip when that goes 12 dB below both its sides, or when it lasts over a second; never
/// into pieces under 100 ms.
const MIN: usize = 10;
const DIP: f64 = 12.0;
const MAX: usize = 100;
/// A word's gain reaches 30 ms past it on both sides: the gap where the change is made.
const PAD: usize = 3;

/// The dB of an energy.
fn db(x: f64) -> f64 {
    10.0 * x.max(1e-20).log10()
}

fn energy_of(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

#[derive(Debug, Clone, Copy)]
struct Word {
    from: usize,
    to: usize,
    voice: bool,
    /// Its level on its vowels, and its highest sample (dBFS).
    loud: f64,
    peak: f64,
}

/// A take read: its words and their levels.
#[derive(Debug, Clone)]
pub struct Take {
    hop: usize,
    frames: usize,
    words: Vec<Word>,
}

/// A part of a take that is played, in samples, and the gain it is played with (dB: its channel's and its clip's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub from: usize,
    pub to: usize,
    pub gain: f64,
}

/// A take levelled: its channels, the gain of every 10 ms, and the largest cut and boost a word got (dB).
#[derive(Debug, Clone)]
pub struct Levelled {
    pub channels: Vec<Vec<f32>>,
    pub gains: Vec<f32>,
    pub cut: f64,
    pub boost: f64,
}

impl Take {
    /// Reads a take of one or more channels of the same length; `step` is called at every hundredth of the way.
    pub fn read(channels: &[&[f32]], rate: u32, step: &dyn Fn()) -> Take {
        let n = channels.first().map_or(0, |c| c.len());
        let hop = ((HOP * f64::from(rate)).round() as usize).max(1);
        let frames = n.div_ceil(hop);
        let mut mono = vec![0f32; n];
        for c in channels {
            mono.iter_mut().zip(*c).for_each(|(m, x)| *m += x / channels.len() as f32);
        }
        let band = bandpass(&mono, f64::from(rate));
        let mut energy = vec![0.0; frames];
        let mut peaks = vec![0.0; frames];
        for f in 0..frames {
            let (from, to) = (f * hop, n.min((f + 1) * hop));
            energy[f] = db(band[from..to].iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / (to - from) as f64);
            let p = channels.iter().flat_map(|c| &c[from..to]).fold(0f32, |p, x| p.max(x.abs()));
            peaks[f] = db(f64::from(p) * f64::from(p));
        }
        // Above the background by 12 dB, and within 40 dB of the loud passages.
        let mut sorted = energy.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |k: f64| sorted.get((frames as f64 * k) as usize).copied().unwrap_or(-200.0);
        let floor = (at(0.1) + 12.0).max(at(0.95) - 40.0).max(-60.0);
        let active: Vec<bool> = energy.iter().map(|e| *e > floor).collect();
        let voiced: Vec<bool> = voicing(&mono, f64::from(rate), hop, frames, step).iter().zip(&active).map(|(v, a)| *v && *a).collect();

        // What touches the voice: the consonants up to 60 ms before it and 150 ms after it. Further is a breath or a
        // noise, a passage of its own even when it touches a word.
        let mut near = vec![false; frames];
        let mut last = None;
        for f in 0..frames {
            last = if voiced[f] { Some(f) } else { last };
            near[f] |= last.is_some_and(|l| f - l <= 15);
        }
        let mut next = None;
        for f in (0..frames).rev() {
            next = if voiced[f] { Some(f) } else { next };
            near[f] |= next.is_some_and(|l| l - f <= 6);
        }

        // The words: active passages of one kind (voice or breath), joined over a gap under 60 ms, then cut.
        let mut spans = Vec::new();
        let mut f = 0;
        while f < frames {
            if !active[f] {
                f += 1;
                continue;
            }
            let mut end = f + 1;
            let mut g = end;
            while g < frames && g - end < 6 && (!active[g] || near[g] == near[f]) {
                if active[g] {
                    end = g + 1;
                }
                g += 1;
            }
            if near[f] { split(&energy, f, end, &mut spans) } else { spans.push((f, end)) }
            f = end;
        }
        let words = spans
            .into_iter()
            .map(|(from, to)| {
                let vowels: Vec<f64> = (from..to).filter(|&f| voiced[f]).map(|f| energy_of(energy[f])).collect();
                let count = vowels.len();
                let loud = if count > 0 { vowels.iter().sum::<f64>() / count as f64 } else { energy[from..to].iter().map(|e| energy_of(*e)).sum::<f64>() / (to - from) as f64 };
                // 50 ms of voice at least: a breath or a noise otherwise.
                let voice = count >= 5 && count as f64 >= (to - from) as f64 * 0.25;
                Word { from, to, voice, loud: db(loud), peak: peaks[from..to].iter().copied().fold(f64::NEG_INFINITY, f64::max) }
            })
            .collect();
        Take { hop, frames, words }
    }

    /// The gain word `w` is played with: its part's; one no part plays, none.
    fn played(&self, w: &Word, parts: &[Part]) -> Option<f64> {
        let mid = (w.from + w.to) * self.hop / 2;
        parts.iter().find(|p| (p.from..p.to).contains(&mid)).map(|p| p.gain)
    }

    /// The take levelled to `target` as its `parts` play it; `None` when it has no word to level.
    pub fn level(&self, channels: &[&[f32]], parts: &[Part], target: f64) -> Option<Levelled> {
        if !self.words.iter().any(|w| w.voice) {
            return None;
        }
        let own = parts.first().map_or(0.0, |p| p.gain);
        let mut gain: Vec<f64> = self
            .words
            .iter()
            .map(|w| {
                let off = target - (w.loud + self.played(w, parts).unwrap_or(own));
                // Never a peak past -1 dBFS.
                (off.signum() * (off.abs() - KEEP).max(0.0)).max(-DOWN).min(UP).min(-1.0 - w.peak)
            })
            .collect();
        // Without voice: the lower of its voiced neighbours' gains, never above 0 dB.
        for i in (0..self.words.len()).filter(|&i| !self.words[i].voice).collect::<Vec<_>>() {
            let voiced = |j: &usize| self.words[*j].voice;
            let before = (0..i).rev().find(voiced).map_or(0.0, |j| gain[j]);
            let after = (i + 1..self.words.len()).find(voiced).map_or(0.0, |j| gain[j]);
            gain[i] = before.min(after).min(0.0);
        }
        let smoothed = average(&self.frame_gains(&gain), PAD);

        // From frame to frame in a straight line, sample by sample.
        let last = self.frames - 1;
        let mut out: Vec<Vec<f32>> = channels.iter().map(|c| c.to_vec()).collect();
        let mut peak = 0f32;
        for i in 0..out[0].len() {
            let t = i as f64 / self.hop as f64 - 0.5;
            let f = (t.max(0.0) as usize).min(last);
            let w = (t - f as f64).clamp(0.0, 1.0);
            let g = 10f64.powf((smoothed[f] * (1.0 - w) + smoothed[(f + 1).min(last)] * w) / 20.0) as f32;
            for c in &mut out {
                c[i] *= g;
                peak = peak.max(c[i].abs());
            }
        }
        // A peak left above -0.1 dBFS lowers the whole take instead of clipping.
        if peak > 0.989 {
            out.iter_mut().flatten().for_each(|x| *x *= 0.989 / peak);
        }
        let spoken = || self.words.iter().zip(&gain).filter(|(w, _)| w.voice).map(|(_, g)| *g);
        Some(Levelled { channels: out, gains: smoothed.iter().map(|g| *g as f32).collect(), cut: spoken().fold(0.0, f64::min), boost: spoken().fold(0.0, f64::max) })
    }

    /// The gain of every frame: each word's, reaching into the gaps around it, and the gaps at the lower of the two
    /// words beside them, never above 0 dB.
    fn frame_gains(&self, gain: &[f64]) -> Vec<f64> {
        let mut g = vec![f64::NAN; self.frames];
        for (w, v) in self.words.iter().zip(gain) {
            g[w.from..w.to].fill(*v);
        }
        for (w, v) in self.words.iter().zip(gain) {
            for f in (w.from.saturating_sub(PAD)..w.from).rev().take_while(|&f| g[f].is_nan()).collect::<Vec<_>>() {
                g[f] = *v;
            }
            for f in (w.to..(w.to + PAD).min(self.frames)).take_while(|&f| g[f].is_nan()).collect::<Vec<_>>() {
                g[f] = *v;
            }
        }
        let mut f = 0;
        while f < self.frames {
            let end = (f..self.frames).find(|&k| !g[k].is_nan()).unwrap_or(self.frames);
            if end > f {
                let side = |k: Option<usize>| k.and_then(|k| g.get(k).copied()).unwrap_or(0.0);
                let fill = side(f.checked_sub(1)).min(side(Some(end))).min(0.0);
                g[f..end].fill(fill);
            }
            f = end + 1;
        }
        g
    }
}

/// The level aimed at for a track: the median of its voiced words as they are played, weighted by how long they last.
pub fn target<'a>(takes: impl IntoIterator<Item = (&'a Take, &'a [Part])>) -> Option<f64> {
    let mut spoken: Vec<(f64, usize)> = takes.into_iter().flat_map(|(t, parts)| t.words.iter().filter(|w| w.voice).filter_map(move |w| Some((w.loud + t.played(w, parts)?, w.to - w.from)))).collect();
    spoken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: usize = spoken.iter().map(|w| w.1).sum();
    let mut seen = 0;
    spoken.iter().find(|w| {
        seen += w.1;
        2 * seen >= total
    }).map(|w| w.0)
}

/// Cuts the passage `from..to` into syllables and ends of phrases.
fn split(energy: &[f64], from: usize, to: usize, out: &mut Vec<(usize, usize)>) {
    let smooth = |k: usize| db(energy[k.saturating_sub(2)..(k + 3).min(energy.len())].iter().map(|e| energy_of(*e)).sum::<f64>() / 5.0);
    if to - from < 2 * MIN {
        return out.push((from, to));
    }
    let mut cut = from + MIN;
    for k in from + MIN..to - MIN {
        if smooth(k) < smooth(cut) {
            cut = k;
        }
    }
    let top = |r: std::ops::Range<usize>| r.map(smooth).fold(f64::NEG_INFINITY, f64::max);
    if top(from..cut).min(top(cut + 1..to)) - smooth(cut) < DIP && to - from <= MAX {
        return out.push((from, to));
    }
    split(energy, from, cut, out);
    split(energy, cut, to, out);
}

/// The voice's band, 100 Hz to 5 kHz (two second order Butterworth filters).
fn bandpass(x: &[f32], rate: f64) -> Vec<f32> {
    let biquad = |input: &[f32], high: bool, f0: f64| -> Vec<f32> {
        let w = std::f64::consts::TAU * f0.min(rate * 0.45) / rate;
        let (alpha, cos) = (w.sin() / std::f64::consts::SQRT_2, w.cos());
        let a0 = 1.0 + alpha;
        let b1 = if high { -(1.0 + cos) } else { 1.0 - cos };
        let (b0, b1) = (b1.abs() / 2.0 / a0, b1 / a0);
        let (a1, a2) = (-2.0 * cos / a0, (1.0 - alpha) / a0);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        input
            .iter()
            .map(|&x| {
                let x = f64::from(x);
                let v = b0 * x + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
                (x2, x1, y2, y1) = (x1, x, y1, v);
                v as f32
            })
            .collect()
    };
    biquad(&biquad(x, true, 100.0), false, 5000.0)
}

/// The frames where the voice sings or speaks (a pitch between 75 and 450 Hz): normalised autocorrelation over 40 ms, on
/// the sound brought down to about 8 kHz.
fn voicing(x: &[f32], rate: f64, hop: usize, frames: usize, step: &dyn Fn()) -> Vec<bool> {
    let down = ((rate / 8000.0).round() as usize).max(1);
    let dr = rate / down as f64;
    // A low-pass before samples are dropped.
    let k = 1.0 - (-std::f64::consts::TAU * 1500.0 / rate).exp();
    let mut lp = 0.0;
    let d: Vec<f32> = x
        .chunks_exact(down)
        .map(|c| {
            let sum: f64 = c.iter().map(|&x| { lp += k * (f64::from(x) - lp); lp }).sum();
            (sum / down as f64) as f32
        })
        .collect();
    let (win, lo, hi) = ((0.04 * dr).round() as usize, (dr / 450.0).round() as usize, (dr / 75.0).round() as usize);
    let dot = |a: &[f32], b: &[f32]| -> f64 {
        // Eight sums side by side, which the compiler makes one instruction.
        let mut s = [0f32; 8];
        for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
            for i in 0..8 {
                s[i] += a[i] * b[i];
            }
        }
        let rest: f32 = a.chunks_exact(8).remainder().iter().zip(b.chunks_exact(8).remainder()).map(|(a, b)| a * b).sum();
        f64::from(s.iter().sum::<f32>() + rest)
    };
    (0..frames)
        .map(|f| {
            if (f + 1) * 100 / frames > f * 100 / frames {
                step();
            }
            let mid = ((f as f64 + 0.5) * hop as f64 / down as f64).round() as usize;
            let Some(c) = mid.checked_sub(win / 2).filter(|c| c + win + hi <= d.len()) else { return false };
            let own = &d[c..c + win];
            let e0 = dot(own, own);
            e0 >= 1e-12 && (lo..=hi).any(|lag| {
                let other = &d[c + lag..c + lag + win];
                dot(own, other) > 0.6 * (e0 * dot(other, other)).sqrt()
            })
        })
        .collect()
}

/// The mean over `radius` frames on each side.
fn average(v: &[f64], radius: usize) -> Vec<f64> {
    (0..v.len())
        .map(|i| {
            let part = &v[i.saturating_sub(radius)..(i + radius + 1).min(v.len())];
            part.iter().sum::<f64>() / part.len() as f64
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 8000;

    fn whole(x: &[f32]) -> [Part; 1] {
        [Part { from: 0, to: x.len(), gain: 0.0 }]
    }

    fn level(x: &[f32]) -> Option<(Vec<f32>, f64)> {
        let t = Take::read(&[x], RATE as u32, &|| ());
        let aim = target([(&t, &whole(x)[..])])?;
        Some((t.level(&[x], &whole(x), aim)?.channels.remove(0), aim))
    }

    fn rms(x: &[f32], from: f64, to: f64) -> f64 {
        let x = &x[(from * RATE as f64) as usize..(to * RATE as f64) as usize];
        db(x.iter().map(|v| f64::from(v * v)).sum::<f64>() / x.len() as f64)
    }

    fn noise() -> impl FnMut() -> f64 {
        let mut seed = 3u64;
        move || {
            seed = seed * 16807 % 2147483647;
            seed as f64 / 2147483647.0 - 0.5
        }
    }

    fn tone(hz: f64, i: usize) -> f64 {
        (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin()
    }

    /// A voice at -20 dBFS, a breath at -60, then phrases too low, too loud and as the first.
    fn voice() -> Vec<f32> {
        let mut rand = noise();
        let mut v = Vec::new();
        for (seconds, level) in [(2, -20.0), (1, -60.0), (2, -28.0), (2, -12.0), (2, -20.0)] {
            let amp = 10f64.powf(level / 20.0) * std::f64::consts::SQRT_2;
            for _ in 0..seconds * RATE {
                v.push((amp * tone(200.0, v.len()) * (0.8 + 0.4 * rand())) as f32);
            }
        }
        v
    }

    #[test]
    fn phrases_come_to_one_level() {
        let x = voice();
        let (out, aim) = level(&x).unwrap();
        assert_eq!(out.len(), x.len());
        assert!((aim + 20.0).abs() < 3.0, "{aim}");
        let mids = [(0.5, 1.5), (3.5, 4.5), (5.5, 6.5), (7.5, 8.5)].map(|(a, b)| rms(&out, a, b));
        assert!(mids.iter().fold(f64::MIN, |a, b| a.max(*b)) - mids.iter().fold(f64::MAX, |a, b| a.min(*b)) < 2.0, "{mids:?}");
        assert!(rms(&out, 2.3, 2.7) <= rms(&x, 2.3, 2.7) + 0.1, "the breath stays");
        assert!(out.iter().all(|x| x.abs() <= 0.99));
        // Both sides of a stereo take get one correction.
        let half: Vec<f32> = x.iter().map(|x| x / 2.0).collect();
        let t = Take::read(&[&x, &half], RATE as u32, &|| ());
        let s = t.level(&[&x, &half], &whole(&x), aim).unwrap().channels;
        assert!((s[0][4 * RATE] / 2.0 - s[1][4 * RATE]).abs() < 1e-6);
    }

    #[test]
    fn a_boost_has_a_limit() {
        let x: Vec<f32> = (0..4 * RATE).map(|i| (if i < 2 * RATE { 0.1 } else { 0.0045 } * tone(200.0, i)) as f32).collect();
        let (out, _) = level(&x).unwrap();
        assert!(rms(&out, 3.0, 3.8) - rms(&x, 3.0, 3.8) <= 9.01);
    }

    /// A breath against a word that is too low is not raised with it, and a word keeps its shape (a 6 dB crescendo).
    #[test]
    fn a_word_keeps_its_shape_and_a_breath_its_level() {
        let mut rand = noise();
        let x: Vec<f32> = (0..13 * RATE / 2)
            .map(|i| {
                let (t, tone) = (i as f64 / RATE as f64, tone(180.0, i));
                (match t {
                    t if t < 1.5 => 0.15 * tone,
                    t if t < 2.0 => 0.0,
                    t if t < 3.0 => 0.15 * tone * 10f64.powf(-6.0 * (3.0 - t) / 20.0),
                    t if t < 3.5 => 0.0,
                    t if t < 3.9 => 0.006 * rand(),
                    t if t < 4.7 => 0.04 * tone,
                    t if t < 5.0 => 0.0,
                    _ => 0.15 * tone,
                }) as f32
            })
            .collect();
        let (out, _) = level(&x).unwrap();
        assert!(rms(&out, 3.55, 3.75) <= rms(&x, 3.55, 3.75) + 0.5);
        assert!(rms(&out, 4.2, 4.6) - rms(&x, 4.2, 4.6) > 5.0);
        let ramp = |x: &[f32]| rms(x, 2.85, 2.95) - rms(x, 2.1, 2.2);
        assert!((ramp(&out) - ramp(&x)).abs() < 1.0);
    }

    #[test]
    fn silence_is_left_alone() {
        assert!(level(&[0.0; 800]).is_none());
        assert!(level(&[]).is_none());
    }

    /// Takes of one track come to one level, whatever each was recorded at and is played at; a part not played counts
    /// for nothing.
    #[test]
    fn the_takes_of_a_track_share_their_level() {
        // A second of silence first: the level of the background, without which nothing stands out.
        let take = |amp: f64| -> Vec<f32> { (0..4 * RATE).map(|i| if i < RATE { 0.0 } else { (amp * tone(200.0, i)) as f32 }).collect() };
        let (a, b) = (take(0.1), take(0.05));
        let (ta, tb) = (Take::read(&[&a], RATE as u32, &|| ()), Take::read(&[&b], RATE as u32, &|| ()));
        // The second is played 3 dB up.
        let (pa, pb) = (whole(&a), [Part { gain: 3.0, ..whole(&b)[0] }]);
        let aim = target([(&ta, &pa[..]), (&tb, &pb[..])]).unwrap();
        let (oa, ob) = (ta.level(&[&a], &pa, aim).unwrap().channels, tb.level(&[&b], &pb, aim).unwrap().channels);
        assert!((rms(&oa[0], 1.5, 3.5) - (rms(&ob[0], 1.5, 3.5) + 3.0)).abs() < 1.1);
        assert_eq!(target([(&ta, &[][..])]), None);
    }
}
