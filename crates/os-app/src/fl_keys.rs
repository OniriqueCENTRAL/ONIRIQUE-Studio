// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! FL Studio's shortcuts (its manual's "Keyboard & Mouse Shortcuts") that the windows' own key handlers don't have: the
//! numeric keypad (patterns, bars, markers, octave), Tab, Enter, Home, Insert, F1, F3, the quick zooms (Shift+0 to
//! Shift+6), and the letters missing in the arranger, the piano roll, the mixer and the event editor.
//! `App::key` asks here first, once no text box, dialog or menu has the keys.

use crate::app::{Action, App, Win};
use crate::keys::{Key, KeyCode, NamedKey};
use crate::piano::Lane;
use crate::playlist::{Cmd, PItem, PlTool, Popup};
use crate::smooth::TimeZoom;

/// The front window whose keys these are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Front {
    Arranger,
    Piano,
    Rack,
    Mixer,
    Events,
}

fn front(app: &App) -> Option<Front> {
    Some(match app.state.z.last()? {
        Win::ChannelRack => Front::Rack,
        Win::Mixer => Front::Mixer,
        Win::Events => Front::Events,
        _ if app.pl_focus() => Front::Arranger,
        _ if app.state.shown(Win::PianoRoll) => Front::Piano,
        _ => return None,
    })
}

/// Whether the key was one of these.
pub fn key(app: &mut App, key: &Key, ctrl: bool, alt: bool) -> bool {
    let s = &app.state;
    if s.menu_open.is_some() || s.settings.open || s.playlist.edit.is_some() || s.playlist.popup.is_some() || s.rack.fill.is_some() || s.browser_search_focus || s.piano.overlay.is_some() {
        return false;
    }
    if *key == Key::Named(NamedKey::Escape) && (app.state.playlist.leveler.take().is_some() | std::mem::take(&mut app.state.playlist.takes)) {
        app.invalidate();
        return true;
    }
    let done = keypad(app, key, ctrl, alt) || anywhere(app, key, ctrl, alt) || front(app).is_some_and(|f| windowed(app, f, key, ctrl, alt));
    if done {
        app.invalidate();
    }
    done
}

/// The numeric keypad (Num Lock on: its digits type characters): 1..9 the pattern, + and - the next and the previous
/// one, 0 a beat ahead, * and / the next and the previous bar, with Alt the next and the previous time marker, Alt+2
/// to Alt+6 the typing keyboard's octave.
fn keypad(app: &mut App, key: &Key, ctrl: bool, alt: bool) -> bool {
    use KeyCode::{Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, NumpadAdd, NumpadDivide, NumpadMultiply, NumpadSubtract};
    let (Some(code), Key::Character(_), false, false) = (app.code, key, ctrl, app.shift) else { return false };
    let digit = [Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9].iter().position(|&k| k == code);
    match (code, digit) {
        (_, Some(d @ 2..=6)) if alt => app.set_typing_octave(d as i32 - 4),
        (_, Some(0)) if !alt => jump(app, 1, false),
        (_, Some(d)) if !alt => app.state.set_pattern(d as u16),
        (NumpadAdd, _) if !alt => app.state.set_pattern((app.state.pattern() + 1).min(999)),
        (NumpadSubtract, _) if !alt => app.state.set_pattern(app.state.pattern().max(2) - 1),
        (NumpadMultiply | NumpadDivide, _) if alt => marker(app, code == NumpadMultiply),
        (NumpadMultiply | NumpadDivide, _) => jump(app, if code == NumpadMultiply { 1 } else { -1 }, true),
        _ => return false,
    }
    true
}

/// Where the arranger plays, or its song position while it does not.
fn song_tick(app: &App) -> u32 {
    let t = &app.state.session.transport;
    if t.playing() && t.song() { t.tick() as u32 } else { app.state.session.song_pos }
}

