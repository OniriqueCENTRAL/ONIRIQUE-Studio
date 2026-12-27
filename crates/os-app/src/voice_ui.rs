// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! ADD ▸ Voice track: a mixer track ready to record a voice, in one undo step. It takes the microphone, goes through an
//! equaliser and a compressor, sends to a reverb and a delay every voice track shares, and is armed, with the count-in
//! on. The effects are the project file's own kinds, so a `.flp` export keeps them.

use os_engine::effects::{delay, dynamics, eq, reverb};
use os_model::SlotPlugin;

use crate::app::{App, State};
use crate::control::command::{Command, LinkIn, Taken};
use crate::edit::mixer as mx;

pub const LABEL: &str = "Voice track";
const REVERB: &str = "Voice reverb";
const DELAY: &str = "Voice delay";
/// The sends: about -14 and -18 dB.
const TO_REVERB: f64 = 0.4;
const TO_DELAY: f64 = 0.33;

fn slot(name: &str, state: Vec<u8>) -> Option<SlotPlugin> {
    Some(SlotPlugin { id: os_model::Id::NONE, name: name.into(), state })
}

/// No rumble under 90 Hz, a little less mud, a little more air.
fn equaliser() -> Vec<u8> {
    use lemon_parametric_eq_2::params as p;
    let mut b = p::default_state();
    let bands = [
        (0, eq::Band { kind: eq::HIGH_PASS, freq: eq::freq_pos(90.0), width: eq::default_width(eq::HIGH_PASS), db: 0.0, order: 0 }),
        (2, eq::Band { freq: eq::freq_pos(300.0), db: -2.0, ..eq::Band::default_for(2) }),
        (6, eq::Band { freq: eq::freq_pos(10_000.0), db: 2.5, ..eq::Band::default_for(6) }),
    ];
    for (k, band) in bands {
        let s = band.stored();
        for (i, v) in [s.level, s.freq, s.width, s.kind, s.order].into_iter().enumerate() {
            p::set_field(&mut b, 1 + 7 * i + k, v);
        }
    }
    b
}

/// 4:1 over -19 dB, 5 ms in, 120 ms out, 4 dB given back; nothing over 0 dB.
fn compressor() -> Vec<u8> {
    use lemon_limiter::params as p;
    let mut b = p::default_state();
    for (k, v) in [(dynamics::GAIN, 1209), (dynamics::COMP_THRES, 260), (dynamics::COMP_RATIO, 556), (dynamics::COMP_ATT, 2015)] {
        p::set_field(&mut b, k + 1, v);
    }
    b
}

/// A 1.8 s plate, 20 ms after the voice, without lows: its sound alone.
fn plate() -> Vec<u8> {
    let mut s = reverb::Settings::default();
    for (k, v) in [(reverb::LOW_CUT, 250), (reverb::HIGH_CUT, 80), (reverb::PREDELAY, 8), (reverb::DECAY, 18), (reverb::DRY, 0), (reverb::EARLY, 64)] {
        s.knobs[k] = v;
    }
    s.to_state()
}

/// A quarter note from side to side, a few repeats: its sound alone.
fn echoes() -> Vec<u8> {
    let mut s = delay::Settings::default();
    for (k, v) in [(delay::TYPE, delay::PING_PONG), (delay::SYNC, 1), (delay::KEEP_PITCH, 1), (delay::TIME, 192), (delay::FEEDBACK, 1_800), (delay::DRY, 0)] {
        s.v[k] = v;
    }
    s.to_state()
}

/// The microphone: the input another track has, else the device's first one.
fn microphone(s: &State) -> Option<i32> {
    let used = s.session.project.mixer.iter().map(|m| m.audio_in).find(|&i| i >= 0);
    used.or_else(|| mx::input_choices(crate::device::input_source().as_ref()).1.first().map(|i| i.0))
}

