// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! FL Studio's presets (`crate::fst`) onto the tracks: dropped from the desktop or the browser, or chosen in a track's
//! menu. A mixer track preset is put on the track, an effect in one of its slots, an instrument in a new channel.

use std::path::{Path, PathBuf};

use crate::app::{Action, App, Win};
use crate::dialog::Then;
use crate::fst::{read, Fst};
use crate::mixer::{MCmd, MHit};

pub const LABEL: &str = "FL Studio preset (.fst)...";

/// The mixer track under the mouse: its strip, or the one a playlist track is heard on; the current one elsewhere in the
/// mixer.
fn aimed(app: &App) -> Option<u16> {
    let (x, y) = app.mouse;
    let s = &app.state;
    if let Some(n) = crate::mixer::slot_drag::strip_at(app, x, y) {
        return Some(n);
    }
    match app.top_hit(x, y)?.win? {
        Win::Mixer => Some(s.selected_mixer),
        Win::Playlist => {
            let grid = app.pl_grid().filter(|g| y >= g.y && y < g.bottom())?;
            let t = crate::playlist::PGeom::new(s, grid).track_at(y);
            match crate::lune::heard(s, &[t])[0] {
                crate::lune::Heard::On(n) => Some(n),
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn dropped(app: &mut App, path: &Path) -> Option<String> {
    let slot = match app.top_hit(app.mouse.0, app.mouse.1).map(|h| &h.action) {
        Some(Action::Mix(MHit::SlotName(k) | MHit::SlotArrow(k))) => Some(*k),
        _ => None,
    };
    let track = if slot.is_some() { Some(app.state.selected_mixer) } else { aimed(app) };
    open(app, path, track, slot)
}

/// Asks for a preset for mixer track `n`, in FL Studio's own folder.
pub fn dialog(app: &mut App, n: u16) {
    use crate::filedlg::{FileDlg, Mode};
    let dir = crate::fl_import::presets();
    app.file_dialog(FileDlg::new(Mode::Open, "FL Studio preset", "FL Studio preset", Then::OpenFst(n)).filter("FL Studio preset", &[crate::fst::EXT]).start(dir.as_deref()));
}

pub fn chosen(app: &mut App, n: u16, path: PathBuf) -> Option<String> {
    open(app, &path, Some(n), None)
}

fn open(app: &mut App, path: &Path, track: Option<u16>, slot: Option<u8>) -> Option<String> {
    let name = crate::presets::shown_name(path);
    match read(path) {
        Err(e) => Some(format!("{name}: {e}")),
        Ok(Fst::Track(_)) => match track {
            Some(n) => crate::mixer::run(app, MCmd::OpenState(n, path.to_path_buf())),
            None => Some(format!("{name}: drop it on a mixer track, or on a track of the arranger that plays through one")),
        },
        Ok(Fst::Effect(p)) => Some(effect(app, track.unwrap_or(app.state.selected_mixer), slot, p, &name)),
        Ok(Fst::Channel(_)) => crate::channel_states::add(app, path),
    }
}

/// Effect `p` into slot `slot` of track `n`, else its first free one; one undo step.
fn effect(app: &mut App, n: u16, slot: Option<u8>, p: os_model::SlotPlugin, name: &str) -> String {
    let s = &mut app.state;
    crate::mixer::track_ids(s);
    let free = || crate::mixer::track(&s.session, n).and_then(|m| m.slots.iter().position(Option::is_none)).map(|k| k as u8);
    let Some(k) = slot.or_else(free) else { return "Every slot of this track is in use".into() };
    crate::control_ui::edit_app(app, "Add effect", crate::control::command::Region::Track(n), |app| {
        let ses = &mut app.state.session;
        if crate::mixer::track(ses, n).is_some_and(|m| m.slots[usize::from(k)].is_some()) {
            crate::edit::mixer::clear_slot(ses, n, k);
        }
        if let Some(m) = crate::edit::mixer::track_mut(ses, n) {
            m.slots[usize::from(k)] = Some(p);
        }
        crate::edit::mixer::changed(ses);
    });
    crate::mixer::select(&mut app.state, n, false);
    app.state.session.dirty = true;
    app.invalidate();
    format!("{name} in slot {} of {}", k + 1, crate::edit::mixer::name(&app.state.session, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preset of an effect goes in the first free slot of the track it is let go on, as one undo step; what it holds is
    /// what the slot has.
    #[test]
    fn an_effect_preset_fills_a_slot() {
        let state = [5u8, 0, 0, 0, 1, 2, 3];
        let text = |t: &str| t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let var = |id: u8, d: &[u8]| [&[id, d.len() as u8], d].concat();
        let preset = |instrument: bool| {
            let mut rec = [0u8; 52];
            rec[16] = if instrument { 0x51 } else { 0x41 };
            let ev = [var(199, b"24.1.2\0"), var(201, &text("Fruity Limiter")), var(212, &rec), var(213, &state)].concat();
            [b"FLhd\x06\0\0\0\x30\0\0\0\x60\0FLdt".as_slice(), &(ev.len() as u32).to_le_bytes(), &ev].concat()
        };
        let dir = std::env::temp_dir().join(format!("onirique-fst-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (fx, synth) = (dir.join("Glue.fst"), dir.join("Pad.fst"));
        std::fs::write(&fx, preset(false)).unwrap();
        std::fs::write(&synth, preset(true)).unwrap();
        let mut a = App::new(None);
        crate::control_ui::command(&mut a.state, "Insert", None, vec![crate::control::command::Command::AddTrack { at: None }]).unwrap();
        let slots = |a: &App| crate::mixer::track(&a.state.session, 1).unwrap().slots.iter().flatten().map(|p| (p.name.clone(), p.state.clone())).collect::<Vec<_>>();
        assert_eq!(chosen(&mut a, 1, fx.clone()).unwrap(), "Glue in slot 1 of Bus 1");
        chosen(&mut a, 1, fx);
        assert_eq!(slots(&a), vec![("Fruity Limiter".to_string(), state.to_vec()); 2]);
        crate::history_ui::undo(&mut a.state);
        assert_eq!(slots(&a).len(), 1);
        let n = a.state.session.project.channels.len();
        chosen(&mut a, 1, synth);
        let ch = &a.state.session.project.channels[n];
        assert_eq!((ch.name.as_deref(), ch.plugin.as_deref(), ch.plugin_state.as_deref()), (Some("Pad"), Some("Fruity Limiter"), Some(&state[..])));
        let _ = std::fs::remove_dir_all(dir);
    }
}
