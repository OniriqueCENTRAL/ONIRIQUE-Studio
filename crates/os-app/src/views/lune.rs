// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The interface Lune (`crate::lune`): the transport in its metal band with the workflow bar under it, the strip of the
//! track in focus, the monitor strip, the status bar, and the console. The playlist's Lune parts are in
//! `views::playlist`, its headers here.

use super::FrameInfo;
use crate::app::{Action, Live, State, Ui, Util, Win};
use crate::icons::{self, Icon};
use crate::knobs::KnobId;
use crate::lune::{self, Ears, Flow, Heard, LHit, List, Modifier, Row, Side};
use crate::meters;
use crate::mixer::{self as mx, MCmd, MHit};
use crate::toolbar::{At, Panel};
use crate::views::menus;
use os_theme::Color;
use os_ui::{lang, Font, Rect};

/// The monitor strip's and the focus strip's width, the status bar's height.
pub const RIGHT_W: f32 = 86.0;
pub const FOCUS_W: f32 = 98.0;
pub const STATUS_H: f32 = 34.0;
/// The band's height in its own px: the caption row, the transport's metal, the workflow bar and its coloured line.
pub const BAND_H: f32 = 118.0;
const CAPTION_H: f32 = 26.0;
const DECK_Y: f32 = 31.0;
const DECK_H: f32 = 49.0;
const FLOW_Y: f32 = 85.0;
const FLOW_H: f32 = 30.0;

pub(super) const WHITE: Color = Color::rgb(0xf2f4f5);
const BLACK: Color = Color::rgb(0x0a0b0c);
const INK: Color = Color::rgb(0x121416);
pub(super) const LABEL: Color = Color::rgb(0x868d92);
pub(super) const GLYPH: Color = Color::rgb(0xb0b7bb);
/// The metal around the panels, the heads on it, the panels between, the wells and the bars.
pub(super) const METAL: Color = Color::rgb(0x4b5054);
const HEAD: Color = Color::rgb(0x6a6f72);
pub(super) const PANEL: Color = Color::rgb(0x303437);
const WELL: Color = Color::rgb(0x262e31);
const BAR: Color = Color::rgb(0x2b3439);
const STATUS: Color = Color::rgb(0x242529);
const STRIP: Color = Color::rgb(0x474c50);
const LIGHT: Color = Color::rgb(0xbcc1c4);
pub(super) const EDGE: Color = Color::rgb(0x101213);

pub(super) const YELLOW: Color = Color::rgb(0xf7b733);
const RED: Color = Color::rgb(0xe2382e);
const GREEN: Color = Color::rgb(0x6fd421);
const READ: Color = Color::rgb(0xa8d85a);
const TEAL: Color = Color::rgb(0x0d8fb0);
const BLUE: Color = Color::rgb(0x46a6d4);
const VIOLET: Color = Color::rgb(0x7d7ef0);
const ORANGE: Color = Color::rgb(0xe8902c);
const AQUA: Color = Color::rgb(0x2fb9b0);

/// Colours of the tracks that have none of their own, by their number.
const TINTS: [u32; 12] = [
    0x4aa3ff, 0x47e6e0, 0x5dff4a, 0xf0ff2e, 0xffc533, 0xff4336, 0x93c6c2, 0xf0933c, 0x33e08a, 0xe05a9c, 0x7fa0ff, 0xb98cff,
];

fn flow_color(f: Flow) -> Color {
    match f {
        Flow::Edit => AQUA,
        Flow::Midi => VIOLET,
        Flow::Rec => RED,
        Flow::Mix => BLUE,
    }
}

fn luma(c: Color) -> f32 {
    0.299 * f32::from(c.r) + 0.587 * f32::from(c.g) + 0.114 * f32::from(c.b)
}

/// A track's own colour, brighter when it is too dark for the black waves, notes and names drawn on it.
fn lit(c: os_model::Rgb) -> Color {
    const LEAST: f32 = 100.0;
    let c = super::rgb(c);
    let top = f32::from(c.r.max(c.g).max(c.b)).max(1.0);
    let k = (LEAST / luma(c).max(1.0)).clamp(1.0, (255.0 / top).max(1.0));
    let up = |v: u8| (f32::from(v) * k) as u8;
    let c = Color { r: up(c.r), g: up(c.g), b: up(c.b), a: c.a };
    let l = luma(c);
    if l < LEAST { c.mix(Color::rgb(0xffffff), (LEAST - l) / (255.0 - l)) } else { c }
}

/// Mixer track `n`'s colour.
pub fn tint(s: &State, n: u16) -> Color {
    let own = mx::track(&s.session, n).and_then(|m| m.color).map(lit);
    own.unwrap_or(if n == 0 { Color::rgb(0xd6dadc) } else { Color::rgb(TINTS[usize::from(n - 1) % TINTS.len()]) })
}

/// Black or white, whichever reads on `face`.
pub fn ink_on(face: Color) -> Color {
    if luma(face) > 95.0 { BLACK } else { WHITE }
}

// ------------------------------------------------------------------------------------------------ geometry

/// The interface in little, for the tiles of its themes (`theme_preview`).
pub fn preview(c: &mut os_ui::Canvas, p: &os_theme::Palette, r: Rect) {
    c.fill_rect(r, p.workspace);
    c.fill_rect(Rect::new(r.x, r.y, r.w, 15.0), p.tone(Color::rgb(0x656d70)));
    c.fill_rrect(Rect::new(r.cx() - 38.0, r.y + 4.0, 76.0, 8.0), 1.0, BLACK);
    for (k, on) in [WHITE, YELLOW, GLYPH, RED, GLYPH].into_iter().enumerate() {
        c.fill_rect(Rect::new(r.cx() - 12.0 + 7.0 * k as f32, r.y + 5.5, 5.0, 5.0), on.mix(BLACK, if k == 1 { 0.0 } else { 0.35 }));
    }
    c.fill_rect(Rect::new(r.x, r.y + 15.0, r.w, 6.0), p.tone(BAR));
    c.fill_rect(Rect::new(r.x, r.y + 20.0, r.w, 1.0), AQUA);
    let (left, right) = (Rect::new(r.x, r.y + 21.0, 14.0, r.h - 21.0), Rect::new(r.right() - 12.0, r.y + 21.0, 12.0, r.h - 21.0));
    for b in [left, right] {
        c.fill_rect(b, p.tone(METAL));
        c.fill_rect(Rect::new(b.x + 2.0, b.y + 3.0, b.w - 4.0, b.h * 0.55), p.tone(PANEL));
    }
    c.fill_rect(Rect::new(right.cx() - 2.0, right.y + 14.0, 1.5, 26.0), GREEN);
    c.fill_rect(Rect::new(right.cx() + 0.5, right.y + 18.0, 1.5, 22.0), GREEN);
    let grid = left.right() + 32.0;
    for (k, hex) in TINTS[..5].iter().enumerate() {
        let (y, tint) = (left.y + 5.0 + 14.0 * k as f32, Color::rgb(*hex));
        c.fill_rect(Rect::new(left.right(), y, 32.0, 13.0), p.track_header);
        c.fill_rect(Rect::new(left.right(), y, 2.0, 13.0), tint);
        c.fill_rect(Rect::new(left.right() + 5.0, y + 3.0, 14.0, 1.5), WHITE);
        c.fill_rect(Rect::new(left.right() + 5.0, y + 8.0, 22.0, 1.5), p.tone(EDGE));
        c.fill_rect(Rect::new(grid, y + 13.0, right.x - grid, 1.0), p.grid_gap);
        let (a, w) = ([0.0, 30.0, 12.0, 0.0, 44.0][k], [70.0, 50.0, 90.0, 40.0, 60.0][k]);
        let clip = Rect::new(grid + 1.0 + a, y, w, 13.0);
        c.fill_rect(clip, tint.mix(p.grid, 0.4));
        c.fill_rect(Rect::new(clip.x, clip.y, clip.w, 2.5), tint);
    }
    c.fill_rect(Rect::new(grid + 46.0, left.y, 1.0, left.h), p.playhead);
}

/// What Lune takes of the window around the workspace: left, right and bottom (nothing in the Studio interface).
pub fn margins(s: &State) -> (f32, f32, f32) {
    if s.lune.on { (if focus_shown(s) { FOCUS_W } else { 0.0 }, right_w(s), status_h(s)) } else { (0.0, 0.0, 0.0) }
}

/// The band's height in its own px: without the workflow bar once its × was pressed.
pub fn band_h(s: &State) -> f32 {
    if s.lune.closed { FLOW_Y } else { BAND_H }
}

fn right_w(s: &State) -> f32 {
    if s.lune.away[Side::Monitor as usize] { 0.0 } else { RIGHT_W }
}

fn status_h(s: &State) -> f32 {
    if s.lune.away[Side::Info as usize] { 0.0 } else { STATUS_H }
}

/// The focus strip leaves its place to the console, and to the arranger in a narrow window.
fn focus_shown(s: &State) -> bool {
    !s.lune.away[Side::Focus as usize] && s.docked() != Some(Win::Mixer) && s.screen.0 >= 1180.0
}

/// The headers' width in the timeline.
pub fn head_w(s: &State) -> f32 {
    if s.screen.0 >= 1500.0 { 304.0 } else { 268.0 }
}

fn focus_rect(s: &State) -> Rect {
    let x = if s.browser_shown() { super::browser_w(s) } else { 0.0 };
    let top = super::work_y(s);
    Rect::new(x, top, FOCUS_W, s.screen.1 - top - status_h(s))
}

fn right_rect(s: &State) -> Rect {
    let top = super::work_y(s);
    Rect::new(s.screen.0 - right_w(s), top, right_w(s), s.screen.1 - top - status_h(s))
}

fn status_rect(s: &State) -> Rect {
    Rect::new(0.0, s.screen.1 - status_h(s), s.screen.0, status_h(s))
}

/// The audio device's part of the status bar; its clock in a window wide enough.
fn device_w(s: &State) -> f32 {
    if s.screen.0 >= 1300.0 { 596.0 } else { 470.0 }
}

fn cpu_rect(s: &State) -> Rect {
    let r = status_rect(s);
    Rect::new(device_w(s) + 8.0, r.y, 250.0, r.h)
}

fn hint_rect(s: &State) -> Rect {
    let r = status_rect(s);
    Rect::span(cpu_rect(s).right() + 10.0, r.right() - 48.0, r.y, r.bottom())
}

/// The monitor strip's black meter panel, and the two bars in it.
fn meter_panel(s: &State) -> Rect {
    let r = right_rect(s);
    Rect::new(r.x + 5.0, r.y + 5.0, r.w - 9.0, (r.h - 5.0 - lower_h(r.h)).max(70.0))
}

fn meter_rect(s: &State) -> Rect {
    let p = meter_panel(s);
    Rect::new(p.x + 13.0, p.y + 82.0, p.w - 26.0, (p.h - 108.0).max(4.0))
}

/// The monitor strip under its meter: BYPASS, SHOW, MONITOR CORRECTION with its curves, OUTPUT and the knob. In a lower
/// window the curves go, then BYPASS, which the menu Mixing has too.
const LOWER_H: f32 = 452.0;
const BYPASS_H: f32 = 116.0;
const CURVES_H: f32 = 74.0;

fn lower_h(h: f32) -> f32 {
    if h >= LOWER_H + CURVES_H + 260.0 {
        LOWER_H + CURVES_H
    } else if h >= LOWER_H + 150.0 {
        LOWER_H
    } else {
        LOWER_H - BYPASS_H
    }
}

/// Where the toolbar panels Lune reuses, or whose menus open under them, are: from their home places.
pub fn panel_at(s: &State, p: Panel) -> Option<At> {
    (p == Panel::Pattern).then(|| At { dx: pattern_x(s.screen.0 / super::band_k(s)) - 838.0, dy: 2.0 - 50.0 })
}

/// Where the pattern in hand is in the caption row, left of its three keys.
fn pattern_x(width: f32) -> f32 {
    width - 338.0
}

/// Where Studio's menus drop from, in the band's own px: under the first title, whose menu has them.
pub fn menu_at() -> (f32, f32) {
    (MENU_X - 6.0, CAPTION_H)
}

/// The parts of the window that show what the toolbar shows in `r`, given in its panels' home px (`super::band_rects`).
pub fn band_rects(s: &State, r: Rect) -> Vec<Rect> {
    use crate::app::{CPU_RECT, HINT_RECT, MONITOR_RECT};
    let known = [(HINT_RECT, hint_rect(s)), (CPU_RECT, cpu_rect(s)), (MONITOR_RECT, meter_panel(s))];
    let v: Vec<Rect> = known.iter().filter(|(home, _)| *home == r).map(|(_, at)| *at).collect();
    if v.is_empty() { vec![Rect::new(0.0, 0.0, s.screen.0, super::band_h(s))] } else { v }
}

// ---------------------------------------------------------------------------------------------------- small parts

pub(super) fn bold(size: u16) -> Font {
    Font::new(size).bold()
}

/// `text` with its capitals centred on `cy`, cut at `w`.
pub(super) fn mid(ui: &mut Ui, f: Font, x: f32, cy: f32, w: f32, c: Color, text: &str) {
    let y = cy - ui.c.cap_mid(f);
    ui.c.text_clip(f, x, y, w.max(0.0), c, text);
}

/// The same, centred in `r`, cut at its sides.
pub(super) fn center(ui: &mut Ui, f: Font, r: Rect, c: Color, text: &str) {
    let w = ui.c.text_width(f, text);
    mid(ui, f, r.x + ((r.w - w) / 2.0).max(0.0), r.cy(), r.w, c, text);
}

/// The same, ending at `right`.
fn ends(ui: &mut Ui, f: Font, right: f32, cy: f32, c: Color, text: &str) {
    let w = ui.c.text_width(f, text);
    mid(ui, f, right - w, cy, w + 2.0, c, text);
}

/// The small triangle in `r`'s bottom right corner: it opens a menu.
fn corner(ui: &mut Ui, r: Rect, d: f32, c: Color) {
    let (x, y) = (r.right() - 2.0, r.bottom() - 2.0);
    ui.c.fill_polygon(&[(x, y - d), (x, y), (x - d, y)], c);
}

/// A black screen sunk in the metal.
fn screen(ui: &mut Ui, r: Rect, radius: f32) {
    ui.c.fill_rrect(r.outset(1.0), radius + 1.0, ui.t.tone(Color::rgb(0x6f767a)).with_alpha(110));
    ui.c.fill_rrect(r, radius, BLACK);
    ui.c.fill_rect_gradient(r.inset(1.5), ui.t.tone(Color::rgb(0x262727)), ui.t.tone(Color::rgb(0x191a1a)), (radius - 1.0).max(0.0));
}

/// A light plastic key with black letters, `\n` between its two lines; `on` lights it in its colour.
fn plate(ui: &mut Ui, r: Rect, text: &str, on: Option<Color>, action: Action, hint: impl Into<std::borrow::Cow<'static, str>>) {
    let down = ui.down(r, &action);
    let hov = ui.hit(r, action, hint);
    ui.c.fill_rrect(r, 3.0, ui.t.tone(EDGE));
    let face = on.unwrap_or(ui.t.tone(LIGHT));
    let face = if down { face.shade(-0.12) } else if hov { face.shade(0.07) } else { face };
    let i = r.inset(1.5);
    ui.c.fill_rect_gradient(i, face.shade(0.03), face.shade(-0.04), 1.5);
    ui.c.fill_rect(Rect::new(i.x + 1.0, i.y, i.w - 2.0, 1.0), face.shade(0.14));
    ui.c.fill_rect(Rect::new(i.x + 1.0, i.bottom() - 1.0, i.w - 2.0, 1.0), face.shade(-0.14));
    let ink = on.map_or(INK, ink_on);
    if text == "\u{25cf}" {
        ui.c.fill_circle(r.cx(), r.cy(), 3.6, if on.is_some() { WHITE } else { Color::rgb(0x6d1524) });
        return;
    }
    let text = lang::tr(text);
    let lines: Vec<&str> = text.split('\n').collect();
    for (k, l) in lines.iter().enumerate() {
        let mut f = bold(if r.h > 24.0 { 12 } else { 13 });
        if ui.c.text_width(f, l) > r.w - 4.0 {
            f = bold(10);
        }
        let dy = 11.0 * (k as f32 - (lines.len() - 1) as f32 / 2.0);
        center(ui, f, Rect::new(r.x, r.y + dy, r.w, r.h), ink, l);
    }
}

/// A small dark key at `x`, `y`, lit in amber, left out past `end`; where the next one goes.
fn chip_at(ui: &mut Ui, (x, y): (f32, f32), end: f32, text: &str, on: bool, action: Action, hint: &str) -> f32 {
    let f = bold(12);
    let w = (ui.c.text_width(f, text) + 16.0).round();
    if x + w > end {
        return x;
    }
    let r = Rect::new(x, y, w, 22.0);
    let hov = ui.hit(r, action, hint.to_string());
    ui.c.fill_rrect(r, 2.0, if on { Color::rgb(0xb98a2c) } else { ui.t.tone(Color::rgb(0x1f262a)) });
    let i = r.inset(1.0);
    if on {
        ui.c.fill_rect_gradient(i, Color::rgb(0x5a4a22), Color::rgb(0x6f5a28), 1.0);
    } else {
        ui.c.fill_rrect(i, 1.0, ui.t.tone(Color::rgb(if hov { 0x39454b } else { 0x252d32 })));
    }
    center(ui, f, r, if on { YELLOW } else if hov { WHITE } else { GLYPH }, text);
    x + w
}

/// What a control that is the shortcut `name` says: the name and its keys.
fn hint(name: &str) -> String {
    match crate::lune_keys::of(name) {
        "" => name.to_string(),
        keys => format!("{name} [{keys}]"),
    }
}

const DIAL0: f32 = 0.75 * std::f32::consts::PI;
const DIAL: f32 = 1.5 * std::f32::consts::PI;

/// A small round knob on a dark ground, its value around it.
fn knob(ui: &mut Ui, cx: f32, cy: f32, r: f32, id: KnobId, s: &State, center: bool) {
    knob_hit(ui, cx, cy, r, id, s);
    // No glide (`State::knob_at`): the same control shows in several places at once here.
    let v = s.knob(id).clamp(0.0, 1.0);
    ui.c.arc(cx, cy, r, DIAL0, DIAL, 1.6, ui.t.tone(Color::rgb(0x14181a)));
    let (from, sweep) = if center { (DIAL0 + DIAL * v.min(0.5), DIAL * (v - 0.5).abs()) } else { (DIAL0, DIAL * v) };
    if sweep > 0.01 {
        ui.c.arc(cx, cy, r, from, sweep, 1.6, YELLOW);
    }
    ui.c.fill_circle(cx, cy, r - 2.0, ui.t.tone(Color::rgb(0x0d0f10)));
    ui.c.fill_circle(cx, cy, r - 3.0, ui.t.tone(Color::rgb(0xb9bdbf)));
    let a = DIAL0 + DIAL * v;
    ui.c.line(cx + a.cos() * r * 0.15, cy + a.sin() * r * 0.15, cx + a.cos() * (r - 3.0), cy + a.sin() * (r - 3.0), 1.5, INK);
}

