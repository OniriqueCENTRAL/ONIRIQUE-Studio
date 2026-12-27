// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! An audio clip's menu ▸ Edit with ARA: the plugin plays the clips of the clip's mixer track in their place, from the
//! track's first slot, and opens on the clip (`os_session::ara`).

use os_host::ara::Request;
use os_session::ara;
use os_session::session::Session;

use crate::app::App;
use crate::control::command::Command;
use crate::edit::playlist::{clips, secs_per_tick};
use crate::mixer as mx;
use crate::playlist::{Cmd, PItem};

/// The clip menu's list of them, by name; one that says there is none.
pub fn menu_item(s: &Session, clip: usize) -> PItem {
    let mut found: Vec<(usize, &str)> = s.plugins.effects.iter().enumerate().filter(|(_, a)| ara::works(&a.desc) && !s.plugins.missing.contains(&a.desc.uid())).map(|(i, a)| (i, a.desc.name.as_str())).collect();
    found.sort_by_key(|f| f.1.to_lowercase());
    if found.is_empty() {
        return PItem::new("Edit with ARA (no ARA plugin found)", Cmd::Nothing).off();
    }
    PItem::sub("Edit with ARA", found.into_iter().map(|(i, name)| PItem::new(name.to_string(), Cmd::ClipAra(clip, i))).collect())
}

/// Opens clip `clip` in effect `index`, put first on the clip's mixer track unless it is there already.
pub fn edit(app: &mut App, clip: usize, index: usize) -> Option<String> {
    mx::track_ids(&mut app.state);
    let s = &app.state.session;
    let c = *clips(s).get(clip)?;
    let ch = ara::channel_of(s, &c)?;
    let name = s.plugins.effects.get(index)?.desc.name.clone();
    if !ara::as_is(s, ch, &c) {
        return Some(format!("{name} reads the clip's file itself: this clip is stretched, pitched, reversed or processed, so render it first (Make unique as sample)"));
    }
    // On the master it would take the place of the whole song.
    if ch.mixer_track == 0 {
        let row = s.project.channels.iter().position(|x| x.index == ch.index)?;
        mx::route_free(&mut app.state, &[row]);
    }
    let s = &app.state.session;
    let t = ara::channel_of(s, &c)?.mixer_track;
    let track = crate::edit::mixer::track(s, t)?;
    if track.lune.frozen != 0 {
        return Some("Unfreeze the track first".into());
    }
    let there = (0..os_model::SLOTS as u8).find(|&k| s.plugins.hosted.get(&crate::plugins::fx_key(t, k)).is_some_and(|h| h.ara.is_some()));
    if let Some(k) = there {
        show(app, t, k, ara::key(clip, &c));
        let other = app.state.session.plugins.hosted.get(&crate::plugins::fx_key(t, k)).map(|h| h.name.clone()).filter(|n| *n != name)?;
        return Some(format!("{other} plays the audio clips of this track already: remove it to use {name}"));
    }
    let free = (0..os_model::SLOTS).find(|&k| track.slots[k].is_none())?;
    let id = mx::id_of(&app.state, t)?;
    // The effects before the free slot each go one down.
    let mut list = vec![Command::AddEffect { track: id, slot: Some(free as u8), plugin: name.clone() }];
    list.extend((1..=free as u8).rev().map(|k| Command::MoveEffect { track: id, slot: k, to: k - 1 }));
    if let Err(e) = crate::control_ui::command(&mut app.state, "Edit with ARA", None, list) {
        return Some(e);
    }
    app.follow_ids(false, true);
    mx::effect_made(&mut app.state, t, 0, index, Some(ara::new_state()));
    app.state.ara_show = Some((t, ara::key(clip, &c)));
    Some(format!("{name} plays the audio clips of {}", crate::edit::mixer::name(&app.state.session, t)))
}

/// Opens the instance in slot `k` of track `t` on clip `key`.
fn show(app: &mut App, t: u16, k: u8, key: u64) {
    app.open_fx(t, k);
    if let Some(mut p) = app.state.session.plugins.hosted.get(&crate::plugins::fx_key(t, k)).and_then(|h| h.lock_between_blocks()) {
        p.ara_select(key);
    }
}