/// Where the pattern plays, or its position while it does not.
fn pattern_tick(app: &App) -> u32 {
    let t = &app.state.session.transport;
    if t.playing() && !t.song() { t.tick() as u32 } else { app.state.session.pat_pos }
}

/// The position to the next or the previous (`dir`) bar line, or a beat on.
fn jump(app: &mut App, dir: i32, bars: bool) {
    let ses = &app.state.session;
    let unit = if bars { ses.project.bar_ticks() } else { u32::from(ses.project.ppq) }.max(1);
    let now = if app.state.song_mode() { song_tick(app) } else { pattern_tick(app) };
    // Played on, the previous bar is the one before the line just passed.
    let back = now.saturating_sub(unit / 8).div_ceil(unit).max(1) - 1;
    app.set_song_pos(if dir > 0 { (now / unit + 1) * unit } else { back * unit }, true);
}

/// The song position to the next or the previous time marker.
fn marker(app: &mut App, next: bool) {
    let now = song_tick(app);
    let at = crate::edit::playlist::markers(&app.state.session).iter().map(|m| m.position);
    let to = if next { at.filter(|&t| t > now).min() } else { at.filter(|&t| t < now).max() };
    if let Some(t) = to {
        app.state.set_song_mode(true);
        app.set_song_pos(t, true);
    }
}

fn anywhere(app: &mut App, key: &Key, ctrl: bool, alt: bool) -> bool {
    let shift = app.shift;
    match key {
        Key::Named(NamedKey::F1) if !ctrl && !alt && !shift => app.act(Action::Util(crate::app::Util::Help)),
        // Lune: the timeline and the console take turns.
        Key::Character(c) if app.state.lune.on && ctrl && !alt && matches!(c.as_str(), "=" | "+") => {
            let w = if app.state.docked() == Some(Win::Mixer) { Win::Playlist } else { Win::Mixer };
            app.state.raise(w);
        }
        Key::Character(c) if ctrl && shift && !alt && c.eq_ignore_ascii_case("c") => {
            let m = app.pattern_cmd(crate::patterns::Cmd::Clone);
            app.state.message = m.or(app.state.message.take());
        }
        Key::Named(NamedKey::Tab) if !ctrl && !alt && !shift => {
            // The window furthest back comes to the front, so that each has its turn.
            if let Some(&w) = app.state.z.iter().find(|w| !matches!(w, Win::Browser | Win::Hosted(_))) {
                app.state.raise(w);
            }
        }
        // Enter: the arranger filling the workspace, and back. Ctrl+Enter over the rack: the arranger in front.
        Key::Named(NamedKey::Enter) if !ctrl && !alt && !shift && !matches!(front(app), Some(Front::Events)) => {
            app.state.raise(Win::Playlist);
            app.act(Action::MaxWin(Win::Playlist));
        }
        Key::Named(NamedKey::Enter) if ctrl && !alt && !shift && front(app) == Some(Front::Rack) => app.state.raise(Win::Playlist),
        Key::Named(NamedKey::Home) if !ctrl && !alt && !shift => app.set_song_pos(0, true),
        _ => return false,
    }
    true
}