fn knob_hit(ui: &mut Ui, cx: f32, cy: f32, r: f32, id: KnobId, s: &State) {
    ui.hit(Rect::new(cx - r - 2.0, cy - r - 2.0, 2.0 * r + 4.0, 2.0 * r + 4.0), Action::Knob(id), s.knob_text(id));
}

/// The faceplate's dark knob, its white pointer, the dots around it and its two ends' letters.
fn pan_knob(ui: &mut Ui, cx: f32, cy: f32, id: KnobId, s: &State, ends: (&str, &str)) {
    const R: f32 = 15.0;
    knob_hit(ui, cx, cy, R, id, s);
    for k in 0..7 {
        let a = DIAL0 + DIAL * k as f32 / 6.0;
        ui.c.fill_circle(cx + a.cos() * (R + 3.5), cy + a.sin() * (R + 3.5), 0.9, INK);
    }
    ui.c.fill_circle(cx + 1.5, cy + 2.5, R, BLACK.with_alpha(70));
    ui.c.fill_circle(cx, cy, R, ui.t.tone(Color::rgb(0x1b1b1b)));
    ui.c.fill_circle(cx, cy - 0.5, R - 1.5, ui.t.tone(Color::rgb(0x40403f)));
    ui.c.fill_circle(cx, cy + 0.5, R - 2.5, ui.t.tone(Color::rgb(0x353535)));
    let a = DIAL0 + DIAL * s.knob(id).clamp(0.0, 1.0);
    ui.c.line(cx + a.cos() * 4.5, cy + a.sin() * 4.5, cx + a.cos() * (R - 1.5), cy + a.sin() * (R - 1.5), 2.2, WHITE);
    for (dx, l) in [(-15.5, ends.0), (15.5, ends.1)] {
        center(ui, bold(9), Rect::new(cx + dx - 6.0, cy + 13.0, 12.0, 10.0), INK, l);
    }
}

/// The monitor's turned-metal knob in its green ring.
fn chrome(ui: &mut Ui, cx: f32, cy: f32, r: f32, v: f32, ring: Color) {
    use std::f32::consts::TAU;
    if !ui.c.visible(Rect::new(cx - r - 9.0, cy - r - 9.0, 2.0 * r + 18.0, 2.0 * r + 18.0)) {
        return;
    }
    ui.c.arc(cx, cy, r + 5.5, DIAL0, DIAL, 4.5, ui.t.tone(Color::rgb(0x2c2f2f)));
    if v > 0.005 {
        ui.c.arc(cx, cy, r + 5.5, DIAL0, DIAL * v, 4.5, ring);
    }
    ui.c.fill_circle(cx, cy, r + 1.0, ui.t.tone(Color::rgb(0x101111)));
    ui.c.fill_circle(cx, cy, r - 1.0, ui.t.tone(Color::rgb(0x8d8f90)));
    // The light turns with the angle: two bright and two dark quarters, as on lathed aluminium.
    const N: usize = 72;
    let point = |k: usize, r: f32| {
        let a = TAU * k as f32 / N as f32;
        (cx + a.cos() * r, cy + a.sin() * r)
    };
    for k in 0..N {
        let a = TAU * (k as f32 + 0.5) / N as f32;
        let l = (0.5 + 0.5 * (2.0 * (a - 0.95)).cos()).powf(1.6);
        let g = (104.0 + 132.0 * l) as u8;
        // Each wedge reaches under the next one, so that no seam shows.
        ui.c.fill_polygon(&[(cx, cy), point(k, r - 2.5), point(k + 1, r - 2.5), point(k + 2, r - 2.5)], Color { r: g, g, b: g, a: 255 });
    }
    ui.c.stroke_circle(cx, cy, r - 2.0, 1.0, ui.t.tone(Color::rgb(0xd9dbdc)).with_alpha(120));
}

/// The meters' marks in dB under 0, from the top, as far from each other on every meter.
const MARKS: [f32; 12] = [0.0, 3.0, 6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 27.0, 36.0, 46.0, 60.0];

/// Where the level `db` is along a meter: 0 dB just under its end, -60 at its start.
fn level_at(db: f32) -> f32 {
    const TOP: f32 = 0.985;
    if db >= 0.0 {
        return (TOP + db * 0.0075).min(1.0);
    }
    let Some(i) = MARKS.iter().position(|&m| m > -db) else { return 0.0 };
    let k = (-db - MARKS[i - 1]) / (MARKS[i] - MARKS[i - 1]);
    TOP * (1.0 - (i as f32 - 1.0 + k) / (MARKS.len() - 1) as f32)
}

/// A level meter: green to yellow to red along its length, dim where it is not lit, lying down when wider than tall.
fn meter(ui: &mut Ui, r: Rect, db: f32, hold: f32) {
    let at = level_at;
    let lying = r.w > r.h;
    let part = |a: f32, b: f32| if lying { Rect::span(r.x + r.w * a, r.x + r.w * b, r.y, r.bottom()) } else { Rect::span(r.x, r.right(), r.bottom() - r.h * b, r.bottom() - r.h * a) };
    ui.c.fill_rect(r, BLACK);
    let v = if db > meters::SILENT { at(db) } else { 0.0 };
    let (yellow, red) = (at(-9.0), at(0.0));
    for (a, b, c) in [(0.0, yellow, GREEN), (yellow, red, Color::rgb(0xf5b52a)), (red, 1.0, RED)] {
        ui.c.fill_rect(part(a, b), c.mix(Color::rgb(0x141512), 0.89));
        if v > a {
            ui.c.fill_rect(part(a, b.min(v)), c);
        }
    }
    if hold > meters::SILENT {
        let h = at(hold);
        let one = 1.0 / if lying { r.w } else { r.h }.max(1.0);
        ui.c.fill_rect(part((h - one).max(0.0), h.max(one)), if h > yellow { YELLOW } else { READ });
    }
}

fn track_meter(ui: &mut Ui, r: Rect, s: &State, n: u16) {
    ui.live(Live::Meter, r);
    let m = s.mixer.meters.get(usize::from(n));
    for i in 0..2 {
        let (db, hold) = m.map_or((meters::SILENT, meters::SILENT), |m| (m.db[i], m.hold[i]));
        meter(ui, Rect::new(r.x + i as f32 * (r.w + 1.0) / 2.0, r.y, (r.w - 1.0) / 2.0, r.h), db, hold);
    }
}

/// The marks beside the meter `r`, from the top: a number wherever it has `room` px, its middle and its text.
fn meter_marks(r: Rect, room: f32) -> Vec<(f32, String)> {
    let mut out: Vec<(f32, String)> = Vec::new();
    for db in MARKS {
        let y = r.bottom() - r.h * level_at(-db);
        if out.last().is_none_or(|l| y - l.0 >= room) {
            out.push((y, format!("{db:.0}")));
        }
    }
    out
}

/// How far a standing fader's cap stays from the ends of its hit, in all, and a lying one's (`App`'s `Action::Fader`).
pub const FADER_ENDS: f32 = 48.0;
pub const SLIDER_ENDS: f32 = 14.0;

/// Track `n`'s fader standing in all of `r`, its slot along `r`'s middle and its scale on the right.
fn fader(ui: &mut Ui, r: Rect, s: &State, n: u16, scale: Option<f32>) {
    let hov = ui.hit(r, Action::Fader(n), FADER_HINT);
    let v = mx::volume(&s.session, n) as f32;
    let y = |v: f32| r.bottom() - FADER_ENDS / 2.0 - (r.h - FADER_ENDS) * v;
    ui.c.fill_rrect(Rect::span(r.cx() - 2.0, r.cx() + 2.5, y(1.0) - 9.0, y(0.0) + 5.0), 2.0, BLACK);
    if let Some(right) = scale {
        let mut last = f32::NEG_INFINITY;
        for db in [5i32, 0, -5, -10, -15, -20, -25, -35, -50] {
            let at = y(super::mixer::fader_value(db as f32));
            if at - last >= 9.0 && at < y(0.0) - 8.0 {
                ends(ui, bold(11), right, at, INK, &db.abs().to_string());
                last = at;
            }
        }
        ends(ui, bold(13), right, y(0.0), INK, "\u{221e}");
    }
    let c = Rect::new(r.cx() - 10.5, y(v) - 22.0, 21.0, 44.0);
    ui.c.fill_rrect(Rect::new(c.x + 1.0, c.y + 6.0, c.w + 2.0, c.h + 4.0), 5.0, BLACK.with_alpha(70));
    ui.c.fill_rrect(c, 2.5, ui.t.tone(Color::rgb(0x6d6f70)));
    let i = Rect::new(c.x + 1.0, c.y + 1.0, c.w - 2.0, c.h - 2.0);
    let k = if hov { 0.05 } else { 0.0 };
    let up = |a: u32, b: u32| (Color::rgb(a).shade(k), Color::rgb(b).shade(k));
    let ((a, b), (d, e)) = (up(0x9b9c9c, 0xc4c5c5), up(0xf4f4f4, 0xffffff));
    ui.c.fill_rect_gradient(Rect::new(i.x, i.y, i.w, 3.0), WHITE, b, 1.0);
    ui.c.fill_rect_gradient(Rect::new(i.x, i.y + 3.0, i.w, c.cy() - i.y - 3.0), a, b, 0.0);
    ui.c.fill_rect_gradient(Rect::span(i.x, i.right(), c.cy(), i.bottom() - 3.0), d, e, 0.0);
    ui.c.fill_rect_gradient(Rect::span(i.x, i.right(), i.bottom() - 3.0, i.bottom()), ui.t.tone(Color::rgb(0xb8b9b9)), ui.t.tone(Color::rgb(0x8a8b8b)), 1.0);
    ui.c.fill_rect(Rect::new(i.x, c.cy() - 0.75, i.w, 1.5), INK);
}

const FADER_HINT: &str = "Volume (double-click or right-click: type it, Alt+click: 0 dB)";

/// The same fader lying in `r`: what is under the level is in the track's colour `c`.
fn slider(ui: &mut Ui, r: Rect, s: &State, n: u16, c: Color) {
    let hov = ui.hit(r, Action::Fader(n), FADER_HINT);
    let v = mx::volume(&s.session, n) as f32;
    let cy = r.cy();
    ui.c.fill_rrect(Rect::new(r.x, cy - 3.5, r.w, 7.0), 3.5, BLACK);
    let x = r.x + SLIDER_ENDS / 2.0 + (r.w - SLIDER_ENDS) * v;
    ui.c.fill_rrect(Rect::span(r.x + 1.5, x, cy - 1.0, cy + 1.5), 1.0, c);
    let b = Rect::new(x - 5.5, cy - 5.5, 11.0, 11.0);
    ui.c.fill_rrect(b.outset(1.0), 2.5, BLACK);
    ui.c.fill_rrect(b, 1.5, if hov { WHITE } else { ui.t.tone(Color::rgb(0xdcdfe0)) });
    ui.c.fill_rect(Rect::new(b.cx() - 0.5, b.y, 1.0, b.h), ui.t.tone(Color::rgb(0x7d8386)));
}

fn db_text(v: f64) -> String {
    super::mixer::fader_db_text(v)
}

/// The colour a track's input monitoring lights in.
fn listening(m: &os_model::MixerTrack) -> Option<Color> {
    match m.monitor {
        os_model::MONITOR_ON => Some(BLUE),
        os_model::MONITOR_ARMED if m.armed => Some(BLUE),
        _ => None,
    }
}

const ARM_HINT: &str = "Record this track's audio (right-click: the file)";
const LISTEN_HINT: &str = "Input monitoring: off, when armed, on";

// ---------------------------------------------------------------------------------------------------- the band

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    View,
    Bpm,
    Click,
    Counter,
    Keys,
    Span,
    Global,
    Listen,
    Flow,
}

/// The black panel's parts and their widths.
const PARTS: [(Part, f32); 9] = [
    (Part::View, 60.0),
    (Part::Bpm, 72.0),
    (Part::Click, 88.0),
    (Part::Counter, 116.0),
    (Part::Keys, 264.0),
    (Part::Span, 122.0),
    (Part::Global, 64.0),
    (Part::Listen, 74.0),
    (Part::Flow, 78.0),
];

/// Where the black panel's parts are in a band `width` px wide: x and width.
fn deck(width: f32) -> Vec<(Part, f32, f32)> {
    let w: f32 = PARTS.iter().map(|p| p.1).sum();
    let mut x = ((width - w) / 2.0).max(4.0).round();
    PARTS
        .into_iter()
        .map(|(p, w)| {
            x += w;
            (p, x - w, w)
        })
        .collect()
}

/// The top band, in its own px (`width` of them).
pub fn paint_band(ui: &mut Ui, s: &State, f: &FrameInfo, width: f32) {
    lang::raw(|| band(ui, s, f, width));
}

fn band(ui: &mut Ui, s: &State, f: &FrameInfo, width: f32) {
    let all = Rect::new(0.0, 0.0, width, band_h(s));
    ui.c.fill_rect_gradient(Rect::new(0.0, 0.0, width, CAPTION_H), ui.t.tone(Color::rgb(0x6c7477)), ui.t.tone(Color::rgb(0x646c6f)), 0.0);
    ui.c.fill_rect(Rect::new(0.0, 0.0, width, 1.0), ui.t.tone(Color::rgb(0x8b9396)));
    ui.c.fill_rect_gradient(Rect::span(0.0, width, CAPTION_H, band_h(s)), ui.t.tone(Color::rgb(0x6f7779)), ui.t.tone(Color::rgb(0x5a6164)), 0.0);
    ui.c.fill_rect(Rect::new(0.0, CAPTION_H, width, 1.0), ui.t.tone(Color::rgb(0x5d6467)));
    ui.hit(all, Action::DragWindow, "");
    caption(ui, s, f, width);

    let deck = deck(width);
    let (x0, x1) = (deck[0].1 - 3.0, deck.last().map_or(0.0, |p| p.1 + p.2) + 3.0);
    if x0 > 62.0 {
        let b = Rect::new(8.0, DECK_Y + 6.0, 20.0, 36.0);
        let hov = ui.hit(b, Action::Lune(LHit::Views), "Views: what shows around the timeline and the console");
        for k in 0..3 {
            ui.c.fill_rrect(Rect::new(b.x + 6.0, b.y + 4.0 + 12.0 * k as f32, 8.0, 8.0), 1.5, if hov { YELLOW } else { WHITE });
        }
        let b = Rect::new(34.0, DECK_Y + 14.0, 20.0, 20.0);
        let hov = ui.hit(b, Action::ToggleWin(Win::Browser), "The browser: sounds, plugins, projects");
        let i = b.inset(2.5);
        ui.c.fill_rect(i, if hov { YELLOW } else { INK });
        ui.c.fill_rect(i.inset(1.5), WHITE);
        ui.c.fill_rect(Rect::span(i.x + 6.0, i.right() - 1.5, i.y + 1.5, i.bottom() - 1.5), ui.t.tone(Color::rgb(0x565e61)));
    }
    if x1 + 44.0 < width {
        let (cx, cy) = (x1 + 24.0, DECK_Y + DECK_H / 2.0);
        let hov = ui.hit(Rect::new(cx - 14.0, cy - 14.0, 28.0, 28.0), Action::MenuItem(menus::HELP_MENU, menus::HELP_ABOUT), "About ONIRIQUE Studio");
        ui.c.fill_circle(cx, cy, 13.5, ui.t.tone(Color::rgb(0x2b3032)));
        ui.c.fill_circle(cx, cy, 11.5, ui.t.tone(Color::rgb(if hov { 0x7b8386 } else { 0x5b6265 })));
        center(ui, Font::new(20), Rect::new(cx - 6.0, cy - 7.0, 12.0, 14.0), ui.t.tone(Color::rgb(0x1f2325)), "i");
    }

    ui.c.fill_rrect(Rect::span(x0 - 1.5, x1 + 1.5, DECK_Y - 1.0, DECK_Y + DECK_H + 2.0), 5.0, ui.t.tone(Color::rgb(0x848c8f)));
    ui.c.fill_rrect(Rect::span(x0 - 1.0, x1 + 1.0, DECK_Y - 1.0, DECK_Y + DECK_H + 1.0), 5.0, ui.t.tone(Color::rgb(0x3a4043)));
    ui.c.fill_rrect(Rect::span(x0, x1, DECK_Y, DECK_Y + DECK_H), 4.0, BLACK);
    ui.c.fill_rect_gradient(Rect::span(x0 + 2.0, x1 - 2.0, DECK_Y + 3.0, DECK_Y + DECK_H - 3.0), ui.t.tone(Color::rgb(0x242424)), ui.t.tone(Color::rgb(0x1a1a1a)), 2.0);
    for &(p, x, w) in &deck {
        part(ui, s, f, p, Rect::new(x, DECK_Y + 4.0, w, DECK_H - 8.0));
    }
    if !s.lune.closed {
        flow_bar(ui, s, f, width);
    }
}

/// Where the menus start in the caption row.
const MENU_X: f32 = 14.0;
const MENU_FONT: Font = Font::new(13);

fn caption(ui: &mut Ui, s: &State, f: &FrameInfo, width: f32) {
    let cy = 13.0;
    // The window's keys at the right end.
    for (k, icon, action, hint) in [
        (1.0, Icon::Close, Action::Close, "Exit ONIRIQUE Studio"),
        (2.0, Icon::Restore, Action::Maximize, "Restore / maximize"),
        (3.0, Icon::Minimize, Action::Minimize, "Minimize"),
    ] {
        let r = Rect::new(width - 6.0 - 27.0 * k, 3.0, 26.0, 20.0);
        let hov = ui.hit(r, action, hint);
        if hov {
            ui.c.fill_rrect(r, 3.0, if icon == Icon::Close { RED } else { WHITE.with_alpha(70) });
        }
        match icon {
            Icon::Close => {
                for d in [-1.0, 1.0] {
                    ui.c.line(r.cx() - 4.5, cy - 4.5 * d, r.cx() + 4.5, cy + 4.5 * d, 2.0, WHITE);
                }
            }
            Icon::Minimize => ui.c.fill_rect(Rect::new(r.cx() - 5.5, cy + 2.0, 11.0, 2.5), WHITE),
            _ => {
                ui.c.stroke_rrect(Rect::new(r.cx() - 5.5, cy - 5.0, 11.0, 10.0), 0.5, 1.5, WHITE);
                ui.c.fill_rect(Rect::new(r.cx() - 5.5, cy - 5.0, 11.0, 3.0), WHITE);
            }
        }
    }
    let font = MENU_FONT;
    let mut x = MENU_X;
    for (i, title) in crate::lune_menus::TITLES.into_iter().enumerate() {
        let w = ui.c.text_width(font, title);
        let r = Rect::new(x - 5.0, 3.0, w + 10.0, 20.0);
        let hov = ui.hit(r, Action::Lune(LHit::Menu(i)), "");
        let open = s.lune.menu == Some(i) && s.playlist.popup.is_some() || i == 0 && s.menu_open.is_some();
        if hov || open {
            ui.c.fill_rrect(r, 2.0, WHITE.with_alpha(if open { 80 } else { 45 }));
        }
        mid(ui, font, x, cy, w + 2.0, ui.t.tone(Color::rgb(0xe6e9ea)), title);
        x += w + 11.0;
    }

    // Before them: recording in one click, undo, save; then the pattern in hand, and whether it plays or the song.
    let mut right = width - 96.0;
    for (icon, action, hint) in [
        (Icon::Save, Action::Util(Util::Save), "Save"),
        (Icon::Undo, Action::Util(Util::Undo), "Undo (right-click: the history)"),
        (Icon::Mic, Action::OneClick, "One-click audio recording"),
    ] {
        let r = Rect::new(right - 24.0, 3.0, 24.0, 20.0);
        let hov = ui.hit(r, action, hint);
        if hov {
            ui.c.fill_rrect(r, 3.0, WHITE.with_alpha(70));
        }
        icons::draw(ui.c, icon, Rect::new(r.cx() - 7.5, cy - 7.5, 15.0, 15.0), WHITE);
        right -= 26.0;
    }
    let px = pattern_x(width);
    if x + 110.0 < px {
        pattern(ui, s, px);
        let at = chip_at(ui, (px - 98.0, 2.0), px, "PAT", !s.song_mode(), Action::PatSong(false), "Pattern: play the current pattern");
        chip_at(ui, (at, 2.0), px, "SONG", s.song_mode(), Action::PatSong(true), "Song: play the arrangement");
        right = px - 104.0;
    }

    // The project's name in the middle, or right after the menus.
    let name = f.title.trim_start_matches('[').replace(']', "");
    let w = ui.c.text_width(bold(14), &name);
    let nx = ((width - w) / 2.0).max(x + 16.0);
    let r = Rect::new(nx - 8.0, 2.0, w + 34.0, 22.0);
    if r.right() < right {
        ui.hit(r, Action::Lune(LHit::Menu(crate::lune_menus::FILE)), "The project: new, open, save, export");
        lang::own(&name, || mid(ui, bold(14), nx, cy, w + 2.0, WHITE, &name));
        chevron(ui, nx + w + 16.0, cy, 4.5, false, WHITE);
    }
}