/// Every tick: the instances follow the clips, and their own play buttons and time lines move the song.
pub fn tick(app: &mut App) {
    ara::follow(&mut app.state.session);
    if let Some((t, key)) = app.state.ara_show.take() {
        if let Some(mut p) = app.state.session.plugins.hosted.get(&crate::plugins::fx_key(t, 0)).and_then(|h| h.lock_between_blocks()) {
            p.ara_select(key);
        }
    }
    for r in ara::requests(&mut app.state.session) {
        match r {
            Request::Play => {
                let at = app.state.session.song_pos;
                app.play_song_from(at);
            }
            Request::Stop => app.state.session.transport.stop(),
            Request::Seek(at) => {
                let tick = (at.max(0.0) / secs_per_tick(&app.state.session)).round() as u32;
                app.state.set_song_mode(true);
                app.set_song_pos(tick, true);
            }
            Request::Edited => {}
        }
        app.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::{fx_key, load_file, Available};

    const RATE: u32 = 48000;

    fn heard(a: &App) -> Vec<f32> {
        let p = crate::rack::play_project(&a.state);
        let mut e = os_engine::Engine::with_instruments(&p, &mut os_engine::SampleLibrary::new(None), RATE, os_engine::PlayMode::Song, &a.state.session.plugins.instruments());
        crate::effect_ports::attach_effects(&mut e, &p, a.state.session.plugins.effects());
        e.render_all(512).chunks(2).map(|f| f[0]).collect()
    }

    fn settle(a: &mut App) {
        for _ in 0..60 {
            a.plugin_tick();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// ARA's own test plug-in (`os-vst3`, `plays_clips_through_ara`) added from a clip's menu: it plays the clip where
    /// and as loud as the sampler did, in place of what else the track plays there, and still does once the project is
    /// saved and opened. The effect the track had comes after it.
    #[test]
    #[ignore = "needs ONIRIQUE_ARA"]
    fn a_clip_is_edited_through_ara() {
        let dir = std::env::temp_dir().join(format!("onirique-ara-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tone = |name: &str, hz: f64| {
            let v: Vec<f32> = (0..RATE * 2).flat_map(|i| [(f64::from(i) * hz * std::f64::consts::TAU / f64::from(RATE)).sin() as f32 * 0.4; 2]).collect();
            let p = dir.join(name);
            os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&p).unwrap(), RATE, &v).unwrap();
            p.to_string_lossy().into_owned()
        };
        let lib = load_file(std::path::Path::new(&std::env::var("ONIRIQUE_ARA").expect("ONIRIQUE_ARA")), os_host::Format::Vst3).unwrap();
        let desc = lib.plugins()[0].clone();
        let open = || {
            let mut a = App::new(None);
            a.state.session.plugins.set_rate(RATE);
            a.state.session.plugins.effects.push(Available { lib: lib.clone(), desc: desc.clone() });
            a
        };
        let mut a = open();
        mx::track_ids(&mut a.state);
        let to = mx::id_of(&a.state, 1);
        let add = |path, track, position| Command::AddAudioClip { path, track, position, mixer: to };
        crate::control_ui::command(&mut a.state, "Add", None, vec![add(tone("Voix.wav", 220.0), 1, 384), add(tone("Autre.wav", 300.0), 2, 0)]).unwrap();
        crate::control_ui::edit(&mut a.state, "Clip", crate::control::command::Region::Project, |s| {
            s.session.project.get_mut().mixer[1].slots[0] = Some(os_model::SlotPlugin { id: os_model::Id::NONE, name: "Effet".into(), state: Vec::new() });
            let c = &mut crate::playlist::arr_mut(&mut s.session).clips;
            c[0].set_gain(0.5);
            c[1].props.reverse = true;
        });
        settle(&mut a);
        // Each alone.
        let alone = |a: &mut App, i: usize| {
            crate::playlist::arr_mut(&mut a.state.session).clips[i].muted = true;
            settle(a);
            let v = heard(a);
            crate::playlist::arr_mut(&mut a.state.session).clips[i].muted = false;
            v
        };
        let (voice, other) = (alone(&mut a, 1), alone(&mut a, 0));
        settle(&mut a);
        let index = a.state.session.plugins.effect_index(&desc.name).unwrap();
        assert!(edit(&mut a, 1, index).unwrap().contains("reversed"));
        let said = edit(&mut a, 0, index).unwrap();
        assert!(said.contains("plays the audio clips"), "{said}");
        let right = |a: &mut App, at: &str| {
            settle(a);
            let h = &a.state.session.plugins.hosted;
            assert!(h[&fx_key(1, 0)].ara.is_some() && a.state.session.project.mixer[1].slots[1].as_ref().is_some_and(|s| s.name == "Effet"), "{at}");
            let out = heard(a);
            let (start, end) = (voice.iter().position(|v| v.abs() > 1e-3).unwrap(), voice.iter().rposition(|v| v.abs() > 1e-3).unwrap());
            for i in (start + 500..end - 500).step_by(101) {
                assert!((out[i] - voice[i]).abs() < 0.01, "{at}: the clip at {i}: {} for {}", out[i], voice[i]);
            }
            for i in (500..start - 500).step_by(101) {
                assert!((out[i] - other[i]).abs() < 0.01, "{at}: the rest at {i}: {} for {}", out[i], other[i]);
            }
        };
        right(&mut a, "added");
        // The same clip again: its window only.
        assert_eq!(edit(&mut a, 0, index), None);
        assert_eq!(a.state.session.project.mixer[1].slots.iter().flatten().count(), 2);
        let file = dir.join("Essai.onir");
        a.save_to(file.clone());
        drop(a);
        let mut a = open();
        a.open(file);
        let t0 = std::time::Instant::now();
        while a.state.session.loading.is_some() && t0.elapsed().as_secs() < 30 {
            a.plugin_tick();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        right(&mut a, "opened again");
        let _ = std::fs::remove_dir_all(dir);
    }
}
