// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The correction of loudspeakers or headphones: an equaliser read from the text file the measuring programs write
//! (Equalizer APO's form, which Room EQ Wizard and AutoEq export):
//!
//! ```text
//! Preamp: -6.2 dB
//! Filter 1: ON PK Fc 105 Hz Gain -3.5 dB Q 0.70
//! Filter 2: ON HSC Fc 10000 Hz Gain 2.0 dB Q 0.70
//! ```

use crate::analog::Biquad;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// How many filters a file may hold.
pub const MOST: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Peak,
    Low,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Filter {
    kind: Kind,
    hz: f64,
    db: f64,
    q: f64,
}

/// What a file asks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    /// Its preamp, dB; without one, what its largest boost adds is taken off, so nothing clips.
    db: f64,
    filters: [Option<Filter>; MOST],
}

impl Curve {
    /// Reads `text`. What it can't follow is an error, never left out: half a correction is a wrong one.
    pub fn parse(text: &str) -> Result<Curve, String> {
        let mut preamp = None;
        let mut found = Vec::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['#', '*'])) {
            let Some((head, rest)) = line.split_once(':') else { continue };
            let words: Vec<String> = rest.split_whitespace().map(|w| w.replace(',', ".")).collect();
            let after = |name: &str| words.iter().position(|w| w.eq_ignore_ascii_case(name)).and_then(|i| words.get(i + 1)?.parse::<f64>().ok());
            let head = head.trim().to_ascii_lowercase();
            if head == "preamp" {
                preamp = Some(words.first().and_then(|w| w.parse::<f64>().ok()).filter(|v| (-60.0..=20.0).contains(v)).ok_or_else(|| format!("\"{line}\" is not understood"))?);
            } else if head.starts_with("filter") {
                if words.first().is_none_or(|w| !w.eq_ignore_ascii_case("ON")) || words.get(1).is_none_or(|w| w.eq_ignore_ascii_case("None")) {
                    continue;
                }
                let kind = match words[1].to_ascii_uppercase().as_str() {
                    "PK" | "PEQ" => Kind::Peak,
                    "LS" | "LSC" => Kind::Low,
                    "HS" | "HSC" => Kind::High,
                    k => return Err(format!("filters of the kind {k} are not supported")),
                };
                let q = after("Q").or((kind != Kind::Peak).then_some(FRAC_1_SQRT_2));
                match (after("Fc"), after("Gain"), q) {
                    (Some(hz), Some(db), Some(q)) if (5.0..=24_000.0).contains(&hz) && db.abs() <= 30.0 && (0.05..=50.0).contains(&q) => found.push(Filter { kind, hz, db, q }),
                    _ => return Err(format!("\"{line}\" is not understood")),
                }
            } else if ["graphiceq", "channel", "include", "convolution", "copy"].contains(&head.as_str()) {
                return Err(format!("\"{head}\" is not supported: export the correction as parametric filters, the same for both sides"));
            }
        }
        if found.is_empty() {
            return Err("no filter in this file".into());
        }
        if found.len() > MOST {
            return Err(format!("{} filters, {MOST} at most", found.len()));
        }
        let boost = found.iter().fold(0.0, |m: f64, f| m.max(f.db));
        let mut filters = [None; MOST];
        filters.iter_mut().zip(&found).for_each(|(a, b)| *a = Some(*b));
        Ok(Curve { db: preamp.unwrap_or(-boost), filters })
    }

    /// Its filters' gain at `hz`, dB, without the preamp: the shape a screen shows.
    pub fn shape(&self, hz: f64) -> f64 {
        const RATE: f64 = 96_000.0;
        self.filters.iter().flatten().map(|f| f.at(RATE).db(2.0 * PI * hz / RATE)).sum()
    }
}

impl Filter {
    fn at(&self, rate: f64) -> Biquad {
        let (w, g) = (2.0 * PI * self.hz.min(rate * 0.46) / rate, 10f64.powf(self.db / 40.0));
        let (c, k) = (w.cos(), w.sin() / (2.0 * self.q));
        if self.kind == Kind::Peak {
            return Biquad::new([1.0 + k * g, -2.0 * c, 1.0 - k * g], [1.0 + k / g, -2.0 * c, 1.0 - k / g]);
        }
        // A high shelf is a low one seen from the other end of the spectrum.
        let (c, turn, k) = if self.kind == Kind::Low { (c, 1.0, 2.0 * g.sqrt() * k) } else { (-c, -1.0, 2.0 * g.sqrt() * k) };
        Biquad::new(
            [g * ((g + 1.0) - (g - 1.0) * c + k), turn * 2.0 * g * ((g - 1.0) - (g + 1.0) * c), g * ((g + 1.0) - (g - 1.0) * c - k)],
            [(g + 1.0) + (g - 1.0) * c + k, turn * -2.0 * ((g - 1.0) + (g + 1.0) * c), (g + 1.0) + (g - 1.0) * c - k],
        )
    }
}