fn windowed(app: &mut App, f: Front, key: &Key, ctrl: bool, alt: bool) -> bool {
    let shift = app.shift;
    let is = |l: &str| matches!(key, Key::Character(c) if c.eq_ignore_ascii_case(l));
    let named = |k: NamedKey| matches!(key, Key::Named(n) if *n == k);
    let plain = !ctrl && !alt && !shift && !app.typing_on();
    let shifted = shift && !ctrl && !alt;
    // The quick zooms, by the keys' places. The arranger and the event editor have Shift+4 and Shift+5 themselves.
    if shifted && matches!(f, Front::Arranger | Front::Piano | Front::Events) {
        if let Some(n) = [0, 1, 2, 3, 4, 5, 6].into_iter().find(|&d| app.shift_digit(key, d)) {
            return quick_zoom(app, f, n);
        }
    }
    let arrange = |app: &mut App, c: Cmd| {
        if let Some(m) = crate::playlist::run(app, c) {
            app.state.message = Some(m);
        }
    };
    match f {
        Front::Arranger => match () {
            () if plain && app.digit_key(key, 5) => arrange(app, Cmd::ZoomSelection),
            () if ctrl && shift && !alt && is("v") => arrange(app, Cmd::MakeUnique),
            () if ctrl && !shift && !alt && is("t") => arrange(app, Cmd::AddAutoMarker),
            // With the typing keyboard on, Shift and a letter pick the tools (Shift+C: Slice).
            () if shifted && is("c") && !app.typing_on() => arrange(app, Cmd::SelectSource),
            () if shifted && is("q") => arrange(app, Cmd::QuantizeStarts),
            () if ctrl && !shift && !alt && named(NamedKey::Enter) => arrange(app, Cmd::SelectTime),
            () if ctrl && !shift && !alt && (named(NamedKey::ArrowLeft) || named(NamedKey::ArrowRight)) => {
                let bar = crate::edit::playlist::ref_bar(&app.state.session);
                let r = &mut app.state.playlist.range;
                *r = Some(beside(*r, bar, named(NamedKey::ArrowRight)));
            }
            () if ctrl && alt && shift && is("c") => {
                // From the song's start: the selected clips' end closes the stretch rendered.
                let s = &mut app.state;
                let end = s.playlist.sel.iter().filter_map(|&i| crate::edit::playlist::clips(&s.session).get(i)).map(os_model::Clip::end).max();
                let before = s.playlist.range;
                s.playlist.range = end.map(|e| (0, e)).or(before);
                arrange(app, Cmd::Consolidate);
                app.state.playlist.range = before;
            }
            () if !ctrl && !alt && !shift && named(NamedKey::Insert) => crate::playlist::slice_at_mouse(app),
            () if !ctrl && !alt && !shift && named(NamedKey::F3) => {
                let (x, y) = app.mouse;
                let items = PlTool::ALL.iter().map(|&t| PItem::new(format!("{t:?}"), Cmd::Tool(t))).collect();
                app.state.playlist.popup = Some(Popup { x, y, items, sub: None, scroll: [0; 2] });
            }
            () => return false,
        },
        Front::Piano => match () {
            () if (plain || shifted) && is("f") => {
                let all = Lane::ALL;
                let at = all.iter().position(|&l| l == app.state.piano.lane).unwrap_or(0);
                app.state.piano.lane = all[(at + if shift { all.len() - 1 } else { 1 }) % all.len()];
            }
            () if shifted && is("o") => crate::piano::select_swung(&mut app.state),
            () if shifted && named(NamedKey::Enter) => app.toggle_event_panel(),
            () if ctrl && !alt && is("m") => arrange(app, if shift { Cmd::MidiExport(true) } else { Cmd::MidiImport(true) }),
            () if alt && shift && !ctrl && is("t") => {
                app.pattern_cmd(crate::patterns::Cmd::TimeSignature);
            }
            () if ctrl && !alt && !shift && (named(NamedKey::ArrowLeft) || named(NamedKey::ArrowRight)) => {
                let bar = app.state.session.project.bar_ticks();
                let r = &mut app.state.piano.range;
                *r = Some(beside(*r, bar, named(NamedKey::ArrowRight)));
            }
            () if ctrl && !shift && (named(NamedKey::Insert) || (!alt && named(NamedKey::Delete))) => {
                crate::piano::space(&mut app.state, named(NamedKey::Insert));
            }
            () => return false,
        },
        Front::Mixer if ctrl && shift && !alt && is("s") => {
            let n = app.state.selected_mixer;
            app.state.message = crate::mixer::run(app, crate::mixer::MCmd::SaveState(n));
        }
        Front::Events => {
            use crate::events::{EvCmd, Tool};
            let tool = [("b", Tool::Paint), ("d", Tool::Erase), ("i", Tool::Interpolate), ("p", Tool::Draw), ("e", Tool::Select)];
            if let Some(&(_, t)) = tool.iter().find(|(l, _)| !ctrl && !alt && (shift || !app.typing_on()) && is(l)) {
                app.state.events.tool = t;
                return true;
            }
            let c = match () {
                () if alt && !ctrl && !shift && is("o") => EvCmd::Lfo,
                () if alt && !ctrl && !shift && is("x") => EvCmd::ScaleLevels,
                () => return false,
            };
            app.state.message = app.events_cmd(c);
        }
        _ => return false,
    }
    true
}

