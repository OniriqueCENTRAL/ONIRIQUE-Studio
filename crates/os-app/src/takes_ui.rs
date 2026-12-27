// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The arranger's TAKES button: while it is lit, dragging over a take of a loop recording keeps that stretch of it and
//! mutes the others there (`os_session::comp`); a click keeps the whole take. One undo step each.

use crate::app::{App, Drag, State};
use crate::playlist::{arr_edit, clips, Overlay, PlDrag};

pub const HINT: &str = "Takes: after a loop recording, drag over the best parts of each take to assemble them";
const NAME: &str = "Choose a take";

impl App {
    pub fn takes_press(&mut self) {
        let on = !self.state.playlist.takes;
        self.state.playlist.takes = on;
        self.state.playlist.leveler = None;
        self.state.message = on.then(|| "Takes: drag over the best parts of each take (a click keeps a whole take). Esc leaves it".into());
        self.invalidate();
    }

    /// A press on the grid while the button is lit: false when it is not.
    pub fn takes_grid(&mut self, track: u16, tick: f32) -> bool {
        let s = &mut self.state;
        if !s.playlist.takes {
            return false;
        }
        if crate::comp::group(&s.session, track).is_none() {
            s.message = Some("Takes: this track has no other takes. Record in a loop to get several".into());
            return true;
        }
        let t0 = tick as u32;
        s.playlist.overlay = Some(Overlay::Take { track, t0, t1: t0 });
        self.drag = Some(Drag::Pl(PlDrag::Take { track, t0, x0: self.mouse.0 }));
        true
    }
}

/// The drag ends over ticks `t0..t1` (none: a click at `at`).
pub fn choose(s: &mut State, track: u16, range: Option<(u32, u32)>, at: u32) {
    let whole = || {
        let c = clips(&s.session).iter().filter(|c| c.track == track);
        c.clone().any(|c| (c.position..c.end()).contains(&at)).then(|| (c.clone().map(|c| c.position).min().unwrap_or(0), c.map(|c| c.end()).max().unwrap_or(0)))
    };
    let Some((t0, t1)) = range.or_else(whole) else { return };
    s.playlist.sel.clear();
    if !arr_edit(s, NAME, |s| crate::comp::choose(&mut s.session, track, t0, t1)) {
        crate::history::unrecord(&mut s.session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Action;

    /// Two takes of the same four bars: a part of each is kept, the joins fade, and choosing a whole take again puts
    /// one clip back on each track.
    #[test]
    fn the_best_parts_of_two_takes() {
        let mut app = App::new(None);
        let dir = std::env::temp_dir();
        let sound = vec![0.1f32; 48_000 * 2 * 8];
        for k in 0..2u16 {
            let path = dir.join(format!("take-{}-{k}.wav", std::process::id()));
            os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&path).unwrap(), 48_000, &sound).unwrap();
            crate::edit::playlist::add_audio_clip_on(&mut app.state.session, &path.to_string_lossy(), 3 + k, 0, None, None).unwrap();
        }
        crate::edit::playlist::arr_mut(&mut app.state.session).tracks[4].grouped = true;
        for c in crate::edit::playlist::arr_mut(&mut app.state.session).clips.iter_mut() {
            c.muted = true;
        }
        let s = &mut app.state;
        let end = clips(&s.session)[0].end();
        choose(s, 3, Some((0, end)), 0);
        choose(s, 4, Some((200, 400)), 0);
        let mut heard: Vec<_> = clips(&s.session).iter().filter(|c| !c.muted).map(|c| (c.position, c.end(), c.track)).collect();
        heard.sort();
        let over = heard[0].1 - 200;
        assert!((1..=8).contains(&over), "{heard:?}");
        assert_eq!(heard, [(0, 200 + over, 3), (200, 400 + over, 4), (400, end, 3)]);
        let at = |t: u32, track: u16| *clips(&s.session).iter().find(|c| c.position == t && c.track == track && !c.muted).unwrap();
        assert!(at(0, 3).fade_out().is_some() && at(0, 3).fade_in().is_none());
        assert!(at(200, 4).fade_in().is_some() && at(200, 4).fade_out().is_some());
        // The sound is where it was: a piece plays its own stretch of the file.
        let w = crate::edit::playlist::window(&s.session, &at(400, 3)).0;
        let ms = 400.0 * 60_000.0 / (s.session.project.tick_tempo(s.session.tempo()) * f64::from(s.session.project.ppq));
        assert!((w - ms).abs() < 2.0, "{w} {ms}");
        // A stretch next to the other makes one piece of the two.
        choose(s, 4, Some((400, 600)), 0);
        assert_eq!(clips(&s.session).iter().filter(|c| c.track == 4 && !c.muted).count(), 1);
        choose(s, 3, None, 10);
        assert_eq!(clips(&s.session).len(), 2, "{:?}", clips(&s.session));
        assert!(clips(&s.session).iter().all(|c| c.position == 0 && c.end() == end && c.muted == (c.track == 4)));
        assert!(clips(&s.session).iter().all(|c| c.fade_in().is_none() && c.fade_out().is_none()));
        crate::history_ui::undo(s);
        assert!(clips(&s.session).len() > 2);
        // The button: a press on a track without takes says so, Esc leaves it.
        app.act(Action::PlTakes);
        assert!(app.takes_grid(9, 0.0) && app.drag.is_none());
        assert!(app.takes_grid(3, 0.0) && app.drag.is_some());
    }
}
