// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! VIEW ▸ Lyrics: the project's lyrics (`os_model::lyrics`), written in the window, then read while the song plays or
//! records: the text follows the song, a line a bar until lines are clicked at the moment they start.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use os_model::lyrics::Lyrics;

use crate::app::{App, State, Win};
use crate::control::command::Region;
use crate::dialog::Field;
use crate::keys::{Key, NamedKey};

pub const LABEL: &str = "Lyrics";
/// The reading sizes, px.
pub const SIZES: [u16; 5] = [18, 24, 30, 38, 48];
/// What is typed goes to the project once nothing was typed for this long: one undo step.
const PAUSE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LyAct {
    /// Write (true) or read.
    Write(bool),
    /// The text being written, clicked.
    Text,
    /// A line being read, clicked: it starts now, or the song goes to it.
    Line(u32),
    Bigger(bool),
    /// Forgets where the lines start.
    Clear,
}

/// A row of the text being written as painted: its top and height, its first character and where each of its characters
/// ends.
pub struct Row {
    pub y: f32,
    pub h: f32,
    pub start: usize,
    pub ends: Vec<f32>,
}

pub struct LyricsUi {
    pub pos: (f32, f32),
    pub write: bool,
    pub field: Field,
    pub size: usize,
    pub scroll: Cell<f32>,
    /// The next paint scrolls to the caret.
    pub to_caret: Cell<bool>,
    pub rows: RefCell<Vec<Row>>,
    typed: Option<Instant>,
    /// The project's text the field was filled from.
    seen: String,
}

impl Default for LyricsUi {
    fn default() -> LyricsUi {
        LyricsUi {
            pos: (120.0, 120.0),
            write: true,
            field: Field::default(),
            size: 2,
            scroll: Cell::new(0.0),
            to_caret: Cell::new(false),
            rows: RefCell::new(Vec::new()),
            typed: None,
            seen: String::new(),
        }
    }
}

/// Changes the lyrics as one undo step.
fn change(s: &mut State, f: impl FnOnce(&mut Lyrics)) {
    let mut l = s.session.project.lyrics.clone();
    f(&mut l);
    if l != s.session.project.lyrics {
        crate::control_ui::edit(s, LABEL, Region::Settings, |s| os_session::projects::set_lyrics(&mut s.session, l));
        s.session.dirty = true;
    }
}

/// What was typed goes to the project (before a save, a close, a playback).
pub fn commit(s: &mut State) {
    if s.lyrics.typed.take().is_some() {
        let text = s.lyrics.field.text.clone();
        s.lyrics.seen = text.clone();
        change(s, |l| l.set_text(&text));
    }
}

impl App {
    /// The window takes the text typed: it is in front, writing, and the song is stopped.
    pub fn lyrics_writing(&self) -> bool {
        let s = &self.state;
        s.lyrics.write && !self.shown.playing && s.shown(Win::Lyrics) && s.in_front(Win::Lyrics) && !s.no_focus
    }

    pub fn lyrics_tick(&mut self) {
        let playing = self.shown.playing;
        let s = &mut self.state;
        if s.lyrics.typed.is_some_and(|t| playing || t.elapsed() >= PAUSE) {
            commit(s);
        }
        // Undone, or another project.
        if s.lyrics.typed.is_none() && s.lyrics.seen != s.session.project.lyrics.text {
            s.lyrics.seen = s.session.project.lyrics.text.clone();
            s.lyrics.field.set(&s.lyrics.seen);
            self.damage_win(Win::Lyrics);
        }
        if playing && self.state.shown(Win::Lyrics) {
            self.damage_win(Win::Lyrics);
        }
    }

