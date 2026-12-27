// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! What a mixer track can play through before its slots: a tape machine, and a console's summing amplifier. Both are
//! one stage: filters, a soft saturation, filters. They add no delay, and a stage that is off leaves every sample as
//! it is.
//!
//! The saturation is `x / sqrt(1 + x²)`, averaged between two samples (its integral is `sqrt(1 + x²)`): that keeps the
//! folded harmonics down without running at a higher rate. The average dulls the top of the band, so the highs are
//! raised before it, which also makes them saturate first, as on tape.

use std::f64::consts::PI;

/// The tape speeds, by `kind - 1`: slow is dark and round, fast is clear.
pub const TAPES: [&str; 3] = ["7.5 IPS", "15 IPS", "30 IPS"];
/// The consoles, by `kind - 1`: transformers on the lows, or an even harmonic and a little more top.
pub const CONSOLES: [&str; 2] = ["IRON", "PUNCH"];
/// The drive a stage starts with, of 100.
pub const DRIVE: u8 = 40;

/// Two poles, two zeros (transposed form), one memory per side.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Biquad {
    c: [f64; 5],
    z: [[f64; 2]; 2],
}

impl Biquad {
    pub(crate) fn new(b: [f64; 3], a: [f64; 3]) -> Biquad {
        Biquad { c: [b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]], z: [[0.0; 2]; 2] }
    }

    fn peak(rate: f64, hz: f64, q: f64, db: f64) -> Biquad {
        let (w, g) = (2.0 * PI * hz / rate, 10f64.powf(db / 40.0));
        let k = w.sin() / (2.0 * q);
        Biquad::new([1.0 + k * g, -2.0 * w.cos(), 1.0 - k * g], [1.0 + k / g, -2.0 * w.cos(), 1.0 - k / g])
    }

    fn low_shelf(rate: f64, hz: f64, db: f64) -> Biquad {
        let (w, g) = (2.0 * PI * hz / rate, 10f64.powf(db / 40.0));
        let (c, k) = (w.cos(), w.sin() / 2f64.sqrt() * g.sqrt() * 2.0);
        Biquad::new(
            [g * ((g + 1.0) - (g - 1.0) * c + k), 2.0 * g * ((g - 1.0) - (g + 1.0) * c), g * ((g + 1.0) - (g - 1.0) * c - k)],
            [(g + 1.0) + (g - 1.0) * c + k, -2.0 * ((g - 1.0) + (g + 1.0) * c), (g + 1.0) + (g - 1.0) * c - k],
        )
    }

    fn low_pass(rate: f64, hz: f64, q: f64) -> Biquad {
        let w = 2.0 * PI * hz.min(rate * 0.46) / rate;
        let (c, k) = (w.cos(), w.sin() / (2.0 * q));
        Biquad::new([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + k, -2.0 * c, 1.0 - k])
    }

    /// Its gain at `w` radians per sample, dB.
    pub(crate) fn db(&self, w: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.c;
        let size = |k0: f64, k1: f64, k2: f64| (k0 + k1 * w.cos() + k2 * (2.0 * w).cos()).hypot(k1 * w.sin() + k2 * (2.0 * w).sin());
        20.0 * (size(b0, b1, b2) / size(1.0, a1, a2)).max(1e-9).log10()
    }

    #[inline]
    pub(crate) fn run(&mut self, side: usize, x: f64) -> f64 {
        let ([b0, b1, b2, a1, a2], z) = (self.c, &mut self.z[side]);
        let y = b0 * x + z[0];
        z[0] = b1 * x - a1 * y + z[1];
        z[1] = b2 * x - a2 * y;
        y
    }
}

/// How much the highs are raised before the saturation (`Stage::run`).
const LIFT: f64 = 0.7;

/// One stage at work.
#[derive(Debug, Clone)]
struct Stage {
    before: Option<Biquad>,
    after: [Option<Biquad>; 2],
    /// Into the saturation, back out of it, and how far it sits off centre (the even harmonic).
    drive: f64,
    level: f64,
    bias: f64,
    /// Per side: the lift's memory, the last sample into the saturation, its integral.
    mem: [[f64; 3]; 2],
}

impl Stage {
    /// `drive` 0..=100: from 12 dB under the usual level to 12 dB over it. A sound that peaks at -12 dB keeps its level.
    fn new(before: Option<Biquad>, after: [Option<Biquad>; 2], drive: u8, bias: f64) -> Stage {
        let g = 10f64.powf((f64::from(drive.min(100)) - 50.0) * 0.24 / 20.0);
        let rest = (1.0 + bias * bias).sqrt();
        Stage { before, after, drive: g, level: (1.0 + (0.25 * g).powi(2)).sqrt() / g * rest, bias, mem: [[0.0, bias, rest]; 2] }
    }

