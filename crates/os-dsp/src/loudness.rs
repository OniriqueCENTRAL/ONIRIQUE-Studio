// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Loudness of a stereo mix (ITU-R BS.1770-4, EBU R 128): momentary (400 ms), short-term (3 s) and integrated (gated)
//! in LUFS, and the true peak (4 times oversampled) in dB.

use std::f64::consts::PI;

/// What a meter reads now. Below `-70` LUFS: nothing loud enough was heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub momentary: f64,
    pub short: f64,
    pub integrated: f64,
    /// The highest true peak, dB.
    pub peak: f64,
}

pub const SILENT: f64 = -70.0;

impl Default for Reading {
    fn default() -> Reading {
        Reading { momentary: SILENT, short: SILENT, integrated: SILENT, peak: SILENT }
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}

impl Biquad {
    fn run(&mut self, ch: usize, x: f64) -> f64 {
        let z = &mut self.z[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// The K weighting's two filters at `rate`: the head's shelf and the low cut.
fn weighting(rate: f64) -> [Biquad; 2] {
    let (k, q) = ((PI * 1_681.974_450_955_533 / rate).tan(), 0.707_175_236_955_419_6);
    let vh = 10f64.powf(3.999_843_853_973_347 / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        ..Biquad::default()
    };
    let (k, q) = ((PI * 38.135_470_876_024_44 / rate).tan(), 0.500_327_037_323_877_3);
    let a0 = 1.0 + k / q + k * k;
    let cut = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], ..Biquad::default() };
    [shelf, cut]
}

/// Taps of each oversampling phase.
const TAPS: usize = 12;

pub struct Loudness {
    filters: [Biquad; 2],
    /// Frames in 100 ms, how many of the current ones are in, and their energy.
    step: usize,
    n: usize,
    sum: f64,
    /// The mean energy of each 100 ms heard.
    steps: Vec<f64>,
    phases: [[f32; TAPS]; 3],
    /// The highest gain of a phase: a window whose samples stay under the peak by it cannot beat it.
    gain: f32,
    last: [[f32; TAPS]; 2],
    at: usize,
    peak: f32,
}

fn lufs(energy: f64) -> f64 {
    if energy > 0.0 { (-0.691 + 10.0 * energy.log10()).max(SILENT) } else { SILENT }
}

impl Loudness {
    pub fn new(rate: u32) -> Loudness {
        // A windowed sinc between the samples, a quarter apart (the samples themselves are the fourth phase).
        let phases = [1, 2, 3].map(|p| {
            let taps: [f64; TAPS] = std::array::from_fn(|i| {
                let x = i as f64 - (TAPS / 2) as f64 + f64::from(p) / 4.0;
                let w = 0.5 + 0.5 * (PI * x / (TAPS / 2) as f64).cos();
                (PI * x).sin() / (PI * x) * w
            });
            let sum: f64 = taps.iter().sum();
            taps.map(|t| (t / sum) as f32)
        });
        let gain = phases.iter().map(|p| p.iter().map(|t| t.abs()).sum()).fold(1.0, f32::max);
        Loudness {
            filters: weighting(f64::from(rate.max(8_000))),
            step: (rate.max(8_000) / 10) as usize,
            n: 0,
            sum: 0.0,
            steps: Vec::new(),
            phases,
            gain,
            last: [[0.0; TAPS]; 2],
            at: 0,
            peak: 0.0,
        }
    }