    pub fn lyrics_act(&mut self, a: LyAct) {
        let (x, y) = self.mouse;
        let f = &self.shown;
        let (playing, tick) = (f.playing, f.tick.max(0.0) as u32);
        let song = f.song;
        let s = &mut self.state;
        match a {
            LyAct::Write(on) => {
                commit(s);
                s.lyrics.write = on;
                s.lyrics.scroll.set(0.0);
            }
            LyAct::Text => {
                let at = {
                    let rows = s.lyrics.rows.borrow();
                    let row = rows.iter().find(|r| y < r.y + r.h).or(rows.last());
                    row.map(|r| r.start + r.ends.iter().scan(r.ends.first().copied().unwrap_or(0.0), |_, e| Some(*e)).take_while(|e| *e < x).count())
                };
                if let Some(c) = at {
                    s.lyrics.field.caret = c.min(s.lyrics.field.len());
                    s.lyrics.field.all = false;
                }
            }
            LyAct::Line(n) if playing && song => change(s, |l| l.place(n, tick)),
            LyAct::Line(n) => {
                let bar = f64::from(s.session.project.bar_ticks());
                if let Some(t) = s.session.project.lyrics.times(bar).get(n as usize).copied().flatten() {
                    self.set_song_pos(t.max(0.0) as u32, false);
                }
            }
            LyAct::Bigger(up) => s.lyrics.size = if up { (s.lyrics.size + 1).min(SIZES.len() - 1) } else { s.lyrics.size.saturating_sub(1) },
            LyAct::Clear => change(s, |l| l.starts.clear()),
        }
        self.damage_win(Win::Lyrics);
    }

    /// Keys while the lyrics are written; the shortcuts that are not the text's go on.
    pub fn lyrics_key(&mut self, key: &Key, ctrl: bool, alt: bool) -> bool {
        if !self.lyrics_writing() {
            return false;
        }
        let f = &mut self.state.lyrics.field;
        let before = f.text.clone();
        let taken = match key {
            Key::Named(NamedKey::Escape) => {
                self.lyrics_act(LyAct::Write(false));
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                f.insert("\n");
                true
            }
            Key::Named(k @ (NamedKey::Home | NamedKey::End | NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                crate::project_info_ui::line_key(f, *k);
                true
            }
            Key::Character(c) if ctrl && !alt && c.eq_ignore_ascii_case("v") => {
                if let Some(t) = crate::text_clipboard::get() {
                    f.insert(&t.replace('\r', ""));
                }
                true
            }
            _ => f.key(key, ctrl, alt),
        };
        if taken {
            self.state.lyrics.to_caret.set(true);
            if self.state.lyrics.field.text != before {
                self.state.lyrics.typed = Some(Instant::now());
            }
            self.damage_win(Win::Lyrics);
        }
        taken
    }

    /// The wheel over the window: true when it was there.
    pub fn lyrics_wheel(&mut self, dy: f32) -> bool {
        let over = self.top_hit(self.mouse.0, self.mouse.1).and_then(|h| h.win) == Some(Win::Lyrics);
        if over {
            let s = &self.state.lyrics.scroll;
            s.set((s.get() - dy * 40.0).max(0.0));
            self.damage_win(Win::Lyrics);
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Action;

    /// Text typed in the window goes to the project in one undo step, stays in a saved file, and its lines are placed
    /// by a click while the song plays.
    #[test]
    fn lyrics_are_written_saved_and_followed() {
        let mut app = App::new(None);
        app.act(Action::ToggleWin(Win::Lyrics));
        assert!(app.lyrics_writing());
        for c in "one".chars() {
            app.key(&Key::Character(c.to_string().into()), false, false);
        }
        app.key(&Key::Named(NamedKey::Enter), false, false);
        app.key(&Key::Named(NamedKey::Space), false, false);
        app.key(&Key::Character("2".into()), false, false);
        assert_eq!(app.state.lyrics.field.text, "one\n 2");
        let file = std::env::temp_dir().join(format!("lyrics-{}.onir", std::process::id()));
        app.save_to(file.clone());
        assert_eq!(app.state.session.project.lyrics.text, "one\n 2", "a save takes what was just typed");
        app.shown.playing = true;
        app.shown.song = true;
        app.shown.tick = 777.0;
        assert!(!app.lyrics_writing(), "read while it plays");
        app.act(Action::Lyrics(LyAct::Line(1)));
        assert_eq!(app.state.session.project.lyrics.starts, [(1, 777)]);
        app.shown.playing = false;
        app.save_to(file.clone());
        let kept = app.state.session.project.lyrics.clone();
        let mut c = os_ui::Canvas::new(1280, 720, 1.0).unwrap();
        app.paint(&mut c, None);
        assert!(app.state.lyrics.rows.borrow().len() == 2);
        crate::history_ui::undo(&mut app.state);
        assert!(app.state.session.project.lyrics.starts.is_empty());
        crate::history_ui::undo(&mut app.state);
        app.lyrics_tick();
        assert_eq!(app.state.lyrics.field.text, "");
        let mut other = App::new(None);
        other.open(file.clone());
        assert_eq!(other.state.session.project.lyrics, kept);
        let _ = std::fs::remove_file(file);
    }
}