    #[inline]
    fn run(&mut self, side: usize, x: f32) -> f32 {
        let mut v = f64::from(x);
        if let Some(f) = &mut self.before {
            v = f.run(side, v);
        }
        let [lift, last, sum] = &mut self.mem[side];
        *lift = v * (1.0 + LIFT) - *lift * LIFT;
        let d = *lift * self.drive + self.bias;
        let s = (1.0 + d * d).sqrt();
        // The mean of the curve between the two samples: (S(d) - S(last)) / (d - last), written without the division
        // by what may be 0.
        v = (d + *last) / (s + *sum);
        (*last, *sum) = (d, s);
        v = (v - self.bias / (1.0 + self.bias * self.bias).sqrt()) * self.level;
        for f in self.after.iter_mut().flatten() {
            v = f.run(side, v);
        }
        v as f32
    }
}

/// A stage as a track holds it: what is asked, and the stage at work, which fades in and out so that a switch never
/// clicks.
#[derive(Debug, Clone, Default)]
pub struct Analog {
    asked: (u8, u8),
    stage: Option<Box<Stage>>,
    wet: f32,
}

impl Analog {
    /// The tape machine `kind` (0: none) at `drive`.
    pub fn set_tape(&mut self, kind: u8, drive: u8, rate: u32) {
        self.set(kind, drive, |d| {
            let r = f64::from(rate);
            let (bump, db, top, more) = match kind {
                1 => (48.0, 2.2, 13_000.0, 12),
                2 => (68.0, 1.6, 18_000.0, 0),
                _ => (110.0, 0.8, 21_000.0, -8),
            };
            Stage::new(None, [Some(Biquad::peak(r, bump, 0.9, db)), Some(Biquad::low_pass(r, top, 0.6))], (i32::from(d) + more).clamp(0, 100) as u8, 0.0)
        });
    }

    /// The console `kind` (0: none) at `drive`.
    pub fn set_console(&mut self, kind: u8, drive: u8, rate: u32) {
        self.set(kind, drive, |d| {
            let r = f64::from(rate);
            match kind {
                // Its transformers saturate the lows first.
                1 => Stage::new(Some(Biquad::low_shelf(r, 120.0, 5.0)), [Some(Biquad::low_shelf(r, 120.0, -4.6)), None], d.saturating_sub(12), 0.05),
                _ => Stage::new(None, [Some(Biquad::peak(r, 4500.0, 0.5, 0.6)), None], d.saturating_sub(8), 0.22),
            }
        });
    }

    fn set(&mut self, kind: u8, drive: u8, make: impl FnOnce(u8) -> Stage) {
        if self.asked == (kind, drive) {
            return;
        }
        if kind != 0 {
            let mut new = make(drive);
            if let Some(old) = &self.stage {
                // A knob on the move keeps the filters' memory.
                for (n, o) in new.after.iter_mut().chain([&mut new.before]).zip(old.after.iter().chain([&old.before])) {
                    if let (Some(n), Some(o)) = (n, o) {
                        n.z = o.z;
                    }
                }
                let turn = new.drive / old.drive;
                for (n, o) in new.mem.iter_mut().zip(&old.mem) {
                    let d = (o[1] - old.bias) * turn + new.bias;
                    *n = [o[0], d, (1.0 + d * d).sqrt()];
                }
            }
            self.stage = Some(Box::new(new));
        }
        self.asked = (kind, drive);
    }

    /// Interleaved stereo, in place. `off`: heard without it, as while it is bypassed.
    pub fn process(&mut self, buf: &mut [f32], rate: u32, off: bool) {
        let Some(stage) = &mut self.stage else { return };
        let to = f32::from(u8::from(self.asked.0 != 0 && !off));
        let step = 100.0 / rate.max(1) as f32;
        for f in buf.chunks_exact_mut(2) {
            self.wet = if self.wet < to { (self.wet + step).min(to) } else { (self.wet - step).max(to) };
            for (side, x) in f.iter_mut().enumerate() {
                let y = stage.run(side, *x);
                *x = if self.wet >= 1.0 { y } else { *x + (y - *x) * self.wet };
            }
        }
        if self.asked.0 == 0 && self.wet <= 0.0 {
            self.stage = None;
        }
    }