/// A thin ⌄, or › with `side`.
fn chevron(ui: &mut Ui, cx: f32, cy: f32, d: f32, side: bool, c: Color) {
    let p = if side { [(cx - d * 0.5, cy - d), (cx + d * 0.5, cy), (cx - d * 0.5, cy + d)] } else { [(cx - d, cy - d * 0.5), (cx, cy + d * 0.5), (cx + d, cy - d * 0.5)] };
    ui.c.polyline(&p, 1.7, c);
}

/// Three bars, lying or standing: the timeline's and the console's sign.
fn bars(ui: &mut Ui, cx: f32, cy: f32, standing: bool, c: Color) {
    for k in [-1.0, 0.0, 1.0] {
        let r = if standing { Rect::new(cx + 4.5 * k - 1.25, cy - 5.5, 2.5, 11.0) } else { Rect::new(cx - 6.0, cy + 4.5 * k - 1.25, 12.0, 2.5) };
        ui.c.fill_rect(r, c);
    }
}

fn flow_icon(ui: &mut Ui, f: Flow, cx: f32, cy: f32, c: Color, ground: Color) {
    match f {
        Flow::Rec => ui.c.fill_circle(cx, cy, 5.5, c),
        Flow::Midi => {
            ui.c.fill_circle(cx, cy, 6.0, c);
            for k in 0..5 {
                let a = std::f32::consts::PI * (1.0 + k as f32 / 4.0);
                ui.c.fill_circle(cx + a.cos() * 3.5, cy + 0.5 + a.sin() * 3.5, 0.9, ground);
            }
            ui.c.fill_rect(Rect::new(cx - 1.5, cy + 4.0, 3.0, 2.5), ground);
        }
        Flow::Edit => bars(ui, cx, cy, false, c),
        Flow::Mix => bars(ui, cx, cy, true, c),
    }
}

/// A box with a value in it, in the black panel.
fn value_box(ui: &mut Ui, r: Rect, c: Color, text: &str) {
    ui.c.fill_rrect(r, 2.0, ui.t.tone(Color::rgb(0x5b6164)));
    ui.c.fill_rrect(r.inset(1.0), 1.0, ui.t.tone(Color::rgb(0x2e3436)));
    center(ui, bold(12), r, c, text);
}

fn part(ui: &mut Ui, s: &State, f: &FrameInfo, p: Part, r: Rect) {
    let title = match p {
        Part::View => "VIEW",
        Part::Bpm => "BPM",
        Part::Click => "CLICK",
        Part::Counter => "COUNTER",
        Part::Global => "GLOBAL",
        Part::Listen => "MONITOR",
        Part::Flow => "WORKFLOW",
        Part::Keys => return keys(ui, s, f, r),
        Part::Span => return span(ui, s, r),
    };
    let head = Rect::new(r.x + 1.0, r.y, r.w - 1.0, 13.0);
    ui.c.fill_rect_gradient(head, ui.t.tone(Color::rgb(0x666e71)), ui.t.tone(Color::rgb(0x5f676a)), 0.0);
    center(ui, bold(12), head, BLACK, title);
    if matches!(p, Part::Bpm | Part::Click | Part::Counter) {
        corner(ui, Rect::new(head.x, head.y, head.w + 1.0, head.h + 1.0), 6.0, BLACK);
    }
    ui.c.fill_rect(Rect::new(r.x, r.y, 1.0, r.h), ui.t.tone(Color::rgb(0x3a3d3e)));
    let cy = r.y + 27.5;
    let glyph = |hov: bool| if hov { WHITE } else { GLYPH };
    match p {
        Part::View => {
            let on = |w: Win| s.shown(w) && (s.docked() == Some(w) || !s.is_max(w));
            for (i, (w, hint)) in [(Win::Playlist, "Timeline"), (Win::Mixer, "Console"), (Win::PianoRoll, "Piano roll")].into_iter().enumerate() {
                let b = Rect::new(r.x + 3.0 + 18.5 * i as f32, r.y + 14.0, 18.5, 26.0);
                let hov = ui.hit(b, Action::Lune(LHit::View(w)), hint);
                let c = if on(w) { YELLOW } else { glyph(hov) };
                match w {
                    Win::Playlist => bars(ui, b.cx(), cy, false, c),
                    Win::Mixer => bars(ui, b.cx(), cy, true, c),
                    _ => {
                        let q = Rect::new(b.cx() - 6.0, cy - 5.5, 12.0, 9.0);
                        ui.c.stroke_rrect(q, 0.5, 1.4, c);
                        ui.c.fill_rect(Rect::new(q.x, q.y, q.w, 3.0), c);
                        ui.c.fill_polygon(&[(b.cx() - 3.0, cy + 5.0), (b.cx() + 3.0, cy + 5.0), (b.cx(), cy + 7.5)], c);
                    }
                }
            }
        }
        Part::Bpm => {
            ui.hit(r, Action::Tempo, "Tempo (drag up/down: the whole number, or the decimal place the drag starts on)");
            let (big, less) = (Font::new(20), Font::new(13));
            let thousandths = (f.tempo.fract() * 1000.0).round() as i64 % 1000;
            let whole = format!("{}", f.tempo.trunc() as i64);
            let frac = if thousandths == 0 { String::new() } else { format!(".{thousandths:03}").trim_end_matches('0').to_string() };
            let ww = ui.c.text_width(big, &whole);
            let x = (r.x + 48.0 - ww - ui.c.text_width(less, &frac)).max(r.x + 4.0);
            // Without decimals in sight a drag anywhere moves the whole number.
            let mut place = |n: usize| if frac.is_empty() { r.right() } else { x + ww + ui.c.text_width(less, &frac[..n.min(frac.len())]) };
            s.tempo_digits.set([place(1), place(2), place(3)]);
            mid(ui, big, x, cy, r.w, WHITE, &whole);
            mid(ui, less, x + ww, cy + 2.0, r.w, GLYPH, &frac);
            let b = Rect::new(r.right() - 20.0, r.y + 14.0, 18.0, 26.0);
            let hov = ui.hit(b, Action::ToggleWin(Win::Tapper), "Tap the tempo");
            icons::draw(ui.c, Icon::Touch, Rect::new(b.cx() - 7.0, cy - 7.0, 14.0, 14.0), if s.shown(Win::Tapper) { YELLOW } else { glyph(hov) });
        }
        Part::Click => {
            let on = crate::metronome::on();
            let b = Rect::new(r.x + 3.0, r.y + 14.0, 20.0, 26.0);
            let hov = ui.hit(b, Action::Metronome, "Metronome [K] - right-click for the sound and volume");
            icons::draw(ui.c, Icon::Metronome, Rect::new(b.cx() - 8.0, cy - 8.5, 16.0, 16.0), if on { YELLOW } else { glyph(hov) });
            use crate::record::Opt;
            let store = crate::settings_file::store();
            let count = Opt::Precount.on(&store);
            let b = Rect::new(r.x + 24.0, cy - 6.5, 13.0, 13.0);
            let hov = ui.hit(b.outset(2.0), Action::RecOpt(Opt::Precount), crate::record::option_hint(Opt::Precount));
            ui.c.fill_rrect(b, 1.5, if count { YELLOW } else { glyph(hov) });
            center(ui, bold(12), b, BLACK, &crate::record::precount_bars(&store).to_string());
            let b = Rect::new(r.x + 42.0, cy - 8.0, 42.0, 16.0);
            ui.hit(b, Action::Lune(LHit::Click), "The metronome's sound, volume and count-in");
            value_box(ui, b, GLYPH, &format!("{} dB", crate::metronome::volume()));
        }
        Part::Counter => counter(ui, s, f, r, cy),
        Part::Global => {
            let armed = s.session.project.mixer.iter().any(|m| m.armed);
            let listen = s.session.project.mixer.iter().any(|m| listening(m).is_some());
            let solo = s.mixer.solo.is_some() || s.playlist.solo.is_some();
            let mute = !solo && s.session.project.mixer.iter().any(|m| !m.enabled);
            let clip = s.monitor.hold.iter().any(|h| h.0 > 0.0);
            for (l, on, h, hint, x, y) in [
                ("\u{25cf}", armed.then_some(RED), LHit::AllArm, "Disarm every track, or arm the current one", 13.0, 20.0),
                ("I", listen.then_some(BLUE), LHit::AllListen, "Input monitoring back to automatic on every track", 32.0, 20.0),
                ("OL", clip.then_some(RED), LHit::AllHolds, "Overload: the output went over 0 dB (click: clear)", 51.0, 20.0),
                ("S", solo.then_some(YELLOW), LHit::AllSolo, "Every solo off", 13.0, 33.0),
                ("M", mute.then_some(RED), LHit::AllMute, "Every mixer track on", 32.0, 33.0),
            ] {
                let b = Rect::new(r.x + x - 9.0, r.y + y - 6.5, 18.0, 13.0);
                let hov = ui.hit(b, Action::Lune(h), hint);
                let c = on.unwrap_or(glyph(hov));
                if l == "\u{25cf}" {
                    ui.c.fill_circle(b.cx(), b.cy(), 4.0, c);
                } else {
                    center(ui, bold(11), b, c, l);
                }
            }
        }
        Part::Listen => {
            let b = Rect::new(r.x + 4.0, r.y + 14.0, 20.0, 26.0);
            let hov = ui.hit(b, Action::Lune(LHit::Mute), "Listening: click to mute the loudspeakers");
            icons::draw(ui.c, if s.lune.mute { Icon::Mute } else { Icon::Speaker }, Rect::new(b.cx() - 8.0, cy - 8.0, 16.0, 16.0), if s.lune.mute { RED } else { glyph(hov) });
            let v = Rect::new(r.x + 25.0, cy - 8.0, 46.0, 16.0);
            ui.hit(v, Action::Lune(LHit::Level), LEVEL_HINT);
            let l = s.lune.level;
            let text = if l <= lune::LEVEL_MIN { "-inf".to_string() } else { format!("{l:.0} dB").replace("-0 dB", "0 dB") };
            value_box(ui, v, if s.lune.mute { RED } else { GLYPH }, &text);
        }
        Part::Flow => {
            for (i, w) in [Flow::Rec, Flow::Midi, Flow::Edit, Flow::Mix].into_iter().enumerate() {
                let b = Rect::new(r.x + 3.0 + 18.5 * i as f32, r.y + 14.0, 18.5, 26.0);
                let hov = ui.hit(b, Action::Lune(LHit::Flow(w)), ["Record: what the bar below shows", "MIDI: what the bar below shows", "Edit: what the bar below shows", "Mix: what the bar below shows"][i]);
                flow_icon(ui, w, b.cx(), cy, if s.lune.flow == w && !s.lune.closed { flow_color(w) } else { glyph(hov) }, ui.t.tone(Color::rgb(0x1e1e1e)));
            }
        }
        Part::Keys | Part::Span => {}
    }
}

const LEVEL_HINT: &str = "Listening level: the loudspeakers only, never a recording or an export (drag, wheel, double-click: 0 dB)";

/// `t` as bar, beat and 960ths of a quarter, counted from `one`.
fn bar_beat(s: &State, t: u32, one: u32) -> String {
    let p = &s.session.project;
    let bar = p.bar_ticks().max(1);
    let beat = (bar / u32::from(p.bar().0.max(1))).max(1);
    let less = (t % bar) % beat * 960 / u32::from(p.ppq.max(1));
    format!("{} | {} | {less:03}", t / bar + one, (t % bar) / beat + one)
}

/// The selection's start, end and length; without one the loop's, or the song's.
fn span(ui: &mut Ui, s: &State, r: Rect) {
    ui.hit(r, Action::Lune(LHit::Loop), "The selection, else the loop: start, end and length (click: loop on / off, drag it on the LOOP ruler)");
    let end = crate::playlist::clips(&s.session).iter().map(os_model::Clip::end).max().unwrap_or(0);
    let (a, b) = s.lune.range.or(s.playlist.range).unwrap_or((0, end));
        for (i, (l, v)) in [("START", bar_beat(s, a, 1)), ("STOP", bar_beat(s, b, 1)), ("LENGTH", bar_beat(s, b.saturating_sub(a), 0))].into_iter().enumerate() {
        let b = Rect::new(r.x + 5.0, r.y + 2.0 + 12.5 * i as f32, 43.0, 11.5);
        ui.c.fill_rect(b, ui.t.tone(Color::rgb(0x626a6d)));
        mid(ui, bold(11), b.x + 2.0, b.cy(), b.w - 2.0, BLACK, l);
        ends(ui, bold(11), r.right() - 7.0, b.cy(), WHITE, &v);
    }
}

fn counter(ui: &mut Ui, s: &State, f: &FrameInfo, r: Rect, cy: f32) {
    ui.hit(r, Action::Clock, s.clock.hint());
    ui.live(Live::Clock, r);
    if let Some(c) = s.session.rec.count.filter(|c| c.left() > 0) {
        return center(ui, bold(17), Rect::new(r.x, cy - 10.0, r.w, 20.0), RED, &format!("REC IN {}", c.left()));
    }
    // Bars count in beats and 960ths here, whatever the Studio interface's display shows between them.
    let bar = s.clock.mode == crate::clock::Mode::Bar;
    let clock = crate::clock::Clock { beat: s.clock.beat || bar, ..s.clock };
    let (a, b, c) = super::toolbar::position(s, f, &clock);
    let texts = if bar { [a.to_string(), b.to_string(), format!("{:03}", c * 10)] } else { [a.to_string(), format!("{b:02}"), format!("{c:02}")] };
    let mut x = r.right() - 10.0;
    for (i, t) in texts.iter().enumerate().rev() {
        ends(ui, Font::new(20), x, cy, WHITE, t);
        x -= ui.c.text_width(Font::new(20), t) + 6.0;
        if i > 0 {
            ui.c.fill_rect(Rect::new(x, cy - 7.0, 1.0, 16.0), GLYPH);
            x -= 5.0;
        }
    }
}

/// The six big keys: to the start, to the end, stop, play, record, loop.
fn keys(ui: &mut Ui, s: &State, f: &FrameInfo, r: Rect) {
    let playing = f.playing && !f.paused;
    let gold = Color::rgb(0x8a6410);
    let all: [(Action, Option<Color>, String); 6] = [
        (Action::Lune(LHit::ToStart), None, "To the previous marker, or the start".into()),
        (Action::Lune(LHit::ToEnd), None, "To the next marker, or the end".into()),
        (Action::Stop, (!f.playing).then_some(gold), "Stop [Space]".into()),
        (Action::Play, f.playing.then_some(TEAL), "Play / pause (Space plays / stops)".into()),
        (Action::Record, s.session.rec.armed.then_some(RED), crate::record::hint(&crate::settings_file::store())),
        (Action::Lune(LHit::Loop), s.playlist.range.map(|_| gold), "Loop on / off".into()),
    ];
    let w = r.w / all.len() as f32;
    for (i, (action, on, hint)) in all.into_iter().enumerate() {
        let b = Rect::new(r.x + w * i as f32 + 1.0, r.y - 1.0, w - 2.0, r.h + 2.0);
        let down = ui.down(b, &action);
        let hov = ui.hit(b, action, hint);
        ui.c.fill_rect(b, on.map_or(ui.t.tone(Color::rgb(0xaab0b3)), |c| c.shade(0.12)));
        let face = if on.is_some() { WHITE } else { ui.t.tone(Color::rgb(0x95999c)) };
        let face = if down { face.shade(-0.1) } else if hov { face.shade(0.05) } else { face };
        ui.c.fill_rect_gradient(b.inset(1.5), face.shade(0.02), face.shade(-0.04), 0.0);
        let c = on.unwrap_or(if i == 3 { TEAL.shade(-0.12) } else { ui.t.tone(Color::rgb(0x25292b)) });
        let (cx, cy) = (b.cx(), b.cy());
        match i {
            0 | 1 => {
                let d = if i == 0 { -1.0 } else { 1.0 };
                ui.c.fill_polygon(&[(cx - 4.5 * d, cy - 7.0), (cx + 4.5 * d, cy), (cx - 4.5 * d, cy + 7.0)], c);
                ui.c.fill_rect(Rect::new(cx + 6.0 * d - 1.0, cy - 7.0, 2.2, 14.0), c);
            }
            2 => ui.c.fill_rect(Rect::new(cx - 6.5, cy - 6.5, 13.0, 13.0), c),
            3 if s.session.rec.waiting => {
                for k in [-6.0, 0.0, 6.0] {
                    ui.c.fill_circle(cx + k, cy, 2.0, c);
                }
            }
            3 if playing || !f.playing => ui.c.fill_polygon(&[(cx - 5.5, cy - 7.5), (cx + 8.0, cy), (cx - 5.5, cy + 7.5)], c),
            3 => {
                ui.c.fill_rect(Rect::new(cx - 6.0, cy - 7.0, 4.0, 14.0), c);
                ui.c.fill_rect(Rect::new(cx + 2.0, cy - 7.0, 4.0, 14.0), c);
            }
            4 => ui.c.fill_circle(cx, cy, 7.0, if s.session.rec.armed { RED } else { Color::rgb(0x5e0a0e) }),
            _ => {
                use std::f32::consts::PI;
                for half in [0.0, PI] {
                    ui.c.arc(cx, cy, 7.0, half + 0.35, PI - 0.95, 2.0, c);
                    let a = half + PI - 0.55;
                    let (x, y) = (cx + a.cos() * 7.0, cy + a.sin() * 7.0);
                    let (dx, dy) = (-a.sin(), a.cos());
                    ui.c.fill_polygon(&[(x + a.cos() * 4.0, y + a.sin() * 4.0), (x - a.cos() * 4.0, y - a.sin() * 4.0), (x + dx * 5.5, y + dy * 5.5)], c);
                }
            }
        }
    }
}