impl App {
    pub fn new_voice_track(&mut self) -> String {
        let input = microphone(&self.state);
        let s = &mut self.state;
        crate::control_ui::settle_ids(s);
        let find = |s: &State, name: &str| s.session.project.mixer.iter().find(|m| m.index != 0 && m.name.as_deref() == Some(name)).map(|m| m.id.0);
        let (reverb, delay) = (os_ui::lang::tr(REVERB).into_owned(), os_ui::lang::tr(DELAY).into_owned());
        let shared = [find(s, &reverb), find(s, &delay)];
        let n = 1 + shared.iter().filter(|x| x.is_none()).count();
        let voice = os_ui::lang::tr("Voice").into_owned();
        let count = s.session.project.mixer.iter().filter(|m| m.name.as_deref().is_some_and(|x| x == voice || x.strip_prefix(&voice).is_some_and(|r| r.trim().parse::<u32>().is_ok()))).count();
        let name = if count == 0 { voice } else { format!("{voice} {}", count + 1) };
        let on = crate::track_links::new_tracks(&s.session).next();
        let mut at = None;
        let then = |s: &State, r: &[serde_json::Value]| {
            let mut ids = r.iter().filter_map(|v| v["track"].as_u64()).map(|v| v as u32);
            let Some(id) = ids.next() else { return Vec::new() };
            let made = |id: u32| s.session.project.mixer.iter().find(|m| m.id.0 == id).cloned();
            let mut c = Vec::new();
            let mut put = |t: Option<os_model::MixerTrack>| c.extend(t.map(|t| Command::Put(Box::new(Taken::Track(Box::new(t))))));
            let mut track = made(id);
            if let Some(m) = &mut track {
                (m.name, m.color) = (Some(name.clone()), Some(os_model::Rgb::new(0xc8, 0x4c, 0x36)));
                m.audio_in = input.unwrap_or(-1);
                // What is recorded is the voice as it came in: the effects stay changeable.
                m.rec_source = os_model::REC_EXTERNAL;
                m.slots[0] = slot("Fruity Parametric EQ 2", equaliser());
                m.slots[1] = slot("Fruity Limiter", compressor());
                at = Some(m.index);
            }
            put(track);
            let sends: Vec<u32> = shared.iter().zip([(&reverb, "Fruity Reeverb 2", plate()), (&delay, "Fruity Delay 3", echoes())]).filter_map(|(old, (name, fx, state))| {
                old.or_else(|| {
                    let mut t = made(ids.next()?)?;
                    t.name = Some(name.clone());
                    t.slots[0] = slot(fx, state);
                    let id = t.id.0;
                    put(Some(t));
                    Some(id)
                })
            }).collect();
            c.extend(sends.into_iter().zip([TO_REVERB, TO_DELAY]).map(|(to, level)| Command::SetSend { from: id, to, level: Some(level) }));
            if let Some(t) = on {
                let mut p = crate::playlist::track_cmd(t);
                if let Command::SetPlaylistTrack { link, name: n, .. } = &mut p {
                    (*link, *n) = (Some(LinkIn { mixer: Some(id), channel: None }), Some(name.clone()));
                }
                c.push(p);
            }
            c
        };
        if let Err(e) = crate::control_ui::command_then(s, "New voice track", vec![Command::AddTrack { at: None }; n], then) {
            return e;
        }
        let Some(m) = at else { return String::new() };
        mx::changed(&mut s.session);
        crate::mixer::select(s, m, false);
        if let Some(t) = on {
            s.playlist.track = t;
        }
        s.session.settings.set_check(&crate::prefs::REC_COUNT_IN, true);
        self.arm_tracks(&[m], true);
        match input {
            Some(_) => "Voice track ready: press Record, then Play; the count-in gives you a bar".into(),
            None => "Voice track ready, but no microphone was found: choose it in the track's input, in the mixer".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_track_is_ready_and_shares_its_reverb() {
        let mut app = App::new(None);
        let before = mx::inserts(&app.state.session);
        app.new_voice_track();
        app.new_voice_track();
        let s = &app.state.session;
        assert_eq!(mx::inserts(s), before + 4, "two voices, one reverb, one delay");
        let at = |n: &str| s.project.mixer.iter().find(|m| m.name.as_deref() == Some(n)).unwrap();
        let (one, two, reverb, delay) = (at("Voice"), at("Voice 2"), at(REVERB), at(DELAY));
        for v in [one, two] {
            assert!(v.armed && v.routes.contains(&reverb.index) && v.routes.contains(&delay.index) && v.routes.contains(&0));
            assert!(crate::track_links::audio_tracks_of(s, v.index).len() == 1);
        }
        // Every effect reads its state, and they do what is said of them.
        for m in [one, reverb, delay] {
            for p in m.slots.iter().flatten() {
                assert!(os_engine::effects::from_slot(&p.name, &p.state, 48_000).is_some(), "{}", p.name);
            }
        }
        let gain = |hz: f32, level: f32| {
            let mut buf: Vec<f32> = (0..48_000).flat_map(|i| [(i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin() * level; 2]).collect();
            for p in one.slots.iter().flatten() {
                let mut fx = os_engine::effects::from_slot(&p.name, &p.state, 48_000).unwrap();
                buf.chunks_mut(1024).for_each(|c| fx.process(c));
            }
            20.0 * (buf[48_000..].iter().fold(0.0f32, |a, x| a.max(x.abs())) / level).log10()
        };
        assert!(gain(40.0, 0.05) < -6.0, "{}", gain(40.0, 0.05));
        assert!((2.0..6.0).contains(&gain(1_000.0, 0.02)), "{}", gain(1_000.0, 0.02));
        assert!((-9.0..-1.0).contains(&gain(1_000.0, 0.6)), "{}", gain(1_000.0, 0.6));
        crate::history_ui::undo(&mut app.state);
        assert_eq!(mx::inserts(&app.state.session), before + 3, "one step");
    }
}