    /// As a song starts: at once what is asked, with nothing in memory.
    pub fn settle(&mut self) {
        self.wet = f32::from(u8::from(self.asked.0 != 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn all() -> Vec<(String, Analog)> {
        let mut v = Vec::new();
        for k in 1..=TAPES.len() as u8 {
            let mut a = Analog::default();
            a.set_tape(k, DRIVE, RATE);
            v.push((TAPES[usize::from(k) - 1].to_string(), a));
        }
        for k in 1..=CONSOLES.len() as u8 {
            let mut a = Analog::default();
            a.set_console(k, DRIVE, RATE);
            v.push((CONSOLES[usize::from(k) - 1].to_string(), a));
        }
        v.iter_mut().for_each(|a| a.1.settle());
        v
    }

    /// A second of a sine through `a`, and the level in dB of each of `at` (Hz) over the sine's own.
    fn heard(a: &Analog, hz: f64, peak: f64, at: &[f64]) -> Vec<f64> {
        let w = |f: f64, i: usize| 2.0 * PI * f * i as f64 / f64::from(RATE);
        let mut buf: Vec<f32> = (0..2 * RATE as usize).flat_map(|i| [(w(hz, i).sin() * peak) as f32; 2]).collect();
        a.clone().process(&mut buf, RATE, false);
        let last: Vec<f64> = buf.chunks_exact(2).skip(RATE as usize).map(|f| f64::from(f[0])).collect();
        at.iter()
            .map(|&f| {
                let (s, c) = last.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, v)| (s + v * w(f, i).sin(), c + v * w(f, i).cos()));
                20.0 * (2.0 * s.hypot(c) / last.len() as f64 / peak).max(1e-9).log10()
            })
            .collect()
    }

    #[test]
    fn a_stage_that_is_off_changes_nothing() {
        let mut a = Analog::default();
        let dry: Vec<f32> = (0..400).map(|i| (i as f32 * 0.37).sin()).collect();
        let mut buf = dry.clone();
        a.process(&mut buf, RATE, false);
        assert_eq!(buf, dry);
        // Switched off, it fades away in 10 ms, then leaves the sound alone again.
        a.set_tape(2, DRIVE, RATE);
        a.settle();
        a.set_tape(0, DRIVE, RATE);
        let mut long = vec![0.1f32; 2 * 600];
        a.process(&mut long, RATE, false);
        assert!(a.stage.is_none());
        let mut buf = dry.clone();
        a.process(&mut buf, RATE, false);
        assert_eq!(buf, dry);
    }

    #[test]
    fn a_usual_level_keeps_its_tone() {
        for (name, a) in all() {
            for hz in [100.0, 440.0, 1000.0, 5000.0] {
                let db = heard(&a, hz, 0.1, &[hz])[0];
                assert!(db.abs() < 2.4, "{name}: {hz} Hz at {db:.2} dB");
            }
            // The top falls as it does on each machine, and never rises.
            let top = heard(&a, 15_000.0, 0.1, &[15_000.0])[0];
            assert!((-9.0..1.0).contains(&top), "{name}: 15 kHz at {top:.2} dB");
        }
    }

    #[test]
    fn a_loud_sound_gets_harmonics_not_folded_ones() {
        for (name, a) in all() {
            let h = heard(&a, 1000.0, 0.9, &[2000.0, 3000.0]);
            assert!((-45.0..-15.0).contains(&h[1]), "{name}: third harmonic at {:.1} dB", h[1]);
            // The consoles sit off centre: an even harmonic; tape has none.
            assert_eq!(h[0] > -60.0, CONSOLES.contains(&name.as_str()), "{name}: second harmonic at {:.1} dB", h[0]);
            // 7 kHz: its seventh harmonic (49 kHz) folds down to 4900 Hz.
            let folded = heard(&a, 7000.0, 0.9, &[4900.0])[0];
            assert!(folded < -50.0, "{name}: folded at {folded:.1} dB");
        }
    }

    /// Full of noise at +20 dB and through every setting: finite and bounded, and silent again after.
    #[test]
    fn it_never_runs_away() {
        let mut seed = 1u32;
        let mut a = Analog::default();
        for (n, drive) in (0..40u8).map(|n| (n, n * 5 % 101)) {
            if n % 2 == 0 { a.set_tape(n / 2 % 4, drive, RATE) } else { a.set_console(n / 2 % 3, drive, RATE) }
            let mut buf: Vec<f32> = (0..2000)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed as f32 / u32::MAX as f32 - 0.5) * 20.0
                })
                .collect();
            a.process(&mut buf, RATE, false);
            assert!(buf.iter().all(|x| x.is_finite() && x.abs() < 40.0));
        }
        a.set_tape(1, 100, RATE);
        let mut quiet = vec![0.0f32; 2 * RATE as usize];
        a.process(&mut quiet, RATE, false);
        assert!(quiet[quiet.len() - 200..].iter().all(|x| x.abs() < 1e-6));
    }
}