/// What the bar of a workflow is made of, left to right.
enum Cell {
    /// A word that names what follows.
    Word(&'static str),
    /// A key, lit in amber.
    Key(String, bool, Action, String),
    /// What it turns on and off, its power key after its name.
    Power(&'static str, bool, Action, String),
    /// A value that opens a list.
    List(String, Action, &'static str),
    /// One arrow or two (`.0`: how many, negative to the left): the shortcut `.1`.
    Arrows(i32, &'static str),
    /// Under its name, a value between the letters that lower and raise it.
    Turn(&'static str, [String; 3], [Action; 2]),
    /// The computer's keyboard as piano keys.
    Letters,
    /// The chord played.
    Chord,
    /// The song in little, this wide.
    Song(f32),
    /// A raised grey key.
    Grey(&'static str, Action, &'static str),
    Gap(f32),
}

fn part_w(ui: &mut Ui, p: &Cell) -> f32 {
    let mut text = |t: &str| ui.c.text_width(bold(12), t);
    match p {
        Cell::Word(t) => (text(t) * 13.0 / 12.0).round() + 9.0,
        Cell::Key(t, ..) => (text(t) + 14.0).round(),
        Cell::Power(t, ..) => (text(t) + 33.0).round(),
        Cell::List(t, ..) => (text(t) + 22.0).round(),
        Cell::Arrows(..) => 22.0,
        Cell::Turn(..) => 74.0,
        Cell::Letters => LETTER_W * crate::lune_mouse::KEYS.len() as f32 + 4.0,
        Cell::Chord => 64.0,
        Cell::Song(w) | Cell::Gap(w) => *w,
        Cell::Grey(t, ..) => (text(t) + 16.0).round(),
    }
}

/// The parts of workflow `flow`'s bar.
fn parts(s: &State, flow: Flow, width: f32) -> Vec<Cell> {
    use crate::lune_keys::at;
    use crate::record::Opt;
    let store = crate::settings_file::store();
    let key = |t: &str, on: bool, a: Action, h: &str| Cell::Key(t.into(), on, a, h.into());
    let group = |name: &'static str, keys: &[(&str, &'static str)]| {
        let mut v = vec![Cell::Word(name)];
        v.extend(keys.iter().map(|(text, does)| Cell::Key(text.to_string(), false, at(does), hint(does))));
        v.push(Cell::Gap(12.0));
        v
    };
    let mut v = Vec::new();
    match flow {
        Flow::Edit => {
            v.extend(group("EDIT", &[("CUT", "Cut"), ("COPY", "Copy"), ("PASTE", "Paste"), ("DUPLICATE", "Duplicate Selection"), ("SEPARATE", "Separate Selection")]));
            v.push(Cell::Word("NUDGE"));
            v.push(Cell::List(crate::lune_edit::NUDGES[s.lune.nudge].0.into(), Action::Lune(LHit::Opens(List::Nudge)), "How far the nudge keys move the selection"));
            v.extend([(-2, "Nudge Left 2X"), (-1, "Nudge Left"), (1, "Nudge Right"), (2, "Nudge Right 2X")].map(|(n, does)| Cell::Arrows(n, does)));
            v.push(Cell::Gap(12.0));
            v.extend(group("SHIFT", &[("CUT", "Shift Cut"), ("PASTE", "Shift Paste"), ("DUPLICATE", "Shift Duplicate"), ("INSERT", "Shift Insert Time")]));
            v.extend(group("FADES", &[("FADE IN", "Fade To Clip Start"), ("FADE OUT", "Fade To Clip Stop"), ("X-FADE", "Create Fades")]));
            v.extend(group("CLIP", &[("MUTE", "Mute Selection"), ("CONSOLIDATE", "Consolidate Selection")]));
        }
        Flow::Midi => {
            v.push(Cell::Power("MIDI MERGE", Opt::Blend.on(&store), Action::RecOpt(Opt::Blend), crate::record::option_hint(Opt::Blend).into()));
            v.push(Cell::Gap(8.0));
            v.push(key("PANIC", false, crate::lune_menus::panic(), "Every sound off"));
            v.push(Cell::Power("MIDI KEYBOARD", s.toggles.contains(&"typing"), Action::Typing, hint("MIDI Keyboard Mode")));
            v.push(Cell::Gap(8.0));
            let letter = |us, scan, up: bool| format!("{}{}", crate::lune_mouse::letter(us, scan), if up { "\u{2191}" } else { "\u{2193}" });
            v.push(Cell::Turn("OCTAVE", [letter("Z", 0x2c, false), format!("{:+}", s.lune.octave), letter("X", 0x2d, true)], [LHit::Octave(-1), LHit::Octave(1)].map(Action::Lune)));
            v.push(Cell::Turn("VELOCITY", [letter("C", 0x2e, false), s.lune.velocity.to_string(), letter("V", 0x2f, true)], [LHit::Velocity(-10), LHit::Velocity(10)].map(Action::Lune)));
            v.extend([Cell::Gap(6.0), Cell::Letters, Cell::Gap(8.0), Cell::Word("STATUS"), Cell::Chord]);
        }
        Flow::Rec => {
            v.push(Cell::List("CUE OUTPUTS".into(), Action::Lune(LHit::Opens(List::Cues)), "The headphones' own mixes"));
            v.push(Cell::Gap(12.0));
            let roll = if s.lune.roll == 0 { "OFF".to_string() } else { s.lune.roll.to_string() };
            v.extend([Cell::Word("PRE / POST-ROLL"), Cell::List(roll, Action::Lune(LHit::Opens(List::Roll)), "The bars played before and after a recording"), Cell::Gap(12.0)]);
            v.extend([("COUNT-IN", Opt::Precount), ("WAIT", Opt::Wait), ("MIDI MERGE", Opt::Blend), ("LOOP RECORD", Opt::Loop)].map(|(l, o)| Cell::Power(l, o.on(&store), Action::RecOpt(o), crate::record::option_hint(o).into())));
            v.push(Cell::Gap(12.0));
            v.push(key("ARM", s.session.project.mixer.iter().any(|m| m.armed), Action::Lune(LHit::AllArm), "Disarm every track, or arm the current one"));
        }
        Flow::Mix => {
            v.push(Cell::Word("SOLO"));
            v.push(key("LATCH", !s.lune.xor, Action::Lune(LHit::Xor(false)), "Each solo joins the others"));
            v.push(key("X-OR", s.lune.xor, Action::Lune(LHit::Xor(true)), "A solo puts the others out"));
            v.extend([Cell::Gap(8.0), Cell::Song((width * 0.36).round()), Cell::Gap(8.0)]);
            v.push(Cell::Grey("MIXDOWN", Action::MenuItem(0, menus::FILE_EXPORT), "Export the song"));
            v.push(Cell::Gap(4.0));
            v.push(Cell::Grey("STREAM", Action::Mix(MHit::Stream), "ONIRIQUE STREAM on what you hear (right-click: its window)"));
        }
    }
    if matches!(flow, Flow::Edit | Flow::Midi) {
        v.push(Cell::Grey("EXPORT CLIP", at("Export Clips"), "The selected clips, each to its own file"));
    }
    v
}

/// The bar of the workflow in use, over the workspace: its parts in the middle, those that don't fit left out.
fn flow_bar(ui: &mut Ui, s: &State, f: &FrameInfo, width: f32) {
    let flow = s.lune.flow;
    let tint = flow_color(flow);
    let r = Rect::new(4.0, FLOW_Y, width - 8.0, FLOW_H);
    ui.c.fill_rect(Rect::new(0.0, FLOW_Y - 1.0, width, BAND_H - FLOW_Y + 1.0), ui.t.tone(Color::rgb(0x15191b)));
    ui.c.fill_rect_gradient(r, ui.t.tone(Color::rgb(0x2a3238)), ui.t.tone(BAR), 0.0);
    ui.c.fill_rect(Rect::new(4.0, FLOW_Y + FLOW_H, width - 8.0, 2.0), tint);
    ui.hit(r, Action::Swallow, "");
    let b = Rect::new(7.0, FLOW_Y + 3.0, 68.0, 24.0);
    let next = Flow::ALL[(flow as usize + 1) % Flow::ALL.len()];
    let hov = ui.hit(b, Action::Lune(LHit::Flow(next)), "The workflow: record, MIDI, edit or mix (click: the next one)");
    let ground = ui.t.tone(Color::rgb(if hov { 0x2b363c } else { 0x1d2429 }));
    ui.c.fill_rrect(b, 2.0, ground);
    flow_icon(ui, flow, b.x + 13.0, b.cy(), tint, ground);
    mid(ui, bold(14), b.x + 27.0, b.cy(), 40.0, tint, flow.name());
    corner(ui, b, 6.0, tint);

    let b = Rect::new(r.right() - 26.0, FLOW_Y + 4.0, 22.0, 22.0);
    let hov = ui.hit(b, Action::Lune(LHit::CloseBar), "Close this bar (a workflow's sign in the transport opens it again)");
    for d in [-1.0, 1.0] {
        ui.c.line(b.cx() - 4.5, b.cy() - 4.5 * d, b.cx() + 4.5, b.cy() + 4.5 * d, 1.8, if hov { WHITE } else { GLYPH });
    }
    let (from, end) = (86.0, b.x - 6.0);
    let mut all = parts(s, flow, width);
    let mut widths: Vec<f32> = all.iter().map(|p| part_w(ui, p)).collect();
    // Too many for the window: the last ones go, but for the key at the end.
    while widths.iter().sum::<f32>() > end - from && all.len() > 1 {
        let k = all.len() - if matches!(all.last(), Some(Cell::Grey(..))) { 2 } else { 1 };
        all.remove(k);
        widths.remove(k);
    }
    let mut x = ((width - widths.iter().sum::<f32>()) / 2.0).max(from).round();
    for (p, w) in all.into_iter().zip(widths) {
        flow_part(ui, s, f, p, Rect::new(x, FLOW_Y + 4.0, w, 22.0));
        x += w;
    }
}

fn flow_part(ui: &mut Ui, s: &State, f: &FrameInfo, p: Cell, r: Rect) {
    let face = |ui: &mut Ui, b: Rect, hov: bool| {
        ui.c.fill_rrect(b, 2.0, ui.t.tone(Color::rgb(0x1a2024)));
        ui.c.fill_rrect(b.inset(1.0), 1.0, ui.t.tone(Color::rgb(if hov { 0x3a464c } else { 0x262e33 })));
    };
    let ink = |hov: bool| if hov { WHITE } else { ui_ink() };
    match p {
        Cell::Gap(_) => {}
        Cell::Word(text) => mid(ui, bold(13), r.x, r.cy(), r.w, WHITE, text),
        Cell::Key(text, on, action, hint) => {
            let b = Rect::new(r.x + 1.0, r.y, r.w - 2.0, r.h);
            let hov = ui.hit(b, action, hint);
            if on {
                ui.c.fill_rrect(b, 2.0, Color::rgb(0xb98a2c));
                ui.c.fill_rect_gradient(b.inset(1.0), Color::rgb(0x5a4a22), Color::rgb(0x6f5a28), 1.0);
            } else {
                face(ui, b, hov);
            }
            center(ui, bold(12), b, if on { YELLOW } else { ink(hov) }, &text);
        }
        Cell::Power(text, on, action, hint) => {
            let hov = ui.hit(r, action, hint);
            mid(ui, bold(12), r.x + 4.0, r.cy(), r.w - 26.0, WHITE, text);
            let b = Rect::new(r.right() - 25.0, r.y, 22.0, r.h);
            if on {
                ui.c.fill_rrect(b, 2.0, Color::rgb(0xb98a2c));
                ui.c.fill_rect_gradient(b.inset(1.0), Color::rgb(0x5a4a22), Color::rgb(0x6f5a28), 1.0);
            } else {
                face(ui, b, hov);
            }
            power(ui, b.cx(), b.cy(), if on { YELLOW } else { ink(hov) });
        }
        Cell::List(text, action, hint) => {
            let b = Rect::new(r.x + 1.0, r.y, r.w - 3.0, r.h);
            let hov = ui.hit(b, action, hint);
            face(ui, b, hov);
            center(ui, bold(12), Rect::new(b.x, b.y, b.w - 5.0, b.h), ink(hov), &text);
            corner(ui, b, 5.0, GLYPH);
        }
        Cell::Arrows(n, does) => {
            let b = Rect::new(r.x + 1.0, r.y, r.w - 2.0, r.h);
            let hov = ui.hit(b, crate::lune_keys::at(does), hint(does));
            face(ui, b, hov);
            let d = n.signum() as f32;
            for k in 0..n.abs() {
                let cx = b.cx() + if n.abs() == 2 { 6.0 * k as f32 - 3.0 } else { 0.0 };
                ui.c.fill_polygon(&[(cx - 3.0 * d, b.cy() - 4.5), (cx + 3.0 * d, b.cy()), (cx - 3.0 * d, b.cy() + 4.5)], ink(hov));
            }
        }
        Cell::Turn(name, [down, value, up], [lower, raise]) => {
            center(ui, bold(11), Rect::new(r.x, FLOW_Y + 2.0, r.w, 12.0), WHITE, name);
            let third = |i: f32| Rect::new(r.x + 3.0 + 23.0 * i, FLOW_Y + 14.0, 22.0, 14.0);
            for (b, text, action, hint) in [
                (third(0.0), down, lower, "Lower: the notes the computer's keyboard plays"),
                (third(2.0), up, raise, "Higher: the notes the computer's keyboard plays"),
            ] {
                let hov = ui.hit(b, action, hint);
                center(ui, bold(12), b, ink(hov), &text);
            }
            center(ui, bold(12), third(1.0), WHITE, &value);
        }
        Cell::Letters => letters(ui, s, r.x),
        Cell::Chord => {
            if let Some(c) = super::toolbar::chord_shown(s) {
                mid(ui, bold(14), r.x, r.cy(), r.w, YELLOW, c);
            }
        }
        Cell::Song(_) => song(ui, s, f, Rect::new(r.x, FLOW_Y + 3.0, r.w, 24.0)),
        Cell::Grey(text, action, hint) => {
            let b = Rect::new(r.x + 1.0, r.y, r.w - 2.0, r.h);
            let hov = ui.hit(b, action, hint);
            ui.c.fill_rrect(b, 3.0, ui.t.tone(Color::rgb(0x15191b)));
            let c = ui.t.tone(Color::rgb(if hov { 0x737c81 } else { 0x5d666b }));
            ui.c.fill_rect_gradient(b.inset(1.0), c, c.shade(-0.07), 2.0);
            center(ui, bold(12), b, ink(hov), text);
        }
    }
}

/// The words of the workflow bar's keys.
fn ui_ink() -> Color {
    Color::rgb(0xd4d9db)
}

/// The sign of a power key.
fn power(ui: &mut Ui, cx: f32, cy: f32, c: Color) {
    use std::f32::consts::PI;
    ui.c.arc(cx, cy + 0.5, 4.5, -PI / 2.0 + 0.65, 2.0 * PI - 1.3, 1.6, c);
    ui.c.fill_rect(Rect::new(cx - 0.8, cy - 5.5, 1.6, 5.5), c);
}

const LETTER_W: f32 = 16.0;

/// The notes the computer's keyboard plays, a key each, side by side: its letter, the C's and the F's with their name.
fn letters(ui: &mut Ui, s: &State, x: f32) {
    let held: Vec<i32> = s.piano.typed.iter().map(|k| k.1 - 60 - 12 * s.lune.octave).collect();
    for (k, &(_, us, scan)) in crate::lune_mouse::KEYS.iter().enumerate() {
        let r = Rect::new(x + LETTER_W * k as f32, FLOW_Y + 2.0, LETTER_W - 1.0, 26.0);
        let lit = held.contains(&(k as i32));
        let white = Color::rgb(0xe4e7e8);
        ui.c.fill_rrect(r, 1.5, if lit { VIOLET } else { white });
        let dark = [1, 3, 6, 8, 10].contains(&(k % 12));
        if dark {
            ui.c.fill_rect(Rect::new(r.x - 0.5, r.y, r.w + 1.0, 16.0), if lit { VIOLET } else { BLACK });
        }
        center(ui, bold(11), Rect::new(r.x, r.y + 1.0, r.w, 13.0), if dark || lit { WHITE } else { INK }, &crate::lune_mouse::letter(us, scan));
        if [0, 5].contains(&(k % 12)) {
            let name = format!("{}{}", if k % 12 == 0 { "C" } else { "F" }, 5 + s.lune.octave + k as i32 / 12);
            center(ui, Font::new(9), Rect::new(r.x, r.y + 15.0, r.w, 10.0), if lit { WHITE } else { Color::rgb(0x5b6265) }, &name);
        }
    }
}

/// The whole song (or the pattern) in little, a line per track, and where it plays: a press or a drag goes there.
fn song(ui: &mut Ui, s: &State, f: &FrameInfo, r: Rect) {
    if r.w < 60.0 {
        return;
    }
    ui.live(Live::Clock, r);
    let range = crate::song_pos_ui::range(s);
    let pos = crate::song_pos_ui::shown(s, f.playing, f.song, f.tick, f.song_pos_drag);
    ui.hit(r, Action::Lune(LHit::Song), if range.is_some() { crate::song_pos_ui::hint(s, pos) } else { "Song position: the arranger is empty".into() });
    ui.c.fill_rect(r, ui.t.tone(Color::rgb(0x11161a)));
    let i = r.inset(1.0);
    ui.c.fill_rect(i, ui.t.tone(Color::rgb(0x1d2529)));
    let Some(range) = range else { return };
    let k = i.w / range.max(1) as f32;
    if s.song_mode() {
        let clips = crate::playlist::clips(&s.session);
        let (lo, hi) = clips.iter().fold((u16::MAX, 0), |(lo, hi), c| (lo.min(c.track), hi.max(c.track)));
        let step = (i.h - 3.0) / f32::from(hi.saturating_sub(lo) + 1);
        for c in clips {
            let y = i.y + 1.5 + step * f32::from(c.track - lo);
            let col = row_color(s, c.track);
            ui.c.fill_rect(Rect::new(i.x + c.position as f32 * k, y, (c.length as f32 * k).max(1.0), (step * 0.55).clamp(1.0, 4.0)), col.mix(ui.t.tone(Color::rgb(0x1d2529)), 0.25));
        }
    } else if let Some(p) = s.session.project.pattern(s.pattern()) {
        let (lo, hi) = p.notes.iter().fold((u16::MAX, 0), |(lo, hi), n| (lo.min(n.key), hi.max(n.key)));
        let step = (i.h - 4.0) / f32::from(hi.saturating_sub(lo) + 1);
        for n in &p.notes {
            let y = i.y + 2.0 + step * f32::from(hi - n.key);
            ui.c.fill_rect(Rect::new(i.x + n.position as f32 * k, y, (n.length as f32 * k).max(1.0), step.clamp(1.0, 3.0)), GLYPH.mix(BLACK, 0.3));
        }
    }
    ui.c.fill_rect(Rect::new(i.x + (pos.min(range) as f32 * k).round().min(i.w - 1.5), r.y, 1.5, r.h), WHITE);
}

/// The pattern in hand, at `x` in the caption row: ▸ its menu, its name, "+" a new one.
fn pattern(ui: &mut Ui, s: &State, x: f32) {
    let r = Rect::new(x, 2.0, 142.0, 22.0);
    ui.c.fill_rrect(r, 2.0, ui.t.tone(Color::rgb(0x1f262a)));
    let dark = ui.t.tone(Color::rgb(0x252d32));
    let cell = |ui: &mut Ui, b: Rect, a: Action, hint: String| {
        let hov = ui.hit(b, a, hint);
        ui.c.fill_rect(b.inset(1.0), if hov { ui.t.tone(Color::rgb(0x39454b)) } else { dark });
        if hov { WHITE } else { GLYPH }
    };
    let b = Rect::new(r.x, r.y, 18.0, r.h);
    let c = cell(ui, b, Action::PatternPrev, "Pattern options".into());
    chevron(ui, b.cx(), b.cy(), 4.0, true, c);
    let n = s.pattern().max(1);
    let name = crate::patterns::name_of(&s.session, n);
    let b = Rect::new(r.x + 18.0, r.y, 106.0, r.h);
    cell(ui, b, Action::PatternNext, name.clone());
    if let Some(c) = s.session.project.pattern(n).and_then(|p| p.color).map(super::rgb) {
        ui.c.fill_rect(Rect::new(b.x + 1.0, b.y + 1.0, 3.0, b.h - 2.0), c);
    }
    lang::raw(|| mid(ui, bold(12), b.x + 8.0, b.cy(), b.w - 12.0, WHITE, &name));
    let b = Rect::new(r.x + 124.0, r.y, 18.0, r.h);
    let c = cell(ui, b, Action::PatternAdd, "New pattern (find first / next empty)".into());
    center(ui, bold(15), b, c, "+");
}

// ------------------------------------------------------------------------------------------------ around the workspace

/// The strips around the workspace; what floats goes over them.
pub fn paint_around(ui: &mut Ui, s: &State, f: &FrameInfo) {
    use crate::app::Seg;
    if focus_shown(s) {
        let r = focus_rect(s);
        ui.part(Seg::LuneFocus, r, |ui| lang::raw(|| focus(ui, s, r)));
    }
    let r = right_rect(s);
    if r.w > 0.0 {
        ui.part(Seg::LuneRight, r, |ui| lang::raw(|| monitor(ui, s, r)));
    }
    let r = status_rect(s);
    if r.h > 0.0 {
        let hint = lang::tr(if !f.hint.is_empty() { &f.hint } else { s.message.as_deref().unwrap_or("") }).into_owned();
        ui.part(Seg::LuneStatus, r, |ui| lang::raw(|| status(ui, s, &hint, r)));
    }
}

fn status(ui: &mut Ui, s: &State, hint: &str, r: Rect) {
    ui.c.fill_rect_gradient(r, ui.t.tone(Color::rgb(0x292a2e)), ui.t.tone(STATUS), 0.0);
    ui.c.fill_rect(Rect::new(r.x, r.y, r.w, 1.0), BLACK);
    ui.c.fill_rect(Rect::new(r.x, r.y + 1.0, r.w, 1.0), ui.t.tone(Color::rgb(0x3b3d42)));
    ui.hit(r, Action::Swallow, "");
    let (small, text) = (Font::new(12), Font::new(14));
    let cy = r.cy() + 1.0;
    let line = |ui: &mut Ui, x: f32| ui.c.fill_rect(Rect::new(x, r.y + 8.0, 1.0, r.h - 15.0), ui.t.tone(Color::rgb(0x55595e)));
    let d = crate::device::last();
    let hov = ui.hit(Rect::new(r.x, r.y, device_w(s), r.h), Action::Lune(LHit::Audio), "The audio device and its settings");
    let ink = if hov { WHITE } else { ui.t.tone(Color::rgb(0xd3d8da)) };
    let cells = [
        ("AUDIO DEVICE", 86.0, 122.0, d.as_ref().map_or("none".to_string(), |d| d.name.clone())),
        ("RATE", 38.0, 66.0, d.as_ref().map_or(String::new(), |d| format!("{:.1} kHz", f64::from(d.rate) / 1000.0))),
        ("CLOCK", 46.0, 70.0, "INTERNAL".to_string()),
        ("BUFFER SIZE", 80.0, 50.0, d.as_ref().and_then(|d| d.fixed).map_or("auto".to_string(), |b| b.to_string())),
    ];
    let mut x = r.x + 10.0;
    for (l, lw, vw, v) in cells {
        if l == "CLOCK" && device_w(s) < 500.0 {
            continue;
        }
        mid(ui, small, x, cy, lw, LABEL, l);
        mid(ui, text, x + lw, cy, vw - 10.0, ink, &v);
        corner(ui, Rect::new(x, r.y, lw + vw, r.h - 6.0), 5.0, LABEL);
        line(ui, x + lw + vw + 2.0);
        x += lw + vw + 10.0;
    }

    // Three small gauges, their names over them.
    let c = cpu_rect(s);
    let now = &s.cpu.now;
    ui.hit(c, Action::CpuPanel, "");
    let load = now.load as f32 / 100.0;
    let voices = if now.dropouts > 0 { ("Drops", s.cpu.dropout_text().to_string(), if now.lit { 1.0 } else { 0.0 }) } else { ("Voices", now.voices.to_string(), now.voices as f32 / 128.0) };
    let memory = now.mem_mb.map_or("-".to_string(), |m| if m >= 1000 { format!("{:.1} GB", m as f32 / 1000.0) } else { format!("{m} MB") });
    for (i, (l, v, k)) in [("Render", format!("{}%", now.load), load), ("Memory", memory, now.mem_mb.unwrap_or(0) as f32 / 8192.0), voices].into_iter().enumerate() {
        let x = c.x + 8.0 + 82.0 * i as f32;
        mid(ui, small, x, cy - 7.0, 70.0, GLYPH, l);
        let b = Rect::new(x, cy + 0.5, 24.0, 10.0);
        ui.c.fill_rect(b, BLACK);
        let i = b.inset(1.0);
        ui.c.fill_rect(i, Color::rgb(0x1c3a14));
        let k = k.clamp(0.0, 1.0);
        ui.c.fill_rect(Rect::new(i.x, i.y, i.w * k, i.h), if k >= 0.9 { RED } else if k >= 0.7 { YELLOW } else { Color::rgb(0x2f9c1c) });
        mid(ui, small, x + 29.0, cy + 6.0, 50.0, GLYPH, &v);
    }
    line(ui, c.right());

    let h = hint_rect(s);
    let chord = super::toolbar::chord_shown(s);
    let cw = chord.map_or(0.0, |c| ui.c.text_width(bold(14), c) + 14.0);
    if let Some(c) = chord {
        mid(ui, bold(14), h.right() - cw, cy, cw, YELLOW, c);
    }
    mid(ui, text, h.x + 6.0, cy, h.w - 12.0 - cw, ink, hint);

    let (cx, cy) = (r.right() - 24.0, r.cy() + 1.0);
    ui.c.stroke_circle(cx, cy, 13.5, 1.6, Color::rgb(0x7fd8c4));
    icons::logo(ui.c, cx, cy, 7.5, Color::rgb(0x9fe6d6));
}

/// The monitor strip: the output's level, what else shows, and what the loudspeakers get.
fn monitor(ui: &mut Ui, s: &State, r: Rect) {
    ui.c.fill_rect(r, ui.t.tone(METAL));
    ui.c.fill_rect(Rect::new(r.x, r.y, 1.0, r.h), BLACK);
    ui.hit(r, Action::Swallow, "");
    let p = meter_panel(s);
    screen(ui, p, 4.0);
    icons::logo(ui.c, p.cx(), p.y + 18.0, 10.0, ui.t.tone(Color::rgb(0x8d9396)));
    let m = meter_rect(s);
    // The whole playback's loudness, its true peak under it.
    let l = &s.monitor.loud;
    let line = |y: f32| Rect::new(p.x, p.y + y, p.w, 14.0);
    let v = super::toolbar::lufs_text;
    center(ui, bold(16), line(33.0), WHITE, &v(l.integrated));
    center(ui, Font::new(10), line(46.0), LABEL, "LUFS");
    center(ui, Font::new(12), line(60.0), if l.peak > 0.0 { RED } else { GLYPH }, &format!("pk {}", v(l.peak)));
    ui.hit(Rect::new(p.x, p.y + 30.0, p.w, 46.0), Action::Swallow, "Loudness since playback started (LUFS), and its true peak");
    for i in 0..2 {
        let b = Rect::new(if i == 0 { m.x } else { m.right() - 14.0 }, m.y, 14.0, m.h);
        ui.c.fill_rrect(b.outset(1.5), 1.5, BLACK);
        meter(ui, b, s.monitor.meter_db[i], s.monitor.hold[i].0);
        center(ui, bold(12), Rect::new(b.x, m.bottom() + 6.0, b.w, 14.0), GLYPH, ["L", "R"][i]);
    }
    let marks = meter_marks(m, 13.0);
    for (k, (y, l)) in marks.iter().enumerate() {
        // The last number goes under the bars, between their letters.
        let at = if k + 1 == marks.len() && m.bottom() - y < 6.0 { m.bottom() + 13.0 } else { *y };
        center(ui, Font::new(11), Rect::new(m.x + 14.0, at - 6.0, m.w - 28.0, 12.0), LABEL, l);
        for x in [m.x - 6.0, m.right() + 3.0] {
            ui.c.fill_rect(Rect::new(x, *y, 3.0, 1.0), LABEL);
        }
    }

    let l = &s.lune;
    let low = Rect::span(p.x - 1.0, p.right() + 1.0, r.bottom() - lower_h(r.h) + 5.0, r.bottom() - 98.0);
    ui.c.fill_rrect(low, 3.0, ui.t.tone(PANEL));
    // Each part: its name, a line over it but the first, then its keys, `half` a line of two.
    let mut y = low.y + 3.0;
    let mut title = |ui: &mut Ui, name: &str, lines: f32| {
        let at = y;
        if at > low.y + 4.0 {
            ui.c.fill_rect(Rect::new(low.x + 3.0, at - 3.0, low.w - 6.0, 1.0), ui.t.tone(METAL));
        }
        let f = ui.c.fit_font(Font::new(12), name, low.w - 4.0);
        center(ui, f, Rect::new(low.x, at, low.w, 14.0), LABEL, name);
        y += 17.0 + 31.0 * lines + 6.0;
        at + 16.0
    };
    let key = |y: f32, i: usize| Rect::new(low.x + 5.0, y + 31.0 * i as f32, low.w - 10.0, 28.0);
    let half = |y: f32, i: usize| Rect::new(low.x + 5.0 + (low.w - 6.0) / 2.0 * i as f32, y, (low.w - 14.0) / 2.0, 28.0);
    use os_engine::engine as e;
    if lower_h(r.h) >= LOWER_H {
        let at = title(ui, "BYPASS", 3.0);
        for (i, (text, part, hint)) in [
            ("EXTENSIONS", e::BYPASS_TAPE | e::BYPASS_SUM, "Lit: the song is heard without its tape machines and consoles (an export has them)"),
            ("INSERTS", e::BYPASS_INSERTS, "Lit: the song is heard without its effects (an export has them)"),
            ("ALL\nPROCESSING", e::BYPASS_TAPE | e::BYPASS_SUM | e::BYPASS_INSERTS, "Lit: the song is heard without its tapes, consoles and effects (an export has them)"),
        ]
        .into_iter()
        .enumerate()
        {
            plate(ui, key(at, i), text, (l.bypass & part == part).then_some(YELLOW), Action::Lune(LHit::Bypass(part)), hint);
        }
    }
    let at = title(ui, "SHOW", 3.0);
    let cues = s.session.project.mixer.iter().any(|m| m.lune.cue);
    for (i, (text, on, a, hint)) in [
        ("CONTROL\nROOM", l.dim, Action::Lune(LHit::Opens(List::Room)), "Control room: dim, mono, mute, the reference"),
        ("CUE\nOUTPUTS", cues, Action::Lune(LHit::Opens(List::Cues)), "The headphones' own mixes"),
        ("MONITOR\nCONTROLLER", false, Action::Lune(LHit::Audio), "The audio device and its settings"),
    ]
    .into_iter()
    .enumerate()
    {
        plate(ui, key(at, i), text, on.then_some(YELLOW), a, hint);
        if i < 2 {
            corner(ui, key(at, i).inset(2.0), 5.0, INK);
        }
    }
    let curves = lower_h(r.h) > LOWER_H;
    let at = title(ui, if curves { "MONITOR" } else { "CORRECTION" }, if curves { 1.0 + CURVES_H / 31.0 } else { 1.0 });
    if curves {
        center(ui, Font::new(12), Rect::new(low.x, at - 4.0, low.w, 14.0), LABEL, "CORRECTION");
    }
    for (i, (text, name, ears, hint)) in [
        ("HEAD\nPHONE", "HEADPHONES", Ears::Phones, "The headphones' correction, from a file of filters (right-click: choose it)"),
        ("MAIN\nMON", "MAIN MON", Ears::Main, "The loudspeakers' correction, from a file of filters (right-click: choose it)"),
    ]
    .into_iter()
    .enumerate()
    {
        let on = l.correct == Some(ears);
        if !curves {
            plate(ui, half(at, i), text, on.then_some(YELLOW), Action::Lune(LHit::Correct(ears)), hint);
            continue;
        }
        let b = Rect::new(low.x + 5.0, at + 12.0 + 45.0 * i as f32, low.w - 10.0, 42.0);
        let hov = ui.hit(b, Action::Lune(LHit::Correct(ears)), hint);
        ui.c.fill_rrect(b, 3.0, ui.t.tone(Color::rgb(if hov { 0x596065 } else { 0x4a5054 })));
        let g = Rect::new(b.x + 2.0, b.y + 2.0, b.w - 4.0, 24.0);
        ui.c.fill_rect(g, BLACK);
        for k in 1..4 {
            ui.c.fill_rect(Rect::new(g.x, g.y + 6.0 * k as f32, g.w, 1.0), ui.t.tone(Color::rgb(0x272c2f)));
        }
        let shape = |k: usize| l.correction[ears as usize].as_ref().map_or(0.0, |c| c.0.shape(20.0 * 1000f64.powf(k as f64 / 32.0))) as f32;
        let line: Vec<(f32, f32)> = (0..=32).map(|k| (g.x + g.w * k as f32 / 32.0, g.cy() - (shape(k) * 0.9).clamp(-10.0, 10.0))).collect();
        ui.c.polyline(&line, 1.4, if on { YELLOW } else { ui.t.tone(Color::rgb(0x7a8288)) });
        let f = ui.c.fit_font(bold(12), name, b.w - 4.0);
        center(ui, f, Rect::new(b.x, g.bottom(), b.w, b.bottom() - g.bottom()), if on { YELLOW } else { WHITE }, name);
    }
    let at = title(ui, "OUTPUT", 1.0);
    plate(ui, half(at, 0), "MONO", l.mono.then_some(YELLOW), Action::Lune(LHit::Mono), "Listen in mono");
    plate(ui, half(at, 1), "MUTE", l.mute.then_some(RED), Action::Lune(LHit::Mute), "Mute the loudspeakers");

    let k = Rect::span(p.x, p.right(), r.bottom() - 93.0, r.bottom() - 5.0);
    screen(ui, k, 4.0);
    ui.hit(k, Action::Lune(LHit::Level), LEVEL_HINT);
    let off = l.gain() == 0.0;
    chrome(ui, k.cx(), k.y + 38.0, 26.0, 1.0 - l.level / lune::LEVEL_MIN, if off { RED } else { Color::rgb(0x8cff1a) });
    center(ui, bold(13), Rect::new(k.x, k.bottom() - 18.0, k.w, 14.0), if off { RED } else { ui.t.tone(Color::rgb(0xd5d9db)) }, &if l.mute { "MUTE".into() } else { lune::level_text(l.level) });
}

fn focus(ui: &mut Ui, s: &State, r: Rect) {
    ui.c.fill_rect(r, BLACK);
    ui.hit(r, Action::Swallow, "");
    let r = Rect::new(r.x + 1.0, r.y, r.w - 3.0, r.h);
    let n = s.selected_mixer.min(mx::inserts(&s.session));
    let sums = n == 0 || mx::receives(&s.session, n);
    let plan = Plan::new([false, false, sums, true, true, true, true, true, true], r.h);
    strip(ui, s, n, r, &plan);
}

// ------------------------------------------------------------------------------------------------ the console

const HEAD_H: f32 = 19.0;
const SLOT_H: f32 = 25.0;
const NAME_H: f32 = 27.0;
const NAV_W: f32 = 90.0;
/// The rows' own column, left of the strips.
const GUTTER: f32 = 28.0;

/// What a strip shows over its fader.
#[derive(Debug, Clone, PartialEq)]
struct Plan {
    rows: [bool; Row::ALL.len()],
    slots: usize,
    sends: usize,
}

impl Plan {
    /// Those of `rows` that fit a strip `h` tall, the least needed left out first.
    fn new(rows: [bool; Row::ALL.len()], h: f32) -> Plan {
        let mut p = Plan { rows, slots: 2, sends: 2 };
        let (least, full) = if rows[Row::Fader as usize] { (FADER_MIN, FADER_FULL) } else { (NAME_H, NAME_H) };
        for drop in [Row::Utility, Row::Cues, Row::Tape, Row::Console, Row::Sends, Row::Inputs, Row::Output, Row::Inserts] {
            if p.height() + least <= h {
                break;
            }
            p.rows[drop as usize] = false;
        }
        // More slots while the fader keeps its full length.
        while p.rows[Row::Inserts as usize] && p.slots < SLOTS && p.height() + SLOT_H + full <= h {
            p.slots += 1;
        }
        while p.rows[Row::Sends as usize] && p.sends < 4 && p.height() + SLOT_H + full <= h {
            p.sends += 1;
        }
        p
    }

    /// The fader's isn't one of the rows over it.
    fn row_h(&self, r: Row) -> f32 {
        if !self.rows[r as usize] || r == Row::Fader {
            return 0.0;
        }
        HEAD_H
            + match r {
                Row::Inputs | Row::Output => 34.0,
                Row::Utility | Row::Tape => 30.0,
                Row::Console => 50.0,
                Row::Cues => SLOT_H + 11.0,
                Row::Inserts => SLOT_H * self.slots as f32 + 11.0,
                Row::Sends => SLOT_H * self.sends as f32 + 11.0,
                Row::Fader => 0.0,
            }
    }

    fn height(&self) -> f32 {
        Row::ALL.iter().map(|&r| self.row_h(r)).sum::<f32>()
    }
}

/// The fader's faceplate and the name under it: at least, and with its fader at full length.
const FADER_MIN: f32 = 320.0;
const FADER_FULL: f32 = 396.0;
/// The most insert slots a strip shows at once; the wheel shows the others.
const SLOTS: usize = 10;

/// The console's strips in order: every track, or the spilled bus and what feeds it.
fn strips(s: &State) -> Vec<u16> {
    let all = 1..=mx::inserts(&s.session);
    match s.lune.spill {
        Some(b) => all.filter(|&n| n == b || mx::send(&s.session, n, b).is_some()).collect(),
        None => all.collect(),
    }
}

/// A strip's width in the console.
pub fn strip_w(s: &State) -> f32 {
    if s.lune.small { 74.0 } else { 97.0 }
}

/// The place of track `n` along the console's scroll, and its width.
pub fn strip_place(s: &State, n: u16) -> Option<(f32, f32)> {
    let w = strip_w(s);
    strips(s).iter().position(|&k| k == n).map(|i| (i as f32 * w, w))
}

/// The console, in the mixer's window.
pub fn paint_console(ui: &mut Ui, s: &State, r: Rect) {
    lang::raw(|| console(ui, s, r));
}

fn console(ui: &mut Ui, s: &State, r: Rect) {
    super::window_body(ui, r);
    let outer = r;
    let n = mx::inserts(&s.session);
    let spill = s.lune.spill.filter(|&b| b <= n);
    let title = spill.map_or(format!("Console  \u{203a}  {n} tracks"), |b| format!("Console  \u{203a}  {} and what feeds it", mx::name(&s.session, b)));
    let bare = super::bare(s, Win::Mixer);
    let (r, client) = super::framed(ui, s, Win::Mixer, r, &title, 34.0, true);
    if !bare {
        let b = Rect::new(r.x + 8.0, r.y + 2.0, 18.0, 18.0);
        let hov = ui.hit(b, Action::Mix(MHit::Options), "Console options");
        icons::draw(ui.c, Icon::ArrowRight, b, if hov { ui.t.glyph } else { ui.t.text });
    }
    if r.h < 2.0 * crate::app::TITLE_H {
        return;
    }
    s.cables.borrow_mut().clear();
    let w = strip_w(s);
    ui.c.fill_rect(client, ui.t.tone(Color::rgb(0x31363a)));
    let nav = Rect::new(client.x, client.y, NAV_W, client.h);
    let main = Rect::new(client.right() - w - 1.0, client.y, w - 1.0, client.h - 14.0);
    let area = Rect::span(nav.right() + GUTTER, main.x - 4.0, client.y, client.bottom());
    ui.hit(area, Action::MixerArea, "Console");

    let list = strips(s);
    let total = (list.len() + 1) as f32 * w;
    let over = Rect::span(nav.right() + 2.0, client.right() - 3.0, client.y + 4.0, client.y + 38.0);
    overview(ui, s, over, &list, area.w / total.max(area.w), s.mixer_scroll / total.max(area.w));

    let body = Rect::span(area.x, area.right(), over.bottom() + 4.0, main.bottom());
    let plan = Plan::new(s.lune.rows, body.h);
    ui.c.push_clip(body);
    for (i, &k) in list.iter().enumerate() {
        let c = Rect::new(body.x + i as f32 * w - s.mixer_scroll, body.y, w - 1.0, body.h);
        if c.right() > body.x && c.x < body.right() {
            strip(ui, s, k, c, &plan);
        }
    }
    let add = Rect::new(body.x + list.len() as f32 * w - s.mixer_scroll + 10.0, body.bottom() - 42.0, 44.0, 30.0);
    if spill.is_none() && add.x < body.right() {
        plate(ui, add, "NEW", None, Action::Mix(MHit::Add), "One more track");
    }
    ui.c.pop_clip();

    // After the strips: these take the clicks of a strip half under them.
    navigator(ui, s, nav);
    let g = Rect::span(nav.right(), area.x, body.y, body.bottom());
    ui.c.fill_rect(g, ui.t.tone(STRIP));
    ui.hit(g, Action::Swallow, "");
    let mut y = g.y + 3.0;
    for row in Row::ALL {
        let h = plan.row_h(row);
        if h > 0.0 {
            let b = Rect::new(g.x, y, g.w, HEAD_H);
            ui.c.fill_rect_gradient(b, ui.t.tone(HEAD).shade(0.02), ui.t.tone(HEAD).shade(-0.02), 0.0);
            let hov = ui.hit(b, Action::Lune(LHit::Row(row)), "Fold this row of the console");
            chevron(ui, b.cx(), b.cy(), 4.5, false, if hov { YELLOW } else { WHITE });
            y += h;
        }
    }
    ui.c.fill_rect(Rect::new(g.right() - 1.0, g.y, 1.0, g.h), ui.t.tone(Color::rgb(0x24282b)));
    ui.c.fill_rect(Rect::new(g.x, g.bottom() - NAME_H, g.w - 1.0, NAME_H), WHITE);
    strip(ui, s, 0, Rect::new(main.x, body.y, main.w, body.h), &plan);
    let bar = Rect::span(area.x, area.right(), client.bottom() - 12.0, client.bottom() - 2.0);
    super::scrollbar(ui, bar, false, s.mixer_scroll, area.w, total, crate::app::Scroll::MixerX);
    super::resize_zones(ui, s, Win::Mixer, outer);
}

/// Every strip's level in little, `seen` of them framed from `from` on (both along the whole).
fn overview(ui: &mut Ui, s: &State, r: Rect, list: &[u16], seen: f32, from: f32) {
    ui.c.fill_rrect(r.outset(1.0), 3.0, ui.t.tone(Color::rgb(0x6f767a)).with_alpha(110));
    ui.c.fill_rrect(r, 2.0, BLACK);
    let i = r.inset(2.0);
    ui.c.fill_rect(i, ui.t.tone(Color::rgb(0x131415)));
    let view = Rect::new(i.x + i.w * from, i.y, i.w * seen, i.h);
    ui.c.fill_rect(view, ui.t.tone(Color::rgb(0x242728)));
    ui.c.stroke_rrect(view, 0.5, 1.0, ui.t.tone(Color::rgb(0x55595c)));
    ui.live(Live::Meter, r);
    let cell = i.w / (list.len() + 1).max(18) as f32;
    for (k, &n) in list.iter().chain(&[0]).enumerate() {
        let b = Rect::new(i.x + cell * (k as f32 + 0.5) - 6.0_f32.min(cell * 0.4), i.y + 2.0, 12.0_f32.min(cell * 0.8), i.h - 5.0);
        ui.c.fill_rect(b, Color::rgb(0x1d2112));
        for (c, db) in s.mixer.meters.get(usize::from(n)).into_iter().flat_map(|m| m.db.into_iter().enumerate()) {
            let v = level_at(db) * b.h;
            if db > meters::SILENT && v > 0.5 {
                ui.c.fill_rect(Rect::new(b.x + b.w / 2.0 * c as f32, b.bottom() - v, b.w / 2.0 - 0.5, v), GREEN);
            }
        }
        ui.c.fill_rect(Rect::new(b.x, b.bottom() + 1.0, b.w, 2.0), tint(s, n));
        let hit = Rect::new(i.x + cell * k as f32, r.y, cell, r.h);
        ui.hit(hit, Action::Lune(LHit::Goto(n)), mx::name(&s.session, n));
    }
}

/// The rows' switches, and the console's keys.
fn navigator(ui: &mut Ui, s: &State, r: Rect) {
    ui.c.fill_rect(r, ui.t.tone(METAL));
    ui.c.fill_rect(Rect::new(r.right() - 1.0, r.y, 1.0, r.h), BLACK);
    ui.hit(r, Action::Swallow, "");
    let p = Rect::new(r.x + 4.0, r.y + 5.0, r.w - 9.0, 25.0 * Row::ALL.len() as f32 + 96.0);
    screen(ui, p, 4.0);
    let mut y = p.y + 6.0;
    // Two lines hold what shows of the rows over the fader.
    let shown = |row: &Row| s.lune.rows[*row as usize] && *row != Row::Fader;
    if let (Some(a), Some(z)) = (Row::ALL.iter().position(shown), Row::ALL.iter().rposition(shown)) {
        for y in [y + 25.0 * a as f32, y + 25.0 * (z + 1) as f32 - 1.0] {
            ui.c.fill_rect(Rect::new(p.x + 5.0, y, p.w - 10.0, 1.0), YELLOW);
        }
    }
    for row in Row::ALL {
        if row == Row::Fader {
            y += 4.0;
        }
        let b = Rect::new(p.x + 2.0, y, p.w - 4.0, 25.0);
        let on = s.lune.rows[row as usize];
        let hov = ui.hit(b, Action::Lune(LHit::Row(row)), "Show or fold this row of the console (Ctrl: only this one)");
        ui.c.fill_circle(b.right() - 9.0, b.cy(), 5.0, BLACK);
        ui.c.fill_circle(b.right() - 9.0, b.cy(), 4.0, if on { YELLOW } else { ui.t.tone(Color::rgb(0x4a4d4f)) });
        mid(ui, bold(12), b.x + 5.0, b.cy(), b.w - 22.0, if on { YELLOW } else if hov { WHITE } else { LABEL }, row.name());
        y += 25.0;
    }
    let half = (p.w - 14.0) / 2.0;
    for (i, (l, open)) in [("OPEN", true), ("CLOSE", false)].into_iter().enumerate() {
        let b = Rect::new(p.x + 5.0 + (half + 4.0) * i as f32, y + 4.0, half, 34.0);
        let hov = ui.hit(b, Action::Lune(LHit::Rows(open)), if open { "Open every row" } else { "Fold every row over the fader" });
        ui.c.fill_rrect(b, 2.0, ui.t.tone(Color::rgb(0x35393b)));
        ui.c.fill_rrect(b.inset(1.0), 1.0, ui.t.tone(Color::rgb(if hov { 0x33383a } else { 0x202324 })));
        center(ui, bold(10), Rect::new(b.x, b.y + 4.0, b.w, 10.0), GLYPH, l);
        chevron(ui, b.cx(), b.y + 23.0, 4.5, !open, GLYPH);
    }
    y += 38.0;
    for (i, (l, small)) in [("LARGE", false), ("SMALL", true)].into_iter().enumerate() {
        let b = Rect::new(p.x + 5.0 + (half + 4.0) * i as f32, y + 4.0, half, 34.0);
        let on = s.lune.small == small;
        let hov = ui.hit(b, if on { Action::Swallow } else { Action::Lune(LHit::Small) }, "The strips' width");
        ui.c.fill_rrect(b, 2.0, ui.t.tone(Color::rgb(0x35393b)));
        ui.c.fill_rrect(b.inset(1.0), 1.0, ui.t.tone(Color::rgb(if hov && !on { 0x33383a } else { 0x202324 })));
        let c = if on { YELLOW } else { GLYPH };
        center(ui, bold(10), Rect::new(b.x, b.y + 4.0, b.w, 10.0), c, l);
        let q = if small { 7.0 } else { 12.0 };
        ui.c.fill_rect(Rect::new(b.cx() - q / 2.0, b.y + 18.0, q, 10.0), c);
    }

    let mut y = p.bottom() + 8.0;
    let title = |ui: &mut Ui, y: f32, l: &str| center(ui, Font::new(13), Rect::new(r.x, y, r.w - 1.0, 16.0), GLYPH, l);
    let key = |y: f32| Rect::new(r.x + 9.0, y, r.w - 19.0, 30.0);
    if y + 262.0 > r.bottom() {
        return;
    }
    title(ui, y, "MODIFIERS");
    y += 20.0;
    let took = s.lune.took.is_some();
    for (l, m, hint) in [
        ("POWER", Modifier::Power, "Lit: a click on an insert turns it on or off"),
        ("REMOVE", Modifier::Remove, "Lit: a click on an insert removes it"),
        (if took { "PASTE" } else { "COPY" }, Modifier::Copy, "Lit: a click on an insert copies it, a click on another place pastes it there"),
    ] {
        let on = s.lune.modifier == Some(m);
        let k = key(y);
        plate(ui, k, "", on.then_some(if m == Modifier::Copy && !took { GREEN } else if m == Modifier::Power { YELLOW } else { RED }), Action::Lune(LHit::Modify(m)), hint);
        let (cx, cy) = (k.x + 13.0, k.cy());
        match m {
            Modifier::Power => {
                power(ui, cx, cy, INK);
            }
            Modifier::Remove => {
                ui.c.fill_circle(cx, cy, 5.5, INK);
                ui.c.fill_rect(Rect::new(cx - 3.0, cy - 0.8, 6.0, 1.6), ui.t.tone(LIGHT));
            }
            Modifier::Copy => {
                ui.c.stroke_rrect(Rect::new(cx - 5.0, cy - 5.5, 7.0, 8.0), 1.0, 1.4, INK);
                ui.c.fill_rrect(Rect::new(cx - 2.0, cy - 2.5, 7.0, 8.0), 1.0, INK);
            }
        }
        center(ui, bold(if m == Modifier::Remove { 11 } else { 12 }), Rect::span(k.x + 18.0, k.right(), k.y, k.bottom()), INK, l);
        y += 35.0;
    }
    title(ui, y, "ASSIGN");
    plate(ui, key(y + 18.0), "CONSOLE", None, Action::Lune(LHit::Opens(List::Console)), "A console on the selected tracks");
    corner(ui, key(y + 18.0).inset(2.0), 5.0, INK);
    y += 55.0;
    title(ui, y, "SHOW");
    plate(ui, key(y + 18.0), "BROWSER", s.show_browser.then_some(YELLOW), Action::ToggleWin(Win::Browser), "The browser: tracks, plug-ins, presets, files");
    plate(ui, key(y + 53.0), "PLUG-INS", None, Action::PickerOpen, "The plug-in picker");
    if let Some(b) = s.lune.spill.filter(|_| y + 118.0 < r.bottom()) {
        plate(ui, key(y + 88.0), "SPILL OFF", Some(YELLOW), Action::Lune(LHit::Spill(b)), "Show every track again (a bus's SPILL shows only what feeds it)");
    }
}

/// Mixer track `n`'s strip in `r`: the rows of `plan`, then its faceplate and its name.
fn strip(ui: &mut Ui, s: &State, n: u16, r: Rect, plan: &Plan) {
    let ses = &s.session;
    let Some(m) = mx::track(ses, n) else { return };
    let selected = s.selected_mixer == n || mx::is_selected(s, n);
    ui.c.fill_rect(r, if m.enabled { ui.t.tone(STRIP) } else { ui.t.tone(STRIP).shade(-0.06) });
    ui.hit(r, Action::Mix(MHit::Strip(n)), mx::name(ses, n));
    let color = tint(s, n);
    let color = if m.enabled { color } else { color.mix(ui.t.tone(STRIP), 0.55) };
    ui.c.fill_rect(Rect::new(r.x, r.y, r.w, 3.0), color);
    let wide = r.w > 80.0;
    let mut y = r.y + 3.0;
    for row in Row::ALL {
        let h = plan.row_h(row);
        if h == 0.0 {
            continue;
        }
        let head = Rect::new(r.x, y, r.w, HEAD_H);
        ui.c.fill_rect_gradient(head, ui.t.tone(HEAD).shade(0.02), ui.t.tone(HEAD).shade(-0.02), 0.0);
        // The inserts' head turns them all off or on.
        let off = row == Row::Inserts && !m.slots_enabled;
        let hov = row == Row::Inserts && ui.hit(head, Action::Mix(MHit::Fx(n)), super::mixer::fx_hint(!off));
        center(ui, bold(13), head, if off { LABEL } else { WHITE }, row.name());
        if wide && (off || hov) {
            super::mixer::power(ui, head.x + 11.0, head.cy(), 4.0, if off { YELLOW } else { WHITE });
        }
        let b = Rect::new(r.x + 6.0, y + HEAD_H + 4.0, r.w - 12.0, h - HEAD_H - 8.0);
        match row {
            Row::Inputs => {
                let (label, any) = mx::input_label(ses, n);
                let on = m.audio_in >= 0;
                tile(ui, b, if on { &label } else { "NONE" }, if on { WHITE } else { LABEL }, on.then_some(ORANGE), Action::Lune(LHit::On(n, MHit::Input)), if any { "This track's audio input" } else { "The audio device has no input open" });
            }
            Row::Utility => {
                let w = (b.w - 6.0) / 2.0;
                plate(ui, Rect::new(b.x, b.y, w, 21.0), "\u{d8}", m.polarity.then_some(YELLOW), Action::Mix(MHit::Polarity(n)), "Reverse the polarity");
                plate(ui, Rect::new(b.x + w + 6.0, b.y, w, 21.0), "L/R", m.swap.then_some(YELLOW), Action::Mix(MHit::Swap(n)), "Swap left and right");
            }
            Row::Tape => analog(ui, s, n, b, false),
            // A bus and the master sum through a console, over their equaliser.
            Row::Console if n == 0 || mx::receives(ses, n) => {
                eq(ui, s, n, Rect::span(b.x, b.right(), b.y + 24.0, b.bottom()));
                analog(ui, s, n, b, true);
            }
            Row::Console => eq(ui, s, n, b),
            Row::Cues => cues(ui, s, n, b),
            Row::Inserts => inserts(ui, s, n, b, plan.slots, wide),
            Row::Sends => sends(ui, s, n, b, plan.sends),
            Row::Output => {
                let out = output(s, n);
                let label = out.map_or_else(|| if n == 0 || m.lune.cue { mx::output_label(ses, n) } else { "NONE".into() }, |d| if d == 0 { "MAIN".into() } else { mx::name(ses, d) });
                let act = if n == 0 { LHit::On(0, MHit::Output) } else { LHit::OutTo(n) };
                let under = out.map_or(if n == 0 { ui.t.tone(Color::rgb(0x8d9396)) } else { RED }, |d| tint(s, d));
                tile(ui, b, &label, WHITE, Some(under), Action::Lune(act), "Where this track goes (right-click: the audio device's output)");
            }
            Row::Fader => {}
        }
        y += h;
    }
    ui.c.fill_rect(Rect::new(r.right() - 1.0, r.y, 1.0, y - r.y), ui.t.tone(Color::rgb(0x31363a)));

    let name = Rect::new(r.x, r.bottom() - NAME_H, r.w, NAME_H);
    if plan.rows[Row::Fader as usize] {
        faceplate(ui, s, n, m, Rect::span(r.x, r.right(), y, name.y), selected, wide);
    }
    // The name: on the track's colour, or white on black over a line of it when the track is selected.
    ui.c.fill_rect(name, BLACK);
    let (tag, line) = (Rect::new(name.x, name.y + 1.0, name.w, NAME_H - 8.0), Rect::new(name.x, name.bottom() - 6.0, name.w, 6.0));
    if selected {
        ui.c.fill_rect(tag, color);
        ui.c.fill_rect(tag.inset(1.0), ui.t.tone(Color::rgb(0x1a2025)));
    } else {
        ui.c.fill_rect(tag, color);
    }
    ui.c.fill_rect(line, color);
    let text = mx::name(ses, n);
    let ink = if selected { WHITE } else { ink_on(color) };
    // Its group's letter, at the left of the name.
    let mut tag = tag;
    if let Some(g) = crate::lune_tracks::letter(m.lune.group) {
        mid(ui, bold(11), tag.x + 4.0, tag.cy(), 10.0, ink, &g.to_string());
        tag = Rect::span(tag.x + 12.0, tag.right(), tag.y, tag.bottom());
    }
    let f = [14, 13, 12, 11].map(bold).into_iter().find(|&f| ui.c.text_width(f, &text) <= tag.w - 6.0).unwrap_or(bold(10));
    center(ui, f, tag.inset(2.0), ink, &text);
}

const AUTO_HINT: &str = "Automation clips are read (click: create one for this volume, type a value, reset)";

/// The light faceplate: automation, pan and width, record, listen, solo, mute, then the fader and the level.
fn faceplate(ui: &mut Ui, s: &State, n: u16, m: &os_model::MixerTrack, r: Rect, selected: bool, wide: bool) {
    let ses = &s.session;
    ui.c.fill_rect(r, BLACK);
    let p = Rect::new(r.x, r.y + 1.0, r.w - 1.0, r.h - 2.0);
    ui.c.fill_rrect(p, 1.5, if selected { Color::rgb(0x9fe0dc) } else { ui.t.tone(Color::rgb(0xd2d4d5)) });
    ui.c.fill_rect_gradient(p.inset(1.0), ui.t.tone(Color::rgb(0xb7b8b8)), ui.t.tone(Color::rgb(0x7b7c7c)), 1.0);

    let b = Rect::new(p.x + 6.0, p.y + 7.0, p.w - 12.0, 24.0);
    screen(ui, b, 3.0);
    let bus = n != 0 && mx::receives(ses, n);
    let half = if bus { Rect::new(b.x, b.y, b.w / 2.0, b.h) } else { b };
    let f = bold(if bus { 11 } else { 13 });
    let hov = ui.hit(half, Action::Lune(LHit::Auto(n)), AUTO_HINT);
    center(ui, f, half, if hov { WHITE } else { READ }, "READ");
    if bus {
        let half = Rect::new(b.cx(), b.y, b.w / 2.0, b.h);
        ui.c.fill_rect(Rect::new(half.x, b.y + 5.0, 1.0, b.h - 10.0), ui.t.tone(Color::rgb(0x4b4e50)));
        let on = s.lune.spill == Some(n);
        let hov = ui.hit(half, Action::Lune(LHit::Spill(n)), "Spill: show only this bus and what feeds it");
        center(ui, f, half, if on { YELLOW } else if hov { WHITE } else { GLYPH }, "SPILL");
    } else {
        corner(ui, b.inset(1.5), 6.0, GLYPH);
    }

    let (kx, ky) = (p.w * if wide { 0.27 } else { 0.26 }, p.y + 55.0);
    // A narrow strip has no room for the letters.
    let letters = if wide { [("L", "R"), ("M", "W")] } else { [("", ""); 2] };
    pan_knob(ui, p.x + kx, ky, KnobId::MixPan(n), s, letters[0]);
    pan_knob(ui, p.right() - kx, ky, KnobId::MixSep(n), s, letters[1]);

    let solo = s.mixer.solo.is_some() && s.lune.solos.0.contains(&m.id.0);
    let kw = if wide { 32.0 } else { 27.0 };
    for (i, (l, on, a, hint)) in [
        ("\u{25cf}", m.armed.then_some(RED), Action::Mix(MHit::Arm(n)), ARM_HINT),
        ("I", listening(m), Action::Lune(LHit::Listen(n)), LISTEN_HINT),
        ("S", solo.then_some(YELLOW), Action::Lune(LHit::Solo(n)), "Solo (right-click: with what feeds it)"),
        ("M", (!m.enabled).then_some(RED), Action::Mix(MHit::Led(n)), "Mute"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = p.x + kx + (p.w - 2.0 * kx) * (i % 2) as f32 - kw / 2.0;
        plate(ui, Rect::new(x, p.y + 84.0 + 25.0 * (i / 2) as f32, kw, 19.0), l, on, a, hint);
    }

    // The level's black panel, its scale beside the bars, the polarity and the fader's value at its foot.
    let low = Rect::span(p.x, p.right(), p.y + 136.0, p.bottom() - 9.0);
    let mw = if wide { 35.0 } else { 25.0 };
    let q = Rect::new(low.right() - mw - 7.0, low.y, mw, low.h);
    screen(ui, q, 3.0);
    let v = db_text(mx::volume(ses, n));
    let v = v.trim_end_matches(" dB").trim_end_matches("dB");
    center(ui, bold(if wide { 12 } else { 10 }), Rect::new(q.x, q.bottom() - 17.0, q.w, 12.0), ui.t.tone(Color::rgb(0xd5d9db)), v);
    let bars = Rect::new(q.x + 5.0, q.y + 6.0, if wide { 9.0 } else { 15.0 }, (q.h - 46.0).max(4.0));
    track_meter(ui, bars, s, n);
    let b = Rect::new(q.cx() - 8.0, q.bottom() - 34.0, 16.0, 14.0);
    let hov = ui.hit(b, Action::Mix(MHit::Polarity(n)), "Reverse the polarity");
    ui.c.fill_rrect(b, 1.5, ui.t.tone(Color::rgb(0x33383a)));
    center(ui, bold(12), b, if m.polarity { YELLOW } else if hov { WHITE } else { LABEL }, "\u{d8}");
    if wide {
        for (y, l) in meter_marks(bars, 11.0) {
            ui.c.fill_rect(Rect::new(bars.right() + 1.5, y, 2.5, 1.0), LABEL);
            ends(ui, Font::new(10), q.right() - 3.0, y, LABEL, &l);
        }
    }
    let lane = Rect::span(p.x + if wide { 11.0 } else { 7.0 }, p.x + if wide { 37.0 } else { 33.0 }, low.y + 2.0, low.bottom() - 6.0);
    // From the fader's foot to its value.
    let foot = q.bottom() - 11.0;
    ui.c.fill_rect(Rect::span(lane.cx(), lane.cx() + 1.0, lane.bottom() - 15.0, foot), INK);
    ui.c.fill_rect(Rect::span(lane.cx(), q.x - 3.0, foot, foot + 1.0), INK);
    fader(ui, lane, s, n, wide.then_some(q.x - 4.0));
}

/// A black tile with a line of colour under its text, cut at its sides.
fn tile(ui: &mut Ui, r: Rect, text: &str, ink: Color, under: Option<Color>, action: Action, hint: &str) {
    let hov = ui.hit(r, action, hint.to_string());
    ui.c.fill_rrect(r, 3.0, BLACK);
    ui.c.fill_rect_gradient(r.inset(2.0), ui.t.tone(Color::rgb(if hov { 0x34383a } else { 0x272a2b })), ui.t.tone(Color::rgb(0x1a1c1d)), 1.0);
    if let Some(c) = under {
        ui.c.fill_rect(Rect::new(r.x + 3.0, r.bottom() - 5.0, r.w - 6.0, 2.0), c);
    }
    let up = if under.is_some() { 2.0 } else { 0.0 };
    center(ui, bold(12), Rect::new(r.x + 4.0, r.y - up / 2.0, r.w - 8.0, r.h - up), ink, text);
}

/// The track a strip's OUTPUT names: the master when it goes there, else the first it goes to.
fn output(s: &State, n: u16) -> Option<u16> {
    let routes = &mx::track(&s.session, n)?.routes;
    if routes.contains(&0) { Some(0) } else { routes.first().copied() }
}

/// An empty place with its "+".
fn empty(ui: &mut Ui, r: Rect, hov: bool) {
    ui.c.fill_rrect(r, 2.0, ui.t.tone(Color::rgb(if hov { 0x454849 } else { 0x343637 })));
    ui.c.fill_rrect(r.inset(1.0), 1.0, ui.t.tone(Color::rgb(if hov { 0x3c3f40 } else { 0x2b2d2e })));
    center(ui, Font::new(16), r, if hov { WHITE } else { ui.t.tone(Color::rgb(0x707577)) }, "+");
}

fn inserts(ui: &mut Ui, s: &State, n: u16, b: Rect, seen: usize, wide: bool) {
    let ses = &s.session;
    let Some(m) = mx::track(ses, n) else { return };
    let rows = m.slot_rows().max(seen);
    let top = s.mixer.slot_scroll.min(rows - seen);
    screen(ui, b, 3.0);
    for k in top..top + seen {
        let r = Rect::new(b.x + 3.0, b.y + 2.0 + SLOT_H * (k - top) as f32, b.w - 6.0, SLOT_H - 2.0);
        let slot = k as u8;
        let name = mx::slot_name(ses, n, slot);
        let hint = if name.is_some() { "Open the effect (right-click: its menu, wheel: more slots)" } else { "Add an effect" };
        let hov = ui.hit(r, Action::Lune(LHit::On(n, MHit::SlotName(slot))), hint);
        let Some(name) = name else {
            empty(ui, r, hov);
            continue;
        };
        let on = m.slot_on.get(k).copied().unwrap_or(true) && m.slots_enabled && k >= m.lune.done().1;
        let own = mx::slot_color(ses, n, slot).map(super::rgb).unwrap_or(ui.t.tone(Color::rgb(0x6c6d6f)));
        let face = if on { own } else { ui.t.tone(Color::rgb(0x3b3d3f)) };
        let face = if hov { face.shade(0.06) } else { face };
        ui.c.fill_rrect(r, 2.0, face.shade(0.12));
        ui.c.fill_rect_gradient(r.inset(1.0), face, face.shade(-0.06), 1.0);
        let led = Rect::new(r.x, r.y, 12.0, r.h);
        ui.hit(led, Action::Lune(LHit::On(n, MHit::SlotLed(slot))), "Effect on / off");
        ui.c.fill_circle(led.cx(), led.cy(), 2.6, BLACK);
        ui.c.fill_circle(led.cx(), led.cy(), 1.9, if on { Color::rgb(0x7dff3a) } else { Color::rgb(0x2a4a1a) });
        let room = if wide { 16.0 } else { 0.0 };
        lang::raw(|| mid(ui, bold(12), r.x + 12.0, r.cy(), r.w - 13.0 - room, if on { ink_on(face) } else { LABEL }, &name));
        if wide {
            knob(ui, r.right() - 9.0, r.cy(), 6.5, KnobId::SlotMix(n, slot), s, false);
        }
    }
}

/// What a track sends to the headphones' mixes: the first one's level, their menu when there are more or none.
fn cues(ui: &mut Ui, s: &State, n: u16, b: Rect) {
    let ses = &s.session;
    let all: Vec<u16> = ses.project.mixer.iter().filter(|m| m.lune.cue).map(|m| m.index).collect();
    screen(ui, b, 3.0);
    let r = Rect::new(b.x + 3.0, b.y + 2.0, b.w - 6.0, SLOT_H - 2.0);
    let Some(&d) = all.iter().find(|&&d| d != n && mx::send(ses, n, d).is_some()) else {
        let hov = ui.hit(r, Action::Lune(LHit::Opens(List::Cues)), "The headphones' own mixes");
        return empty(ui, r, hov);
    };
    let hov = ui.hit(r, Action::Lune(LHit::Opens(List::Cues)), "The headphones' own mixes");
    ui.c.fill_rrect(r, 2.0, ui.t.tone(Color::rgb(if hov { 0x565b5e } else { 0x3f4447 })));
    mid(ui, bold(12), r.x + 4.0, r.cy(), r.w - 23.0, WHITE, &mx::name(ses, d));
    knob(ui, r.right() - 9.0, r.cy(), 7.5, KnobId::Send(n, d), s, false);
}

fn sends(ui: &mut Ui, s: &State, n: u16, b: Rect, seen: usize) {
    let ses = &s.session;
    let out = output(s, n);
    let to: Vec<u16> = mx::track(ses, n).map(|m| m.routes.iter().copied().filter(|&d| Some(d) != out && !mx::track(ses, d).is_some_and(|m| m.lune.cue)).collect()).unwrap_or_default();
    screen(ui, b, 3.0);
    // The last place says how many don't fit.
    let more = to.len().saturating_sub(seen);
    for k in 0..seen {
        let r = Rect::new(b.x + 3.0, b.y + 2.0 + SLOT_H * k as f32, b.w - 6.0, SLOT_H - 2.0);
        match to.get(k) {
            Some(&d) if more == 0 || k + 1 < seen => {
                let hov = ui.hit(r, Action::Lune(LHit::Send(n, d)), "Send (click: where it goes)");
                ui.c.fill_rrect(r, 2.0, ui.t.tone(Color::rgb(if hov { 0x565b5e } else { 0x3f4447 })));
                ui.c.fill_rect(Rect::new(r.x + 1.0, r.bottom() - 3.0, r.w - 20.0, 2.0), tint(s, d));
                mid(ui, bold(12), r.x + 4.0, r.cy() - 1.0, r.w - 23.0, WHITE, &mx::name(ses, d));
                knob(ui, r.right() - 9.0, r.cy(), 7.5, KnobId::Send(n, d), s, false);
            }
            Some(_) => tile(ui, r, &format!("+{}", more + 1), WHITE, None, Action::Lune(LHit::SendTo(n)), "More sends: open the Studio interface to see them all"),
            None => {
                let hov = ui.hit(r, Action::Lune(LHit::SendTo(n)), "One more send");
                empty(ui, r, hov);
            }
        }
    }
}

/// A track's console (`sum`, on the master and the tracks others go to) or tape machine: its name, and its drive.
fn analog(ui: &mut Ui, s: &State, n: u16, b: Rect, sum: bool) {
    let Some(m) = mx::track(&s.session, n) else { return };
    if sum && n != 0 && !mx::receives(&s.session, n) {
        return;
    }
    let r = Rect::new(b.x, b.y, b.w, 22.0);
    let act = Action::Lune(LHit::Analog(n, sum));
    let kind = if sum { m.lune.sum } else { m.lune.tape };
    let hint = if sum { "The console this bus sums through (click: choose it)" } else { "The tape this track runs on (click: choose it)" };
    let Some(name) = usize::from(kind).checked_sub(1).and_then(|k| crate::lune::analog_names(sum).get(k)) else {
        let hov = ui.hit(r, act, hint);
        empty(ui, r, hov);
        return;
    };
    let part = if sum { os_engine::engine::BYPASS_SUM } else { os_engine::engine::BYPASS_TAPE };
    let off = s.lune.bypass & part != 0;
    let hov = ui.hit(r, act, hint);
    ui.c.fill_rrect(r, 2.0, Color::rgb(if off { 0x55585a } else { 0xb98a2c }));
    let (top, foot) = if off { (0x35393b, 0x2d3133) } else { (0x5a4a22, 0x6f5a28) };
    ui.c.fill_rect_gradient(r.inset(1.0), Color::rgb(top).shade(if hov { 0.05 } else { 0.0 }), Color::rgb(foot), 1.0);
    mid(ui, bold(12), r.x + 5.0, r.cy(), r.w - 25.0, if off { LABEL } else { YELLOW }, name);
    knob(ui, r.right() - 10.0, r.cy(), 7.5, KnobId::Drive(n, sum), s, false);
}

/// The equaliser's curve; on the current track its bands drag.
fn eq(ui: &mut Ui, s: &State, n: u16, r: Rect) {
    let Some(m) = mx::track(&s.session, n) else { return };
    screen(ui, r, 3.0);
    if s.selected_mixer == n {
        let hint = if r.contains(ui.mouse.0, ui.mouse.1) { mx::eq_graph_hint(s, r, ui.mouse.0) } else { String::new() };
        ui.hit(r, Action::Mix(MHit::EqGraph), hint);
    } else {
        ui.hit(r, Action::Mix(MHit::Strip(n)), "Equaliser (click, then drag its bands)");
    }
    let i = r.inset(2.0);
    for k in 1..4 {
        ui.c.fill_rect(Rect::new(i.x + i.w * k as f32 / 4.0, i.y, 1.0, i.h), ui.t.tone(Color::rgb(0x2d3132)));
    }
    ui.c.fill_rect(Rect::new(i.x, r.cy(), i.w, 1.0), ui.t.tone(Color::rgb(0x43484a)));
    if ui.c.visible(r) {
        ui.c.push_clip(i);
        let flat = m.eq.iter().all(|b| b[0] == 0);
        ui.c.polyline(&super::mixer::eq_points(m.eq, r), 1.6, if flat { ui.t.tone(Color::rgb(0x6d7476)) } else { YELLOW });
        ui.c.pop_clip();
    }
}

/// The menu of a send: its track and its removal.
pub fn send_items(s: &State, dst: u16) -> Vec<crate::playlist::PItem> {
    use crate::playlist::{Cmd, PItem};
    vec![
        PItem::head(format!("Send to {}", mx::name(&s.session, dst))),
        PItem::new("Sidechain only (no sound)", Cmd::Mixer(MCmd::Route { dst, only: false, side: true })),
        PItem::new("Remove this send", Cmd::Mixer(MCmd::UnrouteTo(dst))),
    ]
}

// ------------------------------------------------------------------------------------------------ the timeline

/// The timeline's rows over its tracks, as `views::playlist` lays them out.
pub struct Rulers {
    pub loops: Rect,
    pub bars: Rect,
    pub tempo: Rect,
    pub markers: Option<Rect>,
    pub tracks: Rect,
}

/// The width of the column of menus left of the rulers' names.
const DOTS_W: f32 = 28.0;

/// The rulers' names, left of them, with the grid's, the snap's and the view's switches.
pub fn rulers_head(ui: &mut Ui, s: &State, x: f32, w: f32, l: &Rulers) {
    lang::raw(|| rulers_names(ui, s, x, w, l));
}

fn rulers_names(ui: &mut Ui, s: &State, x: f32, w: f32, l: &Rulers) {
    let at = |r: Rect| Rect::new(x + DOTS_W, r.y, w - DOTS_W, r.h);
    let all = Rect::span(x, x + w, l.loops.y, l.tracks.bottom());
    ui.c.fill_rect(all, BLACK);
    ui.hit(all, Action::Swallow, "");
    let row = |ui: &mut Ui, r: Rect, name: &str| {
        let r = at(r);
        ui.c.fill_rect(Rect::new(r.x, r.y, r.w - 1.0, r.h - 1.0), ui.t.tone(METAL));
        mid(ui, bold(13), r.x + 6.0, r.cy(), r.w - 10.0, ui.t.tone(Color::rgb(0xd9dddf)), name);
    };
    let dots = Rect::span(x, x + DOTS_W - 1.0, l.loops.y, l.tracks.y - 1.0);
    ui.c.fill_rect(dots, ui.t.tone(METAL));
    let b = Rect::new(dots.x + 2.0, dots.cy() - 16.0, dots.w - 4.0, 32.0);
    let hov = ui.hit(b, Action::PlOptions, "Arranger options");
    for k in [-1.0, 0.0, 1.0] {
        ui.c.fill_circle(b.cx(), b.cy() + 7.0 * k, 2.6, if hov { YELLOW } else { WHITE });
    }

    row(ui, l.loops, "LOOP");
    ui.hit(at(l.loops), Action::Lune(LHit::Loop), "Loop on / off (drag it on the LOOP ruler)");
    if s.playlist.range.is_some() {
        ends(ui, bold(12), at(l.loops).right() - 8.0, l.loops.cy(), YELLOW, "ON");
    }
    row(ui, l.bars, "BAR | BEAT");
    let bar = at(l.bars);
    let snap = s.global_snap.now != crate::playlist::Snap::None;
    let on = |on: bool, hov: bool| if on { YELLOW } else if hov { WHITE } else { GLYPH };
    let mut x1 = bar.right() - 4.0;
    let mut cell = |w: f32| {
        x1 -= w;
        Rect::new(x1, bar.y + 3.0, w - 1.0, bar.h - 7.0)
    };
    let face = |ui: &mut Ui, b: Rect| ui.c.fill_rect_gradient(b, ui.t.tone(Color::rgb(0x33393d)), ui.t.tone(Color::rgb(0x2b3135)), 1.0);
    let b = cell(33.0);
    face(ui, b);
    let hov = ui.hit(b, Action::AutoScroll, "Auto scrolling: the view follows the playhead");
    let c = on(crate::autoscroll::on(), hov);
    ui.c.fill_rect(Rect::new(b.cx() - 8.0, b.cy() - 7.0, 2.0, 14.0), c);
    ui.c.fill_rect(Rect::new(b.cx() - 5.0, b.cy() - 1.5, 7.0, 3.0), c);
    ui.c.fill_polygon(&[(b.cx() + 1.0, b.cy() - 5.5), (b.cx() + 8.0, b.cy()), (b.cx() + 1.0, b.cy() + 5.5)], c);
    let b = cell(33.0);
    face(ui, b);
    let hov = ui.hit(b, Action::EnableGroups, "Grouped clips move together");
    icons::draw(ui.c, Icon::Link, Rect::new(b.cx() - 9.0, b.cy() - 9.0, 18.0, 18.0), on(crate::enable_groups::on(), hov));
    let b = cell(40.0);
    face(ui, b);
    let hov = ui.hit(b, Action::Lune(LHit::Snap), "Snap to grid (right-click: relative, a moved clip keeps its distance to the grid)");
    center(ui, bold(12), b, on(snap, hov), if s.lune.relative { "REL" } else { "SNAP" });
    let b = cell(46.0);
    face(ui, b);
    let hov = ui.hit(b, Action::PlSnap, "The arranger's grid: what clips snap to");
    center(ui, Font::new(11), Rect::new(b.x, b.y + 1.0, b.w, 11.0), if hov { WHITE } else { GLYPH }, "GRID");
    center(ui, bold(11), Rect::new(b.x + 1.0, b.y + 12.0, b.w - 9.0, 11.0), WHITE, s.playlist.snap.label());
    corner(ui, b, 5.0, GLYPH);

    row(ui, l.tempo, "TEMPO");
    chevron(ui, at(l.tempo).right() - 10.0, l.tempo.cy(), 4.5, true, GLYPH);
    ui.hit(at(l.tempo), Action::Tempo, "Tempo (drag up/down)");
    if let Some(m) = l.markers {
        row(ui, m, "MARKERS");
        chevron(ui, at(m).right() - 10.0, m.cy(), 4.5, true, GLYPH);
    }

    // TRACKS: lighter metal, with the tracks' heights at the left, the leveler and the takes at the right.
    let t = Rect::new(x, l.tracks.y, w - 1.0, l.tracks.h - 1.0);
    ui.c.fill_rect_gradient(t, ui.t.tone(Color::rgb(0x6a7276)), ui.t.tone(Color::rgb(0x626a6e)), 0.0);
    mid(ui, bold(13), x + DOTS_W + 6.0, t.cy(), 80.0, WHITE, "TRACKS");
    let b = Rect::new(x + 1.0, t.y, DOTS_W - 2.0, t.h);
    let hov = ui.hit(b, Action::Lune(LHit::Opens(List::Heights)), "The tracks' heights");
    for k in 0..3 {
        ui.c.fill_rect(Rect::new(b.x + 7.0, b.cy() - 7.0 + 4.0 * k as f32, 10.0, if k == 2 { 6.0 } else { 3.0 }), if hov { YELLOW } else { WHITE });
    }
    corner(ui, b, 4.0, WHITE);
    let b = Rect::new(t.right() - 30.0, t.y + 1.0, 26.0, t.h - 2.0);
    let hov = ui.hit(b, Action::PlTakes, crate::takes_ui::HINT);
    let c = on(s.playlist.takes, hov).mix(WHITE, if s.playlist.takes { 0.0 } else { 0.7 });
    let i = Rect::new(b.cx() - 8.0, b.cy() - 6.0, 16.0, 12.0);
    ui.c.stroke_rrect(i, 1.0, 1.6, c);
    ui.c.fill_rect(Rect::span(i.cx() + 1.0, i.right(), i.y, i.bottom()), c);
    let (label, lit) = crate::leveler_ui::label(s);
    let b = Rect::new(t.right() - 122.0, t.y + 1.0, 88.0, t.h - 2.0);
    let hov = ui.hit(b, Action::PlLeveler, "Leveler: evens out the voices of the tracks you pick, word by word (right-click: hides the curves)");
    ui.c.fill_rrect(b, 2.0, if lit { YELLOW } else { ui.t.tone(Color::rgb(if hov { 0x3a4145 } else { 0x2d3337 })) });
    center(ui, bold(12), b, if lit { BLACK } else { WHITE }, &label);
}

/// What is under the headers and the grid: the zoom keys at the right of the scroll bar.
pub fn timeline_foot(ui: &mut Ui, s: &State, r: Rect, keys: f32) {
    ui.c.fill_rect(r, ui.t.tone(STATUS));
    ui.hit(r, Action::Swallow, "");
    for (i, (l, more, hint)) in [("\u{2212}", false, "Zoom out"), ("+", true, "Zoom in")].into_iter().enumerate() {
        let b = Rect::new(keys + 17.0 * i as f32, r.y + 1.0, 16.0, r.h - 2.0);
        let hov = ui.hit(b, Action::Lune(LHit::Zoom(more)), hint);
        ui.c.fill_rect(b, ui.t.tone(Color::rgb(if hov { 0x4a5054 } else { 0x343a3e })));
        center(ui, bold(14), b, if hov { WHITE } else { GLYPH }, l);
    }
    // Then a frame drawn in the timeline is zoomed on.
    let b = Rect::new(keys + 34.0, r.y + 1.0, 16.0, r.h - 2.0);
    let hov = ui.hit(b, Action::Lune(LHit::ZoomBox), "Marquee zoom: frame what to zoom on (or Alt+drag)");
    ui.c.fill_rect(b, ui.t.tone(Color::rgb(if hov { 0x4a5054 } else { 0x343a3e })));
    icons::draw(ui.c, Icon::Search, Rect::new(b.cx() - 5.5, b.cy() - 5.5, 11.0, 11.0), if s.lune.zooming { YELLOW } else if hov { WHITE } else { GLYPH });
}

/// The sign of what playlist track `row` is.
pub fn sign(s: &State, row: u16) -> Icon {
    match crate::track_links::link(&s.session, row).kind {
        os_model::TrackLink::AUDIO => Icon::Mic,
        os_model::TrackLink::INSTRUMENT => Icon::PianoRoll,
        _ if crate::lune::heard(s, &[row])[0] == Heard::Nowhere => Icon::Note,
        _ => Icon::Wave,
    }
}

/// What playlist track `row` plays through, as this paint found it (`Lune::heard`).
pub fn heard(s: &State, row: u16) -> Heard {
    s.lune.heard.borrow().iter().find(|h| h.0 == row).map_or(Heard::Nowhere, |h| h.1)
}

/// Playlist track `row`'s colour, its clips' too: its own, else its mixer track's, else one by its number.
pub fn row_color(s: &State, row: u16) -> Color {
    let own = crate::playlist::track_info(&s.session, crate::playlist::group_track(&s.session, row).unwrap_or(row)).and_then(|i| i.color).map(lit);
    own.unwrap_or_else(|| match heard(s, row) {
        Heard::On(n) if n != 0 => tint(s, n),
        _ => Color::rgb(TINTS[usize::from(row) % TINTS.len()]),
    })
}

/// The freeze key's sign.
const SNOW: &str = "\u{2744}";

/// A line of a header's dark box: its name in grey, its value in white.
fn line(ui: &mut Ui, b: Rect, label: &str, value: &str, ink: Color) {
    ui.c.fill_rect(b, ui.t.tone(WELL));
    ui.c.fill_rect(Rect::new(b.x, b.bottom() - 1.0, b.w, 1.0), ui.t.tone(Color::rgb(0x20272a)));
    mid(ui, Font::new(12), b.x + 5.0, b.cy(), 32.0, LABEL, label);
    mid(ui, bold(12), b.x + 38.0, b.cy(), b.w - 41.0, ink, value);
}

/// Where the keys start in the header `r`.
pub fn keys_x(r: Rect) -> f32 {
    r.right() - if r.w > 280.0 { 142.0 } else { 128.0 }
}

/// A track's header in the timeline: its colour, its sign and name, the keys, the fader, and what it plays, goes to and
/// does. What doesn't fit its height is left out. `editing`: its name is being typed; `marks`: the px kept after it for
/// the group's and the lock's (`keys_x`).
pub fn head(ui: &mut Ui, s: &State, row: u16, r: Rect, on: bool, editing: bool, marks: f32) {
    lang::raw(|| header(ui, s, row, r, on, editing, marks));
}

fn header(ui: &mut Ui, s: &State, row: u16, r: Rect, on: bool, editing: bool, marks: f32) {
    let heard = heard(s, row);
    let ses = &s.session;
    let own = row_color(s, row);
    let c = if on { own } else { own.mix(ui.t.tone(METAL), 0.6) };
    if s.playlist.track == row {
        ui.c.stroke_rrect(r.inset(0.5), 0.0, 2.0, c);
    }
    ui.c.fill_rect(Rect::new(r.x, r.y, 8.0, r.h), c);
    let link = crate::track_links::link(ses, row);
    let track = match heard {
        Heard::On(n) => mx::track(ses, n).map(|m| (n, m)),
        _ => None,
    };
    let ky = r.y + 5.0;
    let kh = (r.h - 7.0).min(19.0);
    let name = crate::playlist::track_name(ses, row);
    icons::draw(ui.c, sign(s, row), Rect::new(r.x + 13.0, ky + kh / 2.0 - 8.5, 17.0, 17.0), c);
    // The keys' box and the one under it end where the level starts.
    let bx = keys_x(r);
    let bw = r.right() - 20.0 - bx;
    if !editing {
        lang::own(&name, || mid(ui, bold(15), r.x + 35.0, ky + kh / 2.0, bx - r.x - 40.0 - marks, if on { WHITE } else { GLYPH }, &name));
    }
    let solo = s.playlist.solo.is_some() && s.lune.solos.1.contains(&row);
    let mut keys = vec![
        ("S", solo.then_some(YELLOW), Action::Lune(LHit::RowSolo(row)), "Solo this track"),
        ("M", (!on).then_some(RED), Action::PlLed(row), "Mute track (right-click / Ctrl+click: solo; with Alt: the whole group)"),
    ];
    if let Some((n, m)) = track {
        let listen = listening(m);
        keys.insert(0, ("I", listen, Action::Lune(LHit::Listen(n)), LISTEN_HINT));
        keys.push((SNOW, crate::lune_tracks::frozen(s, row).then_some(BLUE), Action::Lune(LHit::Freeze(row)), "Freeze the track, or play it live again (right-click: up to which effect, bounce)"));
        keys.insert(0, ("\u{25cf}", m.armed.then_some(RED), Action::Mix(MHit::Arm(n)), ARM_HINT));
    }
    let kw = bw / 5.0;
    let kx = bx + bw - kw * keys.len() as f32;
    let b = Rect::new(kx, ky, bx + bw - kx, kh);
    ui.c.fill_rrect(b, 2.0, ui.t.tone(WELL));
    for (i, (l, lit, a, hint)) in keys.iter().rev().enumerate() {
        let k = Rect::new(b.right() - kw * (i + 1) as f32, b.y, kw, b.h);
        let hov = ui.hit(k, a.clone(), *hint);
        if let Some(c) = lit {
            ui.c.fill_rrect(k.inset(1.5), 1.5, *c);
        } else {
            ui.c.fill_rect(Rect::new(k.x, k.y + 3.0, 1.0, k.h - 6.0), ui.t.tone(Color::rgb(0x1d2427)));
        }
        if *l == "\u{25cf}" {
            ui.c.fill_circle(k.cx(), k.cy(), 4.2, if lit.is_some() { WHITE } else { Color::rgb(0xa63b42) });
        } else if *l == SNOW {
            icons::draw(ui.c, Icon::Snow, Rect::new(k.cx() - 6.5, k.cy() - 6.5, 13.0, 13.0), if lit.is_some() || hov { WHITE } else { ui.t.tone(Color::rgb(0xc4cacd)) });
        } else {
            center(ui, bold(13), k, lit.map_or(if hov { WHITE } else { ui.t.tone(Color::rgb(0xc4cacd)) }, ink_on), l);
        }
    }

    // Right column: what it plays, what it shows, its automation, its versions; then its mixer track and its effects.
    let fits = |b: Rect| b.bottom() <= r.bottom() - 2.0;
    let mut next = 0;
    let mut right = |ui: &mut Ui, label: &str, value: &str, ink: Color, a: Action, hint: &str| {
        let b = Rect::new(bx, r.y + 28.0 + 19.0 * next as f32, bw, 19.0);
        next += 1;
        if fits(b) {
            ui.hit(b, a, hint.to_string());
            line(ui, b, label, value, ink);
        }
    };
    let inst = link.channel.and_then(|c| ses.project.channel(c)).and_then(|c| c.name.clone().or_else(|| c.plugin.clone()));
    if let (Some(name), Some((n, _))) = (&inst, track) {
        right(ui, "INST", name, WHITE, Action::Lune(LHit::Focus(n)), "Its mixer track: in focus on the left (right-click: in the console)");
    }
    right(ui, "VIEW", s.lune.lane(row).name(), WHITE, Action::Lune(LHit::Opens(List::Lane(row))), "What the timeline shows of this track");
    if let Some((n, _)) = track {
        right(ui, "AUTO", "READ", READ, Action::Lune(LHit::Auto(n)), AUTO_HINT);
    }
    let still = crate::lune_tracks::frozen(s, row);
    right(ui, "VER", &crate::lune_tracks::label(s, row), if still { BLUE } else { WHITE }, Action::Lune(LHit::Version(row)), "Its versions, and its freeze");
    let Some((n, m)) = track else {
        if r.h >= 48.0 && heard == Heard::Several {
            mid(ui, Font::new(12), r.x + 35.0, r.y + 38.0, bx - r.x - 40.0, GLYPH, "Several mixer tracks");
        }
        return;
    };
    track_meter(ui, Rect::new(r.right() - 14.0, r.y + 2.0, 11.0, r.h - 4.0), s, n);

    // Left: the fader, then its value and pan, where it goes and where it comes from.
    let left = Rect::span(r.x + 13.0, bx - 6.0, r.y, r.bottom());
    if r.h >= 48.0 {
        slider(ui, Rect::new(left.x, r.y + 28.0, left.w, 15.0), s, n, c);
    }
    let box_at = |i: usize| Rect::new(left.x, r.y + 46.0 + 20.0 * i as f32, left.w, 20.0);
    let b = box_at(0);
    if fits(b) {
        let pan = m.pan.unwrap_or(0.0);
        let pan = match (pan.abs() * 100.0).round() as i32 {
            0 => "C".to_string(),
            p => format!("{p}{}", if pan < 0.0 { "L" } else { "R" }),
        };
        let v = db_text(mx::volume(ses, n));
        line(ui, b, "VOL", v.trim_end_matches(" dB").trim_end_matches("dB"), WHITE);
        ends(ui, bold(12), b.right() - 20.0, b.cy(), WHITE, &pan);
        knob(ui, b.right() - 10.0, b.cy(), 7.5, KnobId::MixPan(n), s, true);
    }
    let b = box_at(2);
    if fits(b) {
        let out = output(s, n).map_or("NONE".to_string(), |d| if d == 0 { "MAIN".into() } else { mx::name(ses, d) });
        ui.hit(b, Action::Lune(LHit::OutTo(n)), "Where its mixer track goes");
        line(ui, b, "OUT", &out, WHITE);
    }
    let b = box_at(1);
    if fits(b) {
        let input = if m.audio_in >= 0 { mx::input_label(ses, n).0 } else { "NONE".into() };
        ui.hit(b, Action::Lune(LHit::On(n, MHit::Input)), "Its mixer track's audio input");
        line(ui, b, "IN", &input, WHITE);
    }

    if inst.is_none() {
        right(ui, "BUS", &mx::name(ses, n), WHITE, Action::Lune(LHit::Focus(n)), "Its mixer track: in focus on the left (right-click: in the console)");
    }
    let live = m.lune.done().1;
    let names: Vec<String> = (live.min(m.slot_rows()) as u8..m.slot_rows() as u8).filter_map(|k| mx::slot_name(ses, n, k)).collect();
    let text = if live != 0 && names.is_empty() { "FROZEN".to_string() } else if names.is_empty() { "NONE".to_string() } else { names.join(", ") };
    right(ui, "FX", &text, if live != 0 { BLUE } else { WHITE }, Action::Lune(LHit::Focus(n)), "Its effects: in focus on the left (right-click: in the console)");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The black panel stays in the window at every width it can have.
    #[test]
    fn the_deck_fits_every_window() {
        for w in (960..2600).step_by(7) {
            let d = deck(w as f32);
            let end = d.last().unwrap();
            assert!(d[0].1 >= 4.0 && end.1 + end.2 + 3.0 <= w as f32, "{w}: {d:?}");
        }
    }

    /// The meters' law: louder is higher, the marks as far apart as each other, 0 dB at the top.
    #[test]
    fn the_meters_law() {
        let at: Vec<f32> = MARKS.iter().map(|m| level_at(-m)).collect();
        assert!(at[0] > 0.98 && at[MARKS.len() - 1].abs() < 1e-6);
        assert!(at.windows(2).all(|w| (w[0] - w[1] - at[0] / 11.0).abs() < 1e-5), "{at:?}");
        assert!(level_at(-4.0) > level_at(-5.0) && level_at(-300.0) == 0.0 && level_at(30.0) == 1.0);
    }

    /// Black reads on every track colour, the darkest and the most saturated too.
    #[test]
    fn dark_track_colours_are_lit() {
        for (r, g, b) in [(0, 0, 0), (0, 0, 255), (90, 10, 20), (40, 40, 60), (72, 81, 86)] {
            let c = lit(os_model::Rgb { r, g, b });
            assert!(luma(c) >= 98.0 && ink_on(c) == BLACK, "{r} {g} {b}: {c}");
        }
        assert_eq!(lit(os_model::Rgb { r: 200, g: 180, b: 160 }), Color::rgb(0xc8b4a0));
    }

    /// The console's rows never push the fader out.
    #[test]
    fn the_fader_always_has_room() {
        let l = lune::Lune::default();
        for h in (330..1500).step_by(10) {
            let p = Plan::new(l.rows, h as f32);
            assert!(p.height() + FADER_MIN <= h as f32 + 0.5, "{h}: {p:?}");
        }
        assert_eq!(Plan::new(l.rows, 1000.0).rows, l.rows);
    }
}