/// The stretch of time beside `r`, as long: after it (`next`) or before it; the first bar without one.
fn beside(r: Option<(u32, u32)>, bar: u32, next: bool) -> (u32, u32) {
    match r {
        Some((a, b)) if next => (b, b + (b - a)),
        Some((a, b)) => (a.saturating_sub(b - a), a.max(b - a)),
        None => (0, bar),
    }
}

/// Shift+0: the play position in the middle; Shift+1, 2, 3: close, medium and far; Shift+4: everything; Shift+5: the
/// selection; Shift+6: everything too (the notes, or the performance zone where there is one). False where the window
/// does it itself.
fn quick_zoom(app: &mut App, f: Front, n: u8) -> bool {
    const PER_BEAT: [f32; 3] = [160.0, 48.0, 14.0];
    if f == Front::Events {
        let s = &mut app.state;
        let w = crate::views::events::graph(s).w;
        match n {
            0 => {}
            1..=3 => return crate::events::zoom_to(s, PER_BEAT[usize::from(n) - 1]),
            4 | 6 => {
                let beats = crate::piano::pattern_end(&s.session) as f32 / f32::from(s.session.project.ppq.max(4));
                s.events.scroll = 0.0;
                crate::events::zoom_to(s, w / beats.max(1.0));
                s.events.scroll = 0.0;
                return true;
            }
            _ => return false,
        }
        let ppq = f64::from(app.state.session.project.ppq.max(4));
        let half = f64::from(w) / 2.0 / f64::from(app.state.events.px_per_beat) * ppq;
        app.state.events.scroll = (f64::from(pattern_tick(app)) - half).max(0.0);
        return true;
    }
    let win = if f == Front::Arranger { TimeZoom::Playlist } else { TimeZoom::Piano };
    // What the zoom counts in: bars in the arranger, beats in the piano roll.
    let ses = &app.state.session;
    let unit = f64::from(if f == Front::Arranger { crate::edit::playlist::ref_bar(ses) } else { u32::from(ses.project.ppq.max(4)) });
    let per_unit = unit as f32 / f32::from(ses.project.ppq.max(4));
    let pos = f64::from(if f == Front::Arranger { song_tick(app) } else { pattern_tick(app) }) / unit;
    let Some(w) = app.time_grid(win).map(|g| f64::from(g.w)) else { return true };
    let (z, x) = app.time_view(win);
    let mid = (app.scroll_px(win, z, x) + w / 2.0) / f64::from(z);
    let (z, mid) = match (n, f) {
        (0, _) => (z, pos),
        (1..=3, _) => (PER_BEAT[usize::from(n) - 1] * per_unit, mid),
        (6, Front::Arranger) => {
            match crate::perform_ui::zone(&app.state) {
                Some(end) => (w as f32 / (f64::from(end.max(1)) / unit) as f32, f64::from(end) / unit / 2.0),
                None => {
                    crate::playlist::run(app, Cmd::ZoomAll);
                    return true;
                }
            }
        }
        (4..=6, Front::Piano) => {
            let s = &app.state;
            let sel = if n == 5 { s.piano.selection(s.pattern(), crate::piano::channel(s)) } else { Vec::new() };
            let all = crate::piano::notes(&s.session);
            let span = sel.iter().filter_map(|&i| all.get(i)).fold(None, |r: Option<(u32, u32)>, n| {
                let (a, b) = r.unwrap_or((u32::MAX, 0));
                Some((a.min(n.position), b.max(n.position + n.length)))
            });
            let (a, b) = span.unwrap_or((0, crate::piano::pattern_end(&s.session).max(1)));
            let (a, b) = (f64::from(a) / unit, f64::from(b.max(a + 1)) / unit);
            ((w / (b - a)) as f32, (a + b) / 2.0)
        }
        _ => return false,
    };
    let range = if f == Front::Arranger { (4.0, 600.0) } else { crate::piano::ZOOM };
    let z = z.clamp(range.0, range.1);
    let left = (mid * f64::from(z) - w / 2.0).max(0.0);
    app.set_time_view(win, (z, app.scroll_of(win, z, left)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use os_ui::Canvas;

    fn app() -> App {
        let mut a = App::new(None);
        a.state.session.project = crate::locked::Locked::new(crate::projects::test_project());
        a.toggle_typing();
        a
    }

    /// Presses a character key by its place on the keyboard; `c` is what an AZERTY layout types there.
    fn press(a: &mut App, code: KeyCode, c: &str, [ctrl, shift, alt]: [bool; 3]) {
        (a.code, a.shift) = (Some(code), shift);
        a.key(&Key::Character(c.into()), ctrl, alt);
        (a.code, a.shift) = (None, false);
    }

    const NONE: [bool; 3] = [false; 3];
    const CTRL: [bool; 3] = [true, false, false];
    const SHIFT: [bool; 3] = [false, true, false];

    #[test]
    fn the_numeric_keypad() {
        let mut a = app();
        press(&mut a, KeyCode::Numpad3, "3", NONE);
        assert_eq!(a.state.pattern(), 3);
        press(&mut a, KeyCode::NumpadAdd, "+", NONE);
        assert_eq!(a.state.pattern(), 4);
        for _ in 0..9 {
            press(&mut a, KeyCode::NumpadSubtract, "-", NONE);
        }
        assert_eq!(a.state.pattern(), 1, "no further than the first");
        a.state.set_song_mode(true);
        let bar = a.state.session.project.bar_ticks();
        crate::edit::playlist::arr_mut(&mut a.state.session).clips = vec![os_model::Clip::new(0, bar * 8, 0, os_model::ClipSource::Pattern(1))];
        a.state.session.song_pos = bar + bar / 2;
        press(&mut a, KeyCode::NumpadMultiply, "*", NONE);
        assert_eq!(a.state.session.song_pos, 2 * bar);
        press(&mut a, KeyCode::NumpadDivide, "/", NONE);
        assert_eq!(a.state.session.song_pos, bar);
        crate::edit::playlist::arr_mut(&mut a.state.session).markers = vec![os_model::TimeMarker::new(4 * bar, "Drop")];
        press(&mut a, KeyCode::NumpadMultiply, "*", [false, false, true]);
        assert_eq!(a.state.session.song_pos, 4 * bar, "the next marker");
        press(&mut a, KeyCode::Numpad5, "5", [false, false, true]);
        assert_eq!(a.typing_octave, 1, "Alt+4 is the octave it starts in");
    }

    /// The arranger's and the rack's keys, on a French keyboard too (its digit row types `&é"'(-è_ç` without Shift).
    #[test]
    fn the_arranger_and_the_rack() {
        let Ok(mut c) = Canvas::new(1920, 1080, 1.0) else { return };
        let mut a = app();
        a.state.z = vec![Win::Playlist];
        let bar = a.state.session.project.bar_ticks();
        crate::edit::playlist::arr_mut(&mut a.state.session).clips = vec![os_model::Clip::new(bar, bar, 0, os_model::ClipSource::Pattern(1)); 2];
        a.paint(&mut c, None);
        a.state.playlist.sel = vec![0];
        press(&mut a, KeyCode::KeyC, "C", SHIFT);
        assert_eq!(a.state.playlist.sel, vec![0, 1], "Shift+C: every clip of the source");
        a.key(&Key::Named(NamedKey::Enter), true, false);
        assert_eq!(a.state.playlist.range, Some((bar, 2 * bar)));
        a.key(&Key::Named(NamedKey::ArrowRight), true, false);
        assert_eq!(a.state.playlist.range, Some((2 * bar, 3 * bar)), "the time after the selection");
        a.state.session.song_pos = 5 * bar;
        press(&mut a, KeyCode::Digit0, "0", SHIFT);
        let w = a.pl_grid().expect("painted").w;
        let at = 5.0 * a.state.playlist_bar_w * bar as f32 / crate::edit::playlist::ref_bar(&a.state.session) as f32;
        assert!((a.state.playlist_scroll.0 - (at - w / 2.0).max(0.0)).abs() < 1.0, "the play position in the middle");
        let far = a.state.playlist_bar_w;
        press(&mut a, KeyCode::Digit1, "1", SHIFT);
        let close = a.state.playlist_bar_w;
        press(&mut a, KeyCode::Digit3, "3", SHIFT);
        assert!(close > far && a.state.playlist_bar_w < close);
        press(&mut a, KeyCode::KeyT, "t", CTRL);
        assert_eq!(crate::edit::playlist::markers(&a.state.session).len(), 1);
        a.state.z = vec![Win::Playlist, Win::ChannelRack];
        let on = a.state.session.project.channels[1].enabled;
        press(&mut a, KeyCode::Digit2, "é", NONE);
        assert_ne!(a.state.session.project.channels[1].enabled, on, "2 mutes the second channel");
        a.key(&Key::Named(NamedKey::Tab), false, false);
        assert_eq!(a.state.z.last(), Some(&Win::Playlist), "Tab: the next window");
        a.key(&Key::Named(NamedKey::Enter), false, false);
        assert!(a.state.is_max(Win::Playlist) || a.state.shown(Win::Playlist));
    }

    #[test]
    fn the_piano_roll() {
        let Ok(mut c) = Canvas::new(1920, 1080, 1.0) else { return };
        let mut a = app();
        a.state.z = vec![Win::PianoRoll];
        a.paint(&mut c, None);
        let ppq = u32::from(a.state.session.project.ppq);
        let ch = crate::piano::channel(&a.state).expect("a channel");
        crate::piano::pattern_mut(&mut a.state.session).notes =
            (0..4).map(|i| os_model::Note { channel: ch, length: ppq / 4, ..os_model::Note::step(ch, i * ppq / 4) }).collect();
        press(&mut a, KeyCode::KeyO, "O", SHIFT);
        assert_eq!(a.state.piano.selection(a.state.pattern(), Some(ch)), vec![1, 3], "the off steps");
        let lane = a.state.piano.lane;
        press(&mut a, KeyCode::KeyF, "f", NONE);
        assert_ne!(a.state.piano.lane, lane);
        press(&mut a, KeyCode::KeyF, "F", SHIFT);
        assert_eq!(a.state.piano.lane, lane);
        a.state.piano.range = Some((ppq / 4, ppq / 2));
        a.key(&Key::Named(NamedKey::Delete), true, false);
        let at = |a: &App| crate::piano::notes(&a.state.session).iter().map(|n| n.position / (ppq / 4)).collect::<Vec<_>>();
        assert_eq!(at(&a), vec![0, 1, 2]);
        a.state.piano.range = Some((ppq / 4, ppq / 2));
        a.key(&Key::Named(NamedKey::Insert), true, false);
        assert_eq!(at(&a), vec![0, 2, 3]);
        press(&mut a, KeyCode::Digit6, "6", SHIFT);
        assert_eq!(a.state.piano.scroll_x, 0.0);
    }
}
