// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The Export for release window (`crate::release_ui`): what to make, and which tracks are voices.

use os_ui::kit::{self, lemon as lk};
use os_ui::{lang, Font, Rect};

use crate::app::{Action, State, Ui, Win};
use crate::edit::playlist::track_name;
use crate::release_ui::{self as rel, RelAct};

const W: f32 = 460.0;
const ROW: f32 = 24.0;
/// The most tracks shown at once.
pub const ROWS: usize = 12;

pub fn rect(s: &State) -> Rect {
    let n = rel::tracks(s).len().clamp(1, ROWS);
    Rect::new(s.release.pos.0, s.release.pos.1, W, 196.0 + n as f32 * ROW)
}

pub fn bounds(s: &State) -> Rect {
    rect(s).outset(1.0)
}

pub fn paint(ui: &mut Ui, s: &State) {
    let t = ui.t;
    let win = rect(s);
    super::lyrics::frame(ui, win, "Export for release", Win::Release);
    let (x, w) = (win.x + 12.0, win.w - 24.0);
    let small = Font::new(13);
    lang::raw(|| ui.c.text_clip(Font::new(16).bold(), x, win.y + 34.0, w, t.text, &rel::title(s)));
    let bw = (w - 6.0 * 4.0) / 5.0;
    for (i, (label, hint)) in rel::MAKES.into_iter().enumerate() {
        let b = Rect::new(x + (bw + 6.0) * i as f32, win.y + 60.0, bw, 26.0);
        let hov = ui.hit(b, Action::Release(RelAct::Make(i)), hint);
        kit::pill(ui.c, t, b, label, Font::new(14), kit::State::new(hov, false, s.release.makes[i]));
    }
    ui.c.text(small, x, win.y + 96.0, t.text_dim, "Which tracks are voices? Click to change.");
    let list = rel::tracks(s);
    let top = win.y + 118.0;
    let from = s.release.scroll.min(list.len().saturating_sub(ROWS));
    for (i, &track) in list.iter().skip(from).take(ROWS).enumerate() {
        let r = Rect::new(x, top + i as f32 * ROW, w, ROW - 3.0);
        let voice = s.release.voices.contains(&track);
        let hov = ui.hit(r, Action::Release(RelAct::Voice(track)), if voice { "A voice: left out of the instrumental" } else { "Music: left out of the a cappella" });
        ui.c.fill_rrect(r, 4.0, if hov { t.sunken.mix(t.text, 0.12) } else { t.sunken });
        let name = track_name(&s.session, track);
        lang::own(&name, || ui.c.text_clip(Font::new(14), r.x + 10.0, r.y + 2.0, r.w - 100.0, t.text, &name));
        ui.c.text_right(Font::new(13).bold(), r.right() - 10.0, r.y + 3.0, if voice { t.pill } else { t.text_faint }, if voice { "VOICE" } else { "MUSIC" });
    }
    if list.is_empty() {
        ui.c.text(small, x + 4.0, top + 2.0, t.text_faint, "The arranger has no clips to play");
    }
    let y = win.bottom() - 66.0;
    ui.c.text(small, x, y, t.text_dim, "WAV, 24-bit, 44.1 kHz. Every file starts with the song.");
    let b = Rect::new(win.right() - 12.0 - 120.0, win.bottom() - 38.0, 120.0, 26.0);
    let hov = ui.hit(b, Action::Release(RelAct::Export), "Choose the folder and export");
    ui.c.fill_rrect(b, lk::r_btn(t), if hov { t.pill.mix(t.tx(0xffffff), 0.15) } else { t.pill });
    ui.c.text_center(Font::new(15).bold(), b, t.s(0x16191a), "Export");
}
