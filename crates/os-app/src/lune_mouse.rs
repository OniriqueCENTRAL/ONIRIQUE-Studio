// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! LUNA's mouse in the interface Lune: what Ctrl, Alt and Shift add to a press on a track's keys and inserts, the
//! headers' drags (a track's place, its copy, its height).

use crate::app::{Action, App, Drag, State, Win};
use crate::control::command::Command;
use crate::lune::{Heard, LHit};
use crate::lune_tracks as lt;
use crate::mixer::{self as mx, MHit};
use crate::playlist::{self as pl, Popup, ROW_MAX, ROW_MIN, TRACKS};

/// The px at a header's foot that change its height.
pub const EDGE: f32 = 5.0;

/// The computer's keys that play notes, from C up by half tones, and what is written on them where the letters are not
/// known to the system.
pub const KEYS: [(crate::keys::KeyCode, &str, u32); 17] = {
    use crate::keys::KeyCode::*;
    [
        (KeyA, "A", 0x1e), (KeyW, "W", 0x11), (KeyS, "S", 0x1f), (KeyE, "E", 0x12), (KeyD, "D", 0x20), (KeyF, "F", 0x21), (KeyT, "T", 0x14), (KeyG, "G", 0x22), (KeyY, "Y", 0x15),
        (KeyH, "H", 0x23), (KeyU, "U", 0x16), (KeyJ, "J", 0x24), (KeyK, "K", 0x25), (KeyO, "O", 0x18), (KeyL, "L", 0x26), (KeyP, "P", 0x19), (Semicolon, ";", 0x27),
    ]
};

/// What is written on the key of scan code `scan`, `us` on a US keyboard.
pub fn letter(us: &'static str, scan: u32) -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK};
        // SAFETY: both calls take numbers and give one back.
        let c = unsafe { MapVirtualKeyW(MapVirtualKeyW(scan, MAPVK_VSC_TO_VK), MAPVK_VK_TO_CHAR) };
        if let Some(c) = char::from_u32(c & 0x7fff_ffff).filter(|c| !c.is_control() && !c.is_whitespace()) {
            return c.to_string();
        }
    }
    let _ = scan;
    us.into()
}

impl App {
    /// A press that Ctrl or Alt changes. True: done here.
    pub fn lune_press(&mut self, a: &Action) -> bool {
        if !self.state.lune.on {
            return false;
        }
        match *a {
            // Ctrl: the insert on or off.
            Action::Lune(LHit::On(n, MHit::SlotName(k))) if self.ctrl => {
                mx::select(&mut self.state, n, false);
                self.state.message = mx::hit(self, MHit::SlotLed(k));
            }
            _ if self.alt => return self.lune_every(a),
            _ => return false,
        }
        self.invalidate();
        true
    }

    /// Alt on a track's key does it to every track, the way that one goes; with Shift to the selected ones.
    fn lune_every(&mut self, a: &Action) -> bool {
        let s = &mut self.state;
        let console = s.docked() == Some(Win::Mixer);
        let strips: Vec<u16> = match (self.shift, console) {
            (true, _) => lt::strips(s, console),
            (_, true) => (1..=mx::inserts(&s.session)).collect(),
            _ => {
                let mut v: Vec<u16> = crate::lune::heard(s, &lt::used(s)).into_iter().filter_map(|h| if let Heard::On(n) = h { Some(n) } else { None }).collect();
                v.sort_unstable();
                v.dedup();
                v
            }
        };
        let rows = if self.shift { crate::lune_edit::tracks(s) } else { (0, TRACKS - 1) };
        match *a {
            Action::Mix(MHit::Arm(n)) | Action::Lune(LHit::On(_, MHit::Arm(n))) => {
                let on = mx::track(&s.session, n).is_some_and(|m| m.armed);
                self.state.message = self.arm_tracks(&strips, !on);
            }
            Action::Lune(LHit::Listen(n)) => self.lune_listen(n, &strips),
            Action::Mix(MHit::Led(n)) | Action::Lune(LHit::On(_, MHit::Led(n))) => {
                let on = mx::track(&s.session, n).is_some_and(|m| m.enabled);
                mx::set_on(s, &strips, !on);
            }
            // Every track in solo is none in solo.
            Action::Lune(LHit::Solo(_) | LHit::RowSolo(_)) if !self.shift => self.lune_act(LHit::AllSolo, false),
            Action::Lune(LHit::Solo(_)) => self.lune_solo(&strips, false),
            Action::Lune(LHit::RowSolo(_)) => self.lune_solo_rows(&(rows.0..=rows.1).collect::<Vec<_>>()),
            Action::PlLed(t) => {
                let on = crate::edit::playlist::track_on(&s.session, t);
                pl::set_tracks_on(s, rows, !on);
            }
            _ => return false,
        }
        self.invalidate();
        true
    }

    /// A header was pressed: from here a drag takes it, or with Alt a copy of it, to another place.
    pub fn lune_header(&mut self, t: u16) {
        let s = &self.state;
        if s.lune.on && !self.shift && s.playlist.popup.is_none() && s.playlist.edit.is_none() {
            self.drag = Some(Drag::LuneRows { t, y0: self.mouse.1, copy: self.alt });
        }
    }

