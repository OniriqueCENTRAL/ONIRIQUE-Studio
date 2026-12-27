// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The Lyrics window (`crate::lyrics_ui`): the text as it is written, or the lines around the one that plays.

use os_ui::kit::{self, lemon as lk};
use os_ui::{lang, Font, Rect};

use super::FrameInfo;
use crate::app::{Action, State, Ui, Win};
use crate::icons::{self, Icon};
use crate::lyrics_ui::{LyAct, Row, LABEL, SIZES};

const SIZE: (f32, f32) = (540.0, 600.0);
const TITLE_H: f32 = 30.0;
const BAR_H: f32 = 30.0;

pub fn rect(s: &State) -> Rect {
    Rect::new(s.lyrics.pos.0, s.lyrics.pos.1, SIZE.0, SIZE.1.min((s.screen.1 - 60.0).max(240.0)))
}

pub fn bounds(s: &State) -> Rect {
    rect(s).outset(1.0)
}

/// A small window's box, title bar and close button.
pub(super) fn frame(ui: &mut Ui, win: Rect, title: &str, w: Win) {
    let t = ui.t;
    lk::outlined(ui.c, win, lk::r_panel(t), t.s(0x16191a), t.s(0x202324));
    ui.hit(win, Action::Swallow, "");
    ui.hit(Rect::new(win.x + 1.0, win.y + 1.0, win.w - 34.0, TITLE_H - 2.0), Action::WinDrag(w), "");
    ui.c.text(Font::new(17), win.x + 12.0, win.y + 7.0, t.text, title);
    let close = Rect::new(win.right() - 24.0, win.y + 9.0, 12.0, 12.0);
    let hov = super::close_button(ui, close.outset(3.0), close.outset(3.0), Action::CloseWin(w), "Close");
    icons::draw(ui.c, Icon::Close, close, if hov { t.tx(0xffffff) } else { t.glyph });
}

pub fn paint(ui: &mut Ui, s: &State, f: &FrameInfo) {
    let t = ui.t;
    let win = rect(s);
    frame(ui, win, LABEL, Win::Lyrics);

    let write = s.lyrics.write && !f.playing;
    let mut x = win.x + 12.0;
    let mut button = |ui: &mut Ui, w: f32, label: &str, a: LyAct, on: bool, hint: &'static str| {
        let b = Rect::new(x, win.y + TITLE_H, w, 22.0);
        let hov = ui.hit(b, Action::Lyrics(a), hint);
        kit::pill(ui.c, t, b, label, Font::new(14), kit::State::new(hov, false, on));
        x += w + 6.0;
    };
    button(ui, 66.0, "Write", LyAct::Write(true), write, "Write the lyrics; while the song plays they are read");
    button(ui, 66.0, "Read", LyAct::Write(false), !write, "Read them: a line a bar, or from where you clicked it while the song played (Esc)");
    button(ui, 34.0, "A-", LyAct::Bigger(false), false, "Smaller text when reading");
    button(ui, 34.0, "A+", LyAct::Bigger(true), false, "Bigger text when reading");
    if !s.session.project.lyrics.starts.is_empty() {
        button(ui, 96.0, "Clear places", LyAct::Clear, false, "Forget where the lines start: a line a bar again");
    }

    let top = win.y + TITLE_H + BAR_H;
    let area = Rect::new(win.x + 12.0, top, win.w - 24.0, win.bottom() - top - 12.0);
    ui.c.fill_rrect(area, 4.0, t.sunken);
    let area = area.inset(8.0);
    ui.c.push_clip(area);
    let empty = lang::tr(if write { "Type or paste your lyrics here. [Chorus] makes a heading." } else { "No lyrics yet." });
    lang::raw(|| if write { writing(ui, s, area, &empty) } else { reading(ui, s, f, area, &empty) });
    ui.c.pop_clip();
}

