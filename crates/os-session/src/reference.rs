// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The reference track: a finished song heard in place of the mix, at the same place of the song and as loud as the
//! mix has been since playback started (`os_dsp::loudness`). Of what is played only: a recording or an export never
//! has it.

use std::path::Path;
use std::sync::Arc;

use os_dsp::loudness::{measure, Reading, SILENT};
use os_dsp::resample::{read, Quality};

/// Going from one to the other, and into the sound after a jump, s.
const FADE: f32 = 0.01;
/// The level follows the mix's this fast, s.
const FOLLOW: f32 = 0.4;

pub struct Sound {
    /// Stereo frames at `rate`.
    audio: Vec<f32>,
    rate: u32,
    pub reading: Reading,
}

/// Reads a file for playing at `rate`.
pub fn load(path: &Path, rate: u32) -> Result<Sound, String> {
    let s = os_engine::sample::load_shared(path).map_err(|e| e.to_string())?;
    let ratio = f64::from(s.rate) / f64::from(rate);
    let frames = (s.frames() as f64 / ratio) as usize;
    if frames == 0 {
        return Err("the file has no sound".into());
    }
    let audio: Vec<f32> = if s.rate == rate {
        s.left.iter().zip(&s.right).flat_map(|(l, r)| [*l, *r]).collect()
    } else {
        (0..frames).flat_map(|i| <[f32; 2]>::from(read(&s.left, &s.right, i as f64 * ratio, ratio, Quality::Exact))).collect()
    };
    let reading = measure(&audio, rate);
    Ok(Sound { audio, rate, reading })
}

/// The gain that makes `r` as loud as a mix of `mix` LUFS, its peaks kept under 0 dB.
pub fn matched(mix: f64, r: &Reading) -> f32 {
    if r.integrated <= SILENT {
        return 1.0;
    }
    let mix = if mix <= SILENT { -14.0 } else { mix };
    10f64.powf((mix - r.integrated).min(-r.peak).clamp(-40.0, 20.0) / 20.0) as f32
}

/// What the interface chose (`Transport::set_reference`).
#[derive(Clone, Default)]
pub struct Choice {
    pub sound: Option<Arc<Sound>>,
    pub on: bool,
}

/// The playback's side: puts the reference in the place of the mix.
#[derive(Default)]
pub struct Swap {
    buf: Vec<f32>,
    /// How much of the reference is heard, and its fade-in after a jump, 0..=1.
    amount: f32,
    fade: f32,
    gain: Option<f32>,
    /// The frame it would go on from.
    next: u64,
}

impl Swap {
    /// The frames `s`, `w` samples each, that start at the song's frame `at`, with the reference instead as chosen;
    /// none when they stay as they are. `mix`: the mix's loudness; `held`: the song is paused.
    pub fn run(&mut self, s: &[f32], w: usize, at: u64, held: bool, mix: f64, rate: u32, c: &Choice) -> Option<&[f32]> {
        let sound = c.sound.as_ref().filter(|x| x.rate == rate)?;
        if !c.on && self.amount == 0.0 {
            self.gain = None;
            return None;
        }
        let len = sound.audio.len() as u64 / 2;
        if at != self.next {
            self.fade = 0.0;
        }
        let step = 1.0 / (FADE * rate as f32);
        let aim = matched(mix, &sound.reading);
        let follow = 1.0 - (-1.0 / (FOLLOW * rate as f32)).exp();
        let mut gain = self.gain.unwrap_or(aim);
        self.buf.clear();
        self.buf.extend_from_slice(s);
        for (i, f) in self.buf.chunks_exact_mut(w).enumerate() {
            self.amount = if c.on { (self.amount + step).min(1.0) } else { (self.amount - step).max(0.0) };
            self.fade = if held { (self.fade - step).max(0.0) } else { (self.fade + step).min(1.0) };
            gain += (aim - gain) * follow;
            let k = ((at + i as u64) % len) as usize * 2;
            for (x, r) in f.iter_mut().zip(&sound.audio[k..k + 2]) {
                *x = *x * (1.0 - self.amount) + r * gain * self.amount * self.fade;
            }
        }
        self.gain = Some(gain);
        self.next = if held { at } else { at + (s.len() / w) as u64 };
        Some(&self.buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_loud_as_the_mix_and_in_its_place() {
        let rate = 48_000;
        let tone = |level: f32| -> Vec<f32> { (0..rate * 4).flat_map(|i| [(i as f32 * 1_000.0 * std::f32::consts::TAU / rate as f32).sin() * level; 2]).collect() };
        let (mix, song) = (tone(0.1), tone(0.8));
        let sound = Arc::new(Sound { reading: measure(&song, rate), audio: song, rate });
        let loud = measure(&mix, rate).integrated;
        let mut swap = Swap::default();
        let mut c = Choice { sound: Some(sound.clone()), on: false };
        assert!(swap.run(&mix[..2_000], 2, 0, false, loud, rate, &c).is_none(), "off: the mix");
        c.on = true;
        let mut heard = Vec::new();
        for (i, part) in mix.chunks(2_000).enumerate() {
            heard.extend_from_slice(swap.run(part, 2, i as u64 * 1_000, false, loud, rate, &c).unwrap());
        }
        assert!((measure(&heard, rate).integrated - loud).abs() < 0.2);
        assert!((heard[100_000] / sound.audio[100_000] - 0.125).abs() < 0.01, "the reference at the song's place");
        // Quieter than a loud mix, it is not pushed over 0 dB.
        assert!(matched(-3.0, &sound.reading) <= 1.26);
        c.on = false;
        swap.run(&mix[..2_000], 2, 0, false, loud, rate, &c);
        assert!(swap.run(&mix[..2_000], 2, 1_000, false, loud, rate, &c).is_none(), "off again");
    }
}