    /// The headers' colours, under the mouse.
    pub fn lune_tint(&mut self, t: u16) {
        self.state.playlist.popup = Some(Popup { x: self.mouse.0, y: self.mouse.1 + 10.0, items: pl::color_items(t), sub: None, scroll: [0; 2] });
    }

    /// The mouse moved with a header held since `y0`: the line where it would go.
    pub fn lune_rows_drag(&mut self, y0: f32) {
        let y = self.mouse.1;
        let Some(g) = self.pl_grid().map(|g| pl::PGeom::new(&self.state, g)) else { return };
        let gap = ((y - y0).abs() > 6.0).then(|| {
            let t = g.track_at(y);
            t + u16::from(y > g.y_of(t) + g.rows.height(t) / 2.0)
        });
        if gap != self.state.lune.drop {
            self.state.lune.drop = gap;
            self.invalidate();
        }
    }

    pub fn lune_rows_drop(&mut self, t: u16, copy: bool) {
        let s = &mut self.state;
        let Some(gap) = s.lune.drop.take() else {
            // A click: that track alone, or its copy's place not said.
            if !copy {
                s.lune.tracks = (t, t);
                s.playlist.track = t;
            }
            return self.invalidate();
        };
        let (a, b) = crate::lune_edit::tracks(s);
        let said = if copy {
            // shortcut: the copies of several tracks stay each under its own; one track's goes where it is dropped.
            let said = crate::playlist_merge::clone_tracks(s, &(a..=b).collect::<Vec<_>>(), true);
            if a == b { move_rows(s, (a + 1, a + 1), gap + u16::from(gap > a)).or(said) } else { said }
        } else {
            move_rows(s, (a, b), gap)
        };
        if said.is_some() {
            self.state.message = said;
        }
        self.invalidate();
    }

    /// The foot of track `row`'s header moved to the mouse: its height, the selected tracks' with it, with Alt every
    /// track's.
    pub fn lune_height(&mut self, row: u16, y0: f32, h0: f32) {
        let h = (h0 + self.mouse.1 - y0).round().clamp(ROW_MIN, ROW_MAX);
        let s = &mut self.state;
        let (a, b) = crate::lune_edit::tracks(s);
        if self.alt {
            s.playlist.row_h = h;
            s.lune.heights.clear();
        } else {
            let rows = if (a..=b).contains(&row) { a..=b } else { row..=row };
            rows.for_each(|t| {
                s.lune.heights.insert(t, h);
            });
        }
        self.invalidate();
    }
}

/// Tracks `a` to `b` go before track `gap`, their clips with them: one undo step.
fn move_rows(s: &mut State, (a, b): (u16, u16), gap: u16) -> Option<String> {
    let swaps = swaps((a, b), gap);
    if swaps.is_empty() {
        return None;
    }
    let c = swaps.iter().map(|&t| Command::SwapPlaylistTracks { track: t + 1, with: t + 2 }).collect();
    let said = pl::arr_apply(s, "Move tracks", c);
    if said.is_none() {
        for &t in &swaps {
            s.lune.remap(|x| Some(if x == t { t + 1 } else if x == t + 1 { t } else { x }));
        }
        let to = if gap > b { gap - (b - a) - 1 } else { gap };
        s.lune.tracks = (to, to + b - a);
        s.playlist.track = to;
    }
    said
}

/// The rows each swapped with the next one, in order, that take rows `a` to `b` before row `gap`.
fn swaps((a, b): (u16, u16), gap: u16) -> Vec<u16> {
    let len = b - a + 1;
    if gap < a {
        (gap..a).rev().flat_map(|r| r..r + len).collect()
    } else {
        (b + 1..gap).flat_map(|r| (r - len..r).rev()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_go_where_they_are_dropped() {
        for (a, b, gap, want) in [(3, 4, 1, "0341256"), (1, 2, 5, "0341256"), (0, 0, 7, "1234560"), (6, 6, 0, "6012345"), (2, 3, 2, "0123456"), (2, 3, 4, "0123456")] {
            let mut v: Vec<char> = "0123456".chars().collect();
            for t in swaps((a, b), gap) {
                v.swap(usize::from(t), usize::from(t) + 1);
            }
            assert_eq!(v.into_iter().collect::<String>(), want, "{a}-{b} before {gap}");
        }
    }

    /// The names, the heights and what each track shows go along, in one undo step.
    #[test]
    fn a_dropped_track_keeps_what_it_has() {
        let mut app = App::new(None);
        let s = &mut app.state;
        s.lune.on = true;
        for t in 0..4 {
            pl::arr_apply(s, "Name", vec![{
                let mut c = Command::set_playlist_track(t + 1);
                if let Command::SetPlaylistTrack { name, .. } = &mut c {
                    *name = Some(format!("P{t}"));
                }
                c
            }]);
        }
        s.lune.heights.insert(0, 120.0);
        let names = |s: &State| (0..4).map(|t| crate::edit::playlist::track_name(&s.session, t)).collect::<Vec<_>>();
        assert_eq!(move_rows(s, (0, 0), 3), None);
        assert_eq!(names(s), ["P1", "P2", "P0", "P3"]);
        assert_eq!((s.lune.heights.get(&2), s.lune.tracks), (Some(&120.0), (2, 2)));
        app.undo_key(false);
        assert_eq!(names(&app.state), ["P0", "P1", "P2", "P3"]);
    }
}