fn writing(ui: &mut Ui, s: &State, area: Rect, empty: &str) {
    let (t, l) = (ui.t, &s.lyrics);
    ui.hit(area, Action::Lyrics(LyAct::Text), "");
    let font = Font::new(18);
    let h = 24.0;
    let text = &l.field.text;
    let chars: Vec<char> = text.chars().collect();
    let wrapped = super::settings::wrap(ui, font, text, area.w - 8.0);
    let caret = l.field.caret;
    let on = wrapped.iter().rposition(|r| r.0 <= caret).unwrap_or(0);
    let mut scroll = l.scroll.get();
    if l.to_caret.take() {
        scroll = scroll.min(on as f32 * h).max((on + 1) as f32 * h - area.h);
    }
    scroll = scroll.clamp(0.0, (wrapped.len() as f32 * h - area.h).max(0.0));
    l.scroll.set(scroll);
    if text.is_empty() {
        ui.c.text(font, area.x + 4.0, area.y, t.text_faint, empty);
    }
    let mut rows = Vec::new();
    for (i, &(start, n)) in wrapped.iter().enumerate() {
        let y = area.y + i as f32 * h - scroll;
        if y + h < area.y || y > area.bottom() {
            continue;
        }
        let row: String = chars[start..start + n].iter().collect();
        if l.field.all {
            let w = ui.c.text_width(font, &row);
            ui.c.fill_rect(Rect::new(area.x, y, w, h), t.brand_lit(os_theme::design::lemon::MAIN).with_alpha(90));
        }
        let head = row.trim_start().starts_with('[');
        ui.c.text(font, area.x, y, if head { t.pill } else { t.text }, &row);
        let mut x = area.x;
        // A click in the first half of a character goes before it.
        let ends = chars[start..start + n]
            .iter()
            .map(|c| {
                let w = ui.c.text_width(font, c.encode_utf8(&mut [0; 4]));
                x += w;
                x - w / 2.0
            })
            .collect();
        if i == on {
            let w = ui.c.text_width(font, &chars[start..caret.clamp(start, start + n)].iter().collect::<String>());
            ui.c.fill_rect(Rect::new((area.x + w).round(), y + 2.0, 1.5, h - 4.0), t.text);
        }
        rows.push(Row { y, h, start, ends });
    }
    *l.rows.borrow_mut() = rows;
}

fn reading(ui: &mut Ui, s: &State, f: &FrameInfo, area: Rect, empty: &str) {
    let t = ui.t;
    let ly = &s.session.project.lyrics;
    if ly.text.trim().is_empty() {
        ui.c.text(Font::new(18), area.x + 4.0, area.y, t.text_faint, empty);
        return;
    }
    let size = SIZES[s.lyrics.size.min(SIZES.len() - 1)];
    let (font, h) = (Font::new(size), f32::from(size) * 1.35);
    let times = ly.times(f64::from(s.session.project.bar_ticks()));
    // Every line's rows and where its middle is, from the first line's top.
    let mut lines = Vec::new();
    let mut y = 0.0;
    for line in ly.text.split('\n') {
        let rows: Vec<String> = super::settings::wrap(ui, font, line, area.w).into_iter().map(|(a, n)| line.chars().skip(a).take(n).collect()).collect();
        let tall = if line.trim().is_empty() { h * 0.5 } else { rows.len() as f32 * h };
        lines.push((y, tall, rows));
        y += tall;
    }
    let tick = if f.song { f.tick } else { f64::from(s.session.song_pos) };
    let sung: Vec<(usize, f64)> = times.iter().enumerate().filter_map(|(i, t)| Some((i, (*t)?))).collect();
    let now = sung.iter().rposition(|l| l.1 <= tick);
    let mid = |i: usize| lines[i].0 + lines[i].1 / 2.0;
    let at = match (now, sung.first()) {
        (_, None) => 0.0,
        (None, Some(first)) => mid(first.0),
        (Some(k), _) => {
            let (i, from) = sung[k];
            match sung.get(k + 1) {
                // It slides to the next line in the last fifth of this one.
                Some(&(j, to)) => {
                    let p = (((tick - from) / (to - from).max(1.0) - 0.8) / 0.2).clamp(0.0, 1.0) as f32;
                    mid(i) + (mid(j) - mid(i)) * p * p * (3.0 - 2.0 * p)
                }
                None => mid(i),
            }
        }
    };
    let by = if f.playing { 0.0 } else { s.lyrics.scroll.get().min(y) };
    let top = area.y + area.h * 0.38 - at - by;
    let current = now.map(|k| sung[k].0);
    for (i, (y, tall, rows)) in lines.iter().enumerate() {
        let r = Rect::new(area.x, top + y, area.w, *tall);
        if r.bottom() < area.y || r.y > area.bottom() || rows.iter().all(|r| r.trim().is_empty()) {
            continue;
        }
        let shown = Rect::span(r.x, r.right(), r.y.max(area.y), r.bottom().min(area.bottom()));
        let is_sung = times[i].is_some();
        let hov = is_sung && ui.hit(shown, Action::Lyrics(LyAct::Line(i as u32)), if f.playing { "This line starts now" } else { "Go to this line" });
        let ink = if Some(i) == current {
            t.tx(0xffffff)
        } else if !is_sung {
            t.pill
        } else if current.is_some_and(|c| i < c) {
            t.text_faint
        } else if hov {
            t.text
        } else {
            t.text_dim
        };
        let font = if Some(i) == current { font.bold() } else { font };
        for (k, row) in rows.iter().enumerate() {
            let w = ui.c.text_width(font, row.trim_end());
            ui.c.text(font, (r.cx() - w / 2.0).round(), (r.y + k as f32 * h).round(), ink, row);
        }
        if ly.starts.iter().any(|p| p.0 as usize == i) {
            ui.c.fill_circle(area.x + 4.0, r.y + h / 2.0, 2.5, t.pill);
        }
    }
}