    /// Takes interleaved audio of `w` channels: the first two are heard (one: on both sides).
    pub fn push(&mut self, audio: &[f32], w: usize) {
        for f in audio.chunks_exact(w.max(1)) {
            let frame = [f[0], f[if w > 1 { 1 } else { 0 }]];
            for (ch, &x) in frame.iter().enumerate() {
                let x = if x.is_finite() { x } else { 0.0 };
                let y = self.filters[0].run(ch, f64::from(x));
                let y = self.filters[1].run(ch, y);
                self.sum += y * y;
                self.last[ch][self.at] = x;
                self.peak = self.peak.max(x.abs());
                if self.last[ch].iter().fold(0.0f32, |m, v| m.max(v.abs())) * self.gain > self.peak {
                    for p in &self.phases {
                        let v: f32 = (0..TAPS).map(|i| p[i] * self.last[ch][(self.at + TAPS - i) % TAPS]).sum();
                        self.peak = self.peak.max(v.abs());
                    }
                }
            }
            self.at = (self.at + 1) % TAPS;
            self.n += 1;
            if self.n == self.step {
                self.steps.push(self.sum / self.step as f64);
                (self.n, self.sum) = (0, 0.0);
            }
        }
    }

    /// The mean energy of the last `n` steps.
    fn mean(&self, n: usize) -> f64 {
        let v = &self.steps[self.steps.len().saturating_sub(n)..];
        v.iter().sum::<f64>() / n as f64
    }

    pub fn reading(&self) -> Reading {
        // 400 ms blocks every 100 ms; those under -70 LUFS, then those 10 LU under the rest's mean, do not count.
        let blocks = || self.steps.windows(4).map(|w| w.iter().sum::<f64>() / 4.0);
        let gated = |over: f64| {
            let (n, sum) = blocks().filter(|&e| lufs(e) > over).fold((0u32, 0.0), |(n, s), e| (n + 1, s + e));
            lufs(if n > 0 { sum / f64::from(n) } else { 0.0 })
        };
        Reading {
            momentary: lufs(self.mean(4)),
            short: lufs(self.mean(30)),
            integrated: gated((gated(SILENT) - 10.0).max(SILENT)),
            peak: if self.peak > 0.0 { (20.0 * f64::from(self.peak).log10()).max(SILENT) } else { SILENT },
        }
    }
}

/// The loudness of a whole stereo recording.
pub fn measure(audio: &[f32], rate: u32) -> Reading {
    let mut l = Loudness::new(rate);
    l.push(audio, 2);
    l.reading()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f64, db: f64, secs: f64) -> Vec<f32> {
        let a = 10f64.powf(db / 20.0);
        (0..(secs * f64::from(rate)) as usize).flat_map(|i| [(a * (2.0 * PI * hz * i as f64 / f64::from(rate)).sin()) as f32; 2]).collect()
    }

    /// EBU Tech 3341: a stereo 1 kHz sine reads its own level, at any rate; quiet passages are gated out.
    #[test]
    fn the_ebu_signals_read_as_told() {
        for rate in [44_100, 48_000, 96_000] {
            for db in [-23.0, -33.0] {
                let r = measure(&sine(rate, 1000.0, db, 20.0), rate);
                assert!((r.integrated - db).abs() < 0.1 && (r.momentary - db).abs() < 0.1 && (r.short - db).abs() < 0.1, "{rate} {db}: {r:?}");
            }
        }
        let mut quiet = sine(48_000, 1000.0, -36.0, 10.0);
        quiet.extend(sine(48_000, 1000.0, -23.0, 60.0));
        quiet.extend(sine(48_000, 1000.0, -36.0, 10.0));
        let r = measure(&quiet, 48_000);
        assert!((r.integrated + 23.0).abs() < 0.1, "{r:?}");
        assert_eq!(measure(&[0.0; 96_000], 48_000), Reading::default());
    }

    /// A sine whose samples all miss its crests still reads its real peak.
    #[test]
    fn the_true_peak_is_between_the_samples() {
        let a: Vec<f32> = (0..4_800).flat_map(|i| [(PI / 2.0 * f64::from(i) + PI / 4.0).sin() as f32; 2]).collect();
        let top = a.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(top < 0.71);
        let r = measure(&a, 48_000);
        assert!(r.peak.abs() < 0.3, "{r:?}");
    }
}