/// A curve at work. It fades out, takes the new curve and fades in, so a switch never clicks; nothing is allocated.
#[derive(Debug, Clone)]
pub struct Corrector {
    gain: f64,
    filters: [Option<Biquad>; MOST],
    wet: f64,
}

impl Default for Corrector {
    fn default() -> Corrector {
        Corrector { gain: 1.0, filters: [None; MOST], wet: 0.0 }
    }
}

impl Corrector {
    /// Takes `curve` (none: no correction). Only once `silent`.
    pub fn set(&mut self, curve: Option<Curve>, rate: u32) {
        *self = Corrector::default();
        if let Some(c) = curve {
            self.gain = 10f64.powf(c.db / 20.0);
            self.filters = c.filters.map(|f| f.map(|f| f.at(f64::from(rate.max(1)))));
        }
    }

    /// Faded out: `set` can't be heard as a click.
    pub fn silent(&self) -> bool {
        self.wet <= 0.0 || self.filters[0].is_none()
    }

    /// The output pair `pair` of `buf`'s frames of `width`, in place; `on` fades it in, else out.
    pub fn process(&mut self, buf: &mut [f32], width: usize, pair: usize, on: bool) {
        if 2 * pair + 2 > width || self.filters[0].is_none() || (self.wet <= 0.0 && !on) {
            return;
        }
        let (to, step) = (f64::from(u8::from(on)), 1.0 / 480.0);
        for f in buf.chunks_exact_mut(width) {
            self.wet = if self.wet < to { (self.wet + step).min(to) } else { (self.wet - step).max(to) };
            for (side, x) in f[2 * pair..2 * pair + 2].iter_mut().enumerate() {
                let dry = f64::from(*x);
                let y = self.filters.iter_mut().map_while(Option::as_mut).fold(dry * self.gain, |v, b| b.run(side, v));
                *x = (dry + (y - dry) * self.wet) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "Filter Settings file\nPreamp: -6,0 dB\nFilter 1: ON PK Fc 1000 Hz Gain -6.0 dB Q 1.00\nFilter 2: ON LSC Fc 100 Hz Gain 6 dB Q 0.707\nFilter 3: ON HSC Fc 8000 Hz Gain 3 dB Q 0.707\nFilter 4: OFF PK Fc 50 Hz Gain -9 dB Q 2\nFilter 5: ON None\n";

    /// The level of a sine at `hz` through `curve`, dB.
    fn level(curve: Curve, hz: f64) -> f64 {
        let mut c = Corrector::default();
        c.set(Some(curve), 48_000);
        let mut v: Vec<f32> = (0..48_000).flat_map(|i| [(0.25 * (2.0 * PI * hz * i as f64 / 48_000.0).sin()) as f32; 2]).collect();
        c.process(&mut v, 2, 0, true);
        20.0 * f64::from(v[48_000..].iter().fold(0f32, |m, x| m.max(x.abs())) / 0.25).log10()
    }

    #[test]
    fn a_file_corrects_the_level_at_each_pitch() {
        let c = Curve::parse(FILE).unwrap();
        for (hz, db) in [(30.0, 0.0), (1000.0, -12.0), (350.0, -6.3), (15_010.0, -3.0)] {
            assert!((level(c, hz) - db).abs() < 0.6, "{hz} Hz: {} dB, not {db}", level(c, hz));
        }
        let bare = Curve::parse("Filter: ON PK Fc 200 Hz Gain 4 dB Q 1").unwrap();
        assert!(level(bare, 200.0).abs() < 0.1, "no preamp: the boost is taken off");
    }

    #[test]
    fn what_a_file_asks_beyond_it_is_refused() {
        for (text, why) in [("", "no filter"), ("Channel: L\nFilter: ON PK Fc 200 Hz Gain 4 dB Q 1", "channel"), ("GraphicEQ: 20 -1; 30 -2", "graphiceq"), ("Filter 1: ON HP Fc 30 Hz", "HP"), ("Filter 1: ON PK Fc 30 Hz Gain x dB Q 1", "not understood")] {
            assert!(Curve::parse(text).is_err_and(|e| e.contains(why)), "{text}: {:?}", Curve::parse(text));
        }
    }

    /// Switching it leaves no jump, and it leaves the other outputs alone.
    #[test]
    fn it_fades_in_and_out() {
        let mut c = Corrector::default();
        c.set(Some(Curve::parse(FILE).unwrap()), 48_000);
        let mut v = vec![0.5f32; 4 * 4096];
        let (a, b) = v.split_at_mut(4 * 2048);
        c.process(a, 4, 0, true);
        assert!(!c.silent());
        c.process(b, 4, 0, false);
        assert!(c.silent() && v[v.len() - 4] == 0.5);
        assert!(v.chunks(4).all(|f| f[2..] == [0.5, 0.5]));
        assert!(v.chunks(4).zip(v[4..].chunks(4)).all(|(a, b)| (a[0] - b[0]).abs() < 0.01));
    }
}
