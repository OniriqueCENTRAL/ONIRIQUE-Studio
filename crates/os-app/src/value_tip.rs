// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The value beside a control while it is turned: what the hint bar says (level in dB, percent, cents...), next to the
//! knob or fader itself. It follows a drag, and stays a moment after the wheel, a reset or the release.

use crate::app::{App, Drag, Win};
use crate::playlist::PlDrag;
use os_ui::{Canvas, Rect};
use std::time::{Duration, Instant};

/// How long the value stays after a wheel notch or a reset, and after the button is let go.
pub const STAY: Duration = Duration::from_millis(900);
const AFTER_DRAG: Duration = Duration::from_millis(250);
/// Its height, and its distance from the control.
const H: f32 = 26.0;
const GAP: f32 = 8.0;

pub struct ValueTip {
    text: String,
    /// Room kept for it on surface `on`; its text is on the side of the control (`left`: the control is to its right).
    room: Rect,
    left: bool,
    on: Option<Win>,
    /// When it goes; `None` while the button is held.
    until: Option<Instant>,
}

/// Whether drag `d` turns a value the hint bar tells.
fn of_drag(d: &Drag) -> bool {
    use PlDrag::{Crossfade, Fade, FadeTension, Gain, Point, Tension};
    matches!(d, Drag::Knob { .. } | Drag::Fader { .. } | Drag::EqGraph { .. } | Drag::MonParam(_) | Drag::CableParam(_))
        || matches!(d, Drag::Pl(Point { .. } | Tension { .. } | Fade { .. } | FadeTension { .. } | Gain { .. } | Crossfade { .. }))
}

impl App {
    /// The hint bar's text beside `control` (else the cursor), for `stay` (`None`: until the drag ends).
    pub fn show_value(&mut self, control: Option<Rect>, stay: Option<Duration>) {
        let (x, y) = self.mouse;
        // A tall control (a fader's column) has it at the cursor's height.
        let c = control.filter(|r| r.h <= 60.0).unwrap_or(control.map_or(Rect::new(x - 6.0, y, 12.0, 0.0), |r| Rect::new(r.x, y, r.w, 0.0)));
        let (sw, sh) = self.state.surface.and_then(|w| self.state.detached_size(w)).unwrap_or(self.state.screen);
        let w = 24.0 + 9.0 * os_ui::lang::tr(&self.hint).chars().count() as f32;
        let left = c.right() + GAP + w > sw;
        let top = (c.cy() - H / 2.0).clamp(1.0, (sh - H - 1.0).max(1.0));
        let room = Rect::new(if left { c.x - GAP - w } else { c.right() + GAP }, top, w, H);
        self.hide_value();
        self.tip = Some(ValueTip { text: self.hint.to_string(), room, left, on: self.state.surface, until: stay.map(|d| crate::anim::now() + d) });
        self.damage_rect(room.outset(2.0));
    }

    /// The value of the drag in progress, when it turns one.
    pub(crate) fn show_drag_value(&mut self) {
        use crate::app::Action;
        let Some(d) = self.drag.as_ref().filter(|d| of_drag(d)) else { return };
        let a = match d {
            Drag::Knob { id, .. } => Some(Action::Knob(*id)),
            Drag::Fader { track, .. } => Some(Action::Fader(*track)),
            _ => None,
        };
        let r = a.and_then(|a| self.hits.iter().rev().find(|h| h.action == a)).map(|h| h.rect);
        self.show_value(r, None);
    }

    /// The button was let go: the value goes shortly after.
    pub(crate) fn release_value(&mut self) {
        if let Some(t) = self.tip.as_mut().filter(|t| t.until.is_none()) {
            t.until = Some(crate::anim::now() + AFTER_DRAG);
        }
    }

    fn hide_value(&mut self) {
        if let Some(t) = self.tip.take() {
            match t.on {
                None => self.damage_rect(t.room.outset(2.0)),
                on => self.mark_detached(on),
            }
        }
    }

    pub(crate) fn value_tick(&mut self, now: Instant) {
        if self.tip.as_ref().is_some_and(|t| t.until.is_some_and(|u| now >= u)) {
            self.hide_value();
        }
    }
}

impl ValueTip {
    /// Draws it over everything on surface `on`.
    pub fn paint(&self, c: &mut Canvas, t: &os_theme::Palette, on: Option<Win>) {
        if self.on == on {
            // Kept inside its room, it sits against the control's side.
            let x = if self.left { self.room.right() } else { self.room.x };
            os_ui::kit::tooltip(c, t, (x, self.room.y), &self.text, "", Rect::new(self.room.x - 4.0, self.room.y, self.room.w + 8.0, H));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{Action, App};
    use crate::knobs::KnobId;
    use os_ui::Canvas;

    /// Turning a knob shows its value beside it, until a moment after the release; the wheel shows it too.
    #[test]
    fn a_turned_knob_shows_its_value() {
        let mut c = Canvas::new(1920, 1080, 1.0).unwrap();
        let mut a = App::new(None);
        a.paint(&mut c, None);
        let r = a.hits.iter().find(|h| h.action == Action::Knob(KnobId::MasterVol)).map(|h| h.rect).unwrap();
        a.mouse_move(r.cx(), r.cy());
        assert!(a.tip.is_none(), "not on hover");
        a.mouse_down();
        a.mouse_move(r.cx(), r.cy() + 20.0);
        let tip = a.tip.as_ref().expect("the value while it turns");
        assert!(tip.text.starts_with("Main volume") && tip.text.contains("dB"), "{}", tip.text);
        assert!(tip.room.intersect(&r).is_empty(), "beside the knob, not over it");
        a.mouse_up();
        a.value_tick(crate::anim::now());
        assert!(a.tip.is_some());
        a.value_tick(crate::anim::now() + super::STAY);
        assert!(a.tip.is_none(), "gone after the release");
        a.mouse_move(r.cx(), r.cy());
        a.wheel(0.0, 1.0, false, false);
        assert!(a.tip.is_some());
    }
}
