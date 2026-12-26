// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The timeline's own selection in the interface Lune: a stretch of time on one or more tracks, or a place (the song
//! position on the current track). The one pointer that makes it, and what is done with it: cut, paste, split, heal,
//! trim, fade, nudge... An edit cuts the clips at the selection's edges, so it takes exactly what is lit. The keys are
//! in `lune_keys`.

use crate::app::{App, Cursor, Drag, State, Win};
use crate::edit::playlist::{self as ed, arr_mut, ARRANGER_EDIT};
use crate::lune::Heard;
use crate::playlist::{self as pl, arr_edit, clips, PGeom, PlDrag, PlTool, PItem, Popup, TITLE_H, TRACKS};
use os_model::Clip;
use os_ui::Rect;

/// A stretch of time (ticks) on tracks `top` to `bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: u32,
    pub to: u32,
    pub top: u16,
    pub bottom: u16,
}

impl Span {
    pub fn len(&self) -> u32 {
        self.to - self.from
    }
    fn on(&self, c: &Clip) -> bool {
        (self.top..=self.bottom).contains(&c.track)
    }
    fn holds(&self, c: &Clip) -> bool {
        self.on(c) && c.position >= self.from && c.end() <= self.to
    }
    fn crosses(&self, c: &Clip) -> bool {
        self.on(c) && c.position < self.to && c.end() > self.from
    }
}

pub const NOTHING: &str = "Select a stretch of time or a clip first";

/// The selected tracks, top to bottom: the current one, and those selected with it.
pub fn tracks(s: &State) -> (u16, u16) {
    let ((a, b), t) = (s.lune.tracks, s.playlist.track);
    if (a..=b).contains(&t) { (a, b) } else { (t, t) }
}

/// The selection: the lit stretch of time, else what the selected clips span.
pub fn selection(s: &State) -> Option<Span> {
    if let Some((from, to)) = s.lune.range {
        let (top, bottom) = tracks(s);
        return Some(Span { from, to, top, bottom });
    }
    let all = clips(&s.session);
    let mut sel = s.playlist.sel.iter().filter_map(|&i| all.get(i));
    let one = |c: &Clip| Span { from: c.position, to: c.end(), top: c.track, bottom: c.track };
    let first = one(sel.next()?);
    Some(sel.map(one).fold(first, |a, b| Span { from: a.from.min(b.from), to: a.to.max(b.to), top: a.top.min(b.top), bottom: a.bottom.max(b.bottom) }))
}

/// Where the next paste or split goes.
fn place(s: &State) -> u32 {
    s.lune.range.map_or(s.session.song_pos, |r| r.0)
}

/// Where the song plays, or its position while it does not.
fn head(s: &State) -> u32 {
    let t = &s.session.transport;
    if t.playing() && t.song() { t.tick().max(0.0) as u32 } else { s.session.song_pos }
}

/// The place goes to `t`; nothing is lit.
fn set_place(s: &mut State, t: u32) {
    s.lune.range = None;
    s.playlist.sel.clear();
    set_pos(s, t);
}

fn set_pos(s: &mut State, t: u32) {
    s.session.song_pos = t;
    if !s.session.transport.playing() {
        s.set_song_mode(true);
        crate::init::apply(&mut s.session);
    }
}

fn set_range(s: &mut State, a: u32, b: u32) {
    s.playlist.sel.clear();
    s.lune.range = (b > a).then_some((a, b));
    set_pos(s, a);
}

/// Tracks `a` to `b` are the selected ones; the first is the current one, its strip beside the timeline.
fn set_tracks(s: &mut State, a: u16, b: u16) {
    let (a, b) = (a.min(b).min(TRACKS - 1), a.max(b).min(TRACKS - 1));
    s.lune.tracks = (a, b);
    s.playlist.track = a;
    if let Heard::On(n) = crate::views::lune::heard(s, a) {
        crate::mixer::select(s, n, false);
    }
}

/// Clip `i` alone is selected, and lit over its whole length.
fn select_clip(s: &mut State, i: usize) {
    let Some(c) = clips(&s.session).get(i).copied() else { return };
    set_tracks(s, c.track, c.track);
    set_range(s, c.position, c.end());
    s.playlist.sel = vec![i];
}

/// After clips were dragged, the light follows them.
pub fn follow(s: &mut State) {
    if s.lune.range.is_some() && !s.playlist.sel.is_empty() {
        s.lune.range = None;
        if let Some(r) = selection(s) {
            (s.lune.range, s.lune.tracks, s.playlist.track) = (Some((r.from, r.to)), (r.top, r.bottom), r.top);
            set_pos(s, r.from);
        }
    }
}

// ---- the mouse ------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zone {
    /// A clip's name: the hand.
    Title,
    /// A clip's edge: the bracket.
    Edge,
    /// Its body, or the empty timeline: time.
    Time,
}

fn zone(s: &State, g: &PGeom, hit: Option<usize>, x: f32, y: f32) -> Zone {
    let Some(c) = hit.and_then(|i| clips(&s.session).get(i)) else { return Zone::Time };
    let r = g.clip_rect(c);
    if y < r.y + TITLE_H.min(r.h) {
        Zone::Title
    } else if pl::edge(r, x) != 0 {
        Zone::Edge
    } else {
        Zone::Time
    }
}

/// Whether the arranger is under Lune's one pointer: the others are picked in the EDIT bar.
fn pointer(s: &State) -> bool {
    s.lune.on && s.playlist.tool == PlTool::Select
}

/// The pointer's shape over the timeline.
pub fn cursor(app: &App) -> Option<Cursor> {
    let s = &app.state;
    let over = matches!(app.hover, Some(crate::app::Action::PlaylistArea)) && app.drag.is_none() || matches!(app.drag, Some(Drag::Pl(PlDrag::Span { .. })));
    if !pointer(s) || !over {
        return None;
    }
    let (x, y) = app.mouse;
    let g = PGeom::new(s, app.pl_grid()?);
    let hit = pl::clip_at(&s.session, &g, x, y);
    Some(match zone(s, &g, hit, x, y) {
        _ if app.drag.is_some() => Cursor::Text,
        _ if hit.is_some_and(|i| pl::handle_at(s, &g, i, x, y).is_some()) => Cursor::Default,
        Zone::Title => Cursor::Grab,
        Zone::Edge => Cursor::EwResize,
        Zone::Time => Cursor::Text,
    })
}

/// A press of Lune's pointer at the mouse. None: done here. Some: the arranger goes on as with its Draw tool on the
/// clip there (it moves or trims it) or on the empty timeline (it places a clip); with `true` a copy moves.
pub fn press(app: &mut App, g: &PGeom, hit: Option<usize>, right: bool) -> Option<bool> {
    let (x, y) = app.mouse;
    let (shift, alt) = (app.shift, app.alt);
    let s = &mut app.state;
    let zone = zone(s, g, hit, x, y);
    let (row, tick) = (g.track_at(y), pl::snap_down(s, g, g.tick_at(x).max(0.0), alt));
    if right {
        let lit = selection(s).is_some_and(|r| (r.top..=r.bottom).contains(&row) && r.from <= tick && tick < r.to);
        match hit {
            Some(i) if !lit && !s.playlist.sel.contains(&i) => select_clip(s, i),
            None if !lit => {
                set_tracks(s, row, row);
                set_place(s, tick);
            }
            _ => {}
        }
        let mut menu = hit.map_or(Popup { x, y, items: Vec::new(), sub: None, scroll: [0; 2] }, |i| pl::clip_menu(&s.session, i, x, y));
        let mut items = crate::lune_keys::edit_items(hit.is_some());
        items.append(&mut menu.items);
        s.playlist.popup = Some(Popup { items, ..menu });
        app.invalidate();
        return None;
    }
    let double = twice(s, x, y);
    s.lune.pressed = (!double).then_some((crate::anim::now(), x, y));
    match (zone, hit) {
        (Zone::Title | Zone::Edge, Some(i)) => {
            if !s.playlist.sel.contains(&i) || s.playlist.sel.len() == 1 {
                select_clip(s, i);
            }
            return Some(alt && zone == Zone::Title);
        }
        _ if alt => app.drag = Some(Drag::Pl(PlDrag::ZoomBox { x0: x, y0: y })),
        // Shift: the light reaches the mouse, from its far end.
        _ if shift => {
            let (a, b) = s.lune.range.unwrap_or((s.session.song_pos, s.session.song_pos));
            let from = if tick < a { b } else { a };
            let (top, bottom) = tracks(s);
            set_tracks(s, top.min(row), bottom.max(row));
            set_range(s, from.min(tick), from.max(tick));
            app.drag = Some(Drag::Pl(PlDrag::Span { t0: from, row: if row < top { bottom } else { top } }));
        }
        (_, None) if double => {
            set_tracks(s, row, row);
            set_place(s, tick);
            return Some(false);
        }
        _ => {
            set_tracks(s, row, row);
            set_place(s, tick);
            app.drag = Some(Drag::Pl(PlDrag::Span { t0: tick, row }));
        }
    }
    app.invalidate();
    None
}

/// Whether a press at (`x`, `y`) is the second one there.
pub fn twice(s: &State, x: f32, y: f32) -> bool {
    s.lune.pressed.is_some_and(|(t, px, py)| crate::anim::now().duration_since(t).as_millis() < 450 && (px - x).abs() < 4.0 && (py - y).abs() < 4.0)
}

/// The mouse moved with the button down since tick `t0` on track `row`: the light goes from there to it.
pub fn drag(s: &mut State, g: &PGeom, t0: u32, row: u16, (x, y): (f32, f32), free: bool) {
    let t = pl::snap_round(s, g, g.tick_at(x).max(0.0), free);
    let now = g.track_at(y);
    set_range(s, t0.min(t), t0.max(t));
    let top = row.min(now);
    (s.lune.tracks, s.playlist.track) = ((top, row.max(now)), top);
}

/// Alt+click: the zoom before the last one (Alt+drag zooms on a stretch).
pub fn zoom_back(s: &mut State) {
    let now = view(s);
    if let Some(back) = s.playlist.zoom_back.replace(now) {
        set_view(s, back);
    }
}

fn view(s: &State) -> (f32, f32, f32) {
    (s.playlist_bar_w, s.playlist_scroll.0, s.playlist_scroll.1)
}

fn set_view(s: &mut State, (bar_w, x, y): (f32, f32, f32)) {
    s.playlist_bar_w = bar_w;
    s.playlist_scroll = (x, y);
}

// ---- edits ----------------------------------------------------------------------------------------------------

/// The clips of the selection, cut at its edges. Inside an edit (`arr_edit`), or put back after.
fn cut_out(s: &mut State) -> Vec<usize> {
    let Some(r) = s.lune.range.and_then(|_| selection(s)) else { return s.playlist.sel.clone() };
    for t in [r.from, r.to] {
        ed::slice(&mut s.session, t, r.top, r.bottom);
    }
    inside(s, r)
}

fn inside(s: &State, r: Span) -> Vec<usize> {
    clips(&s.session).iter().enumerate().filter(|(_, c)| r.holds(c)).map(|(i, _)| i).collect()
}

/// The clips `r` touches.
pub fn under(s: &State, r: Span) -> Vec<usize> {
    clips(&s.session).iter().enumerate().filter(|(_, c)| r.crosses(c)).map(|(i, _)| i).collect()
}

/// The clips the light touches become the selected ones, whole.
pub fn take(s: &mut State) {
    if let Some(r) = s.lune.range.and_then(|_| selection(s)) {
        s.playlist.sel = under(s, r);
    }
}

/// One undo step: `f` on the clips of the selection, cut at its edges. A message when nothing is selected.
fn on_selection(app: &mut App, f: impl FnOnce(&mut State, Span, Vec<usize>)) -> Option<String> {
    let s = &mut app.state;
    let Some(r) = selection(s) else { return Some(NOTHING.into()) };
    arr_edit(s, ARRANGER_EDIT, |s| {
        let idx = cut_out(s);
        f(s, r, idx);
    });
    None
}

fn each(s: &mut State, idx: &[usize], mut f: impl FnMut(&mut Clip)) {
    let arr = arr_mut(&mut s.session);
    for &i in idx {
        if let Some(c) = arr.clips.get_mut(i) {
            f(c);
        }
    }
    s.session.dirty = true;
}

/// What lies on tracks `r.top` to `r.bottom` from tick `at` on moves by `by`.
fn ripple(s: &mut State, r: Span, at: u32, by: i64) {
    for c in &mut arr_mut(&mut s.session).clips {
        if r.on(c) && c.position >= at {
            c.position = (i64::from(c.position) + by).max(0) as u32;
        }
    }
    s.session.dirty = true;
}

pub fn copy(app: &mut App) -> Option<String> {
    let s = &mut app.state;
    let Some(r) = selection(s) else { return Some(NOTHING.into()) };
    // Cut for the copy only: the arrangement goes back as it was.
    let (before, dirty) = (clips(&s.session).to_vec(), s.session.dirty);
    let took: Vec<Clip> = cut_out(s).into_iter().filter_map(|i| clips(&s.session).get(i).copied()).collect();
    if !before.is_empty() {
        arr_mut(&mut s.session).clips = before;
    }
    s.session.dirty = dirty;
    s.playlist.clipboard.clone_from(&took);
    s.lune.copied = Some((r, took));
    None
}

/// Delete; with `close` what follows on the same tracks moves up to it.
pub fn clear(app: &mut App, close: bool) -> Option<String> {
    let said = on_selection(app, |s, r, idx| {
        s.playlist.sel.clone_from(&idx);
        pl::delete(s, idx);
        if close {
            ripple(s, r, r.to, -i64::from(r.len()));
        }
    });
    if said.is_none() && close {
        let at = place(&app.state);
        set_place(&mut app.state, at);
    }
    said
}

pub fn cut(app: &mut App, close: bool) -> Option<String> {
    copy(app).or_else(|| clear(app, close))
}

/// `took`, copied from `from`, at tick `at` from track `top` down: over what is there, or (`open`) with room made.
fn put(s: &mut State, from: Span, took: &[Clip], at: u32, top: u16, open: bool) {
    let into = Span { from: at, to: at + from.len(), top, bottom: (top + (from.bottom - from.top)).min(TRACKS - 1) };
    ed::slice(&mut s.session, into.from, into.top, into.bottom);
    if open {
        ripple(s, into, at, i64::from(from.len()));
    } else {
        ed::slice(&mut s.session, into.to, into.top, into.bottom);
        let under = inside(s, into);
        pl::remove(s, under);
    }
    let first = clips(&s.session).len();
    for c in took {
        let mut n = *c;
        n.position = at + (c.position - from.from);
        let t = (c.track - from.top + top).min(TRACKS - 1);
        n.track = if crate::track_links::fits(&s.session, c.source, t) { t } else { c.track };
        n.set_id(0);
        arr_mut(&mut s.session).clips.push(n);
    }
    ed::regroup_copies(&mut s.session, first);
    s.playlist.sel = (first..first + took.len()).collect();
    s.lune.range = Some((into.from, into.to));
    (s.lune.tracks, s.playlist.track) = ((into.top, into.bottom), into.top);
    s.session.dirty = true;
}

pub fn paste(app: &mut App, open: bool) -> Option<String> {
    let s = &mut app.state;
    let Some((from, took)) = s.lune.copied.clone() else { return Some("Nothing to paste: cut or copy first".into()) };
    let (at, top) = (place(s), tracks(s).0);
    arr_edit(s, ARRANGER_EDIT, |s| put(s, from, &took, at, top, open));
    None
}

/// The selection again, right after itself.
pub fn duplicate(app: &mut App, open: bool) -> Option<String> {
    let kept = app.state.lune.copied.take();
    let said = copy(app);
    let s = &mut app.state;
    if let Some((from, took)) = std::mem::replace(&mut s.lune.copied, kept) {
        arr_edit(s, ARRANGER_EDIT, |s| put(s, from, &took, from.to, from.top, open));
    }
    said
}

/// The selection's length of silence at its start, on its tracks.
pub fn insert_time(app: &mut App) -> Option<String> {
    let s = &mut app.state;
    let Some(r) = s.lune.range.and_then(|_| selection(s)) else { return Some("Select a stretch of time first".into()) };
    arr_edit(s, ARRANGER_EDIT, |s| {
        ed::slice(&mut s.session, r.from, r.top, r.bottom);
        ripple(s, r, r.from, i64::from(r.len()));
    });
    None
}

/// Muted, or heard again when all of it is muted.
pub fn mute(app: &mut App) -> Option<String> {
    on_selection(app, |s, _, idx| {
        let all = clips(&s.session);
        let on = idx.iter().filter_map(|&i| all.get(i)).any(|c| !c.muted);
        each(s, &idx, |c| c.muted = on);
    })
}

/// Cuts at the selection's edges; at the playhead when they cut nothing.
pub fn split(app: &mut App) -> Option<String> {
    let s = &mut app.state;
    let (top, bottom) = tracks(s);
    let at = head(s);
    let n = arr_edit(s, ARRANGER_EDIT, |s| {
        let n: usize = s.lune.range.map_or(0, |(a, b)| [a, b].iter().map(|&t| ed::slice(&mut s.session, t, top, bottom)).sum());
        if n > 0 { n } else { ed::slice(&mut s.session, at, top, bottom) }
    });
    if n == 0 {
        crate::history::unrecord(&mut s.session);
        return Some("Split: no clip there on the selected track".into());
    }
    None
}

/// The pieces of one clip that touch each other become one again.
pub fn heal(app: &mut App) -> Option<String> {
    let s = &mut app.state;
    let r = selection(s).unwrap_or_else(|| {
        let ((top, bottom), at) = (tracks(s), place(s));
        Span { from: at, to: at, top, bottom }
    });
    let n = arr_edit(s, ARRANGER_EDIT, |s| {
        let mut idx: Vec<usize> = clips(&s.session).iter().enumerate().filter(|(_, c)| r.on(c) && c.position <= r.to && c.end() >= r.from).map(|(i, _)| i).collect();
        idx.sort_by_key(|&i| (clips(&s.session)[i].track, clips(&s.session)[i].position));
        let mut gone = Vec::new();
        let mut kept: Option<usize> = None;
        for i in idx {
            match kept.and_then(|k| Some((k, joined(s, k, i)?))) {
                Some((k, c)) => {
                    arr_mut(&mut s.session).clips[k] = c;
                    gone.push(i);
                }
                None => kept = Some(i),
            }
        }
        gone.sort_unstable();
        let n = gone.len();
        pl::remove(s, gone);
        n
    });
    if n == 0 {
        crate::history::unrecord(&mut s.session);
        return Some("Heal: no two pieces of the same clip touch there".into());
    }
    None
}

/// Clips `a` and `b` as one, when `b` goes on where `a` stops.
fn joined(s: &State, a: usize, b: usize) -> Option<Clip> {
    let all = clips(&s.session);
    let (a, b) = (all[a], all[b]);
    if a.track != b.track || a.end() != b.position || a.source != b.source || a.muted != b.muted || a.reversed() != b.reversed() {
        return None;
    }
    let (wa, wb) = (ed::play_window(&s.session, &a), ed::play_window(&s.session, &b));
    // Two ticks of slack: a cut falls between two of the source's units.
    let slack = ed::to_src(&s.session, a.source, 2.0);
    let (gap, w) = if a.reversed() { (wa.0 - wb.1, (wb.0, wa.1)) } else { (wb.0 - wa.1, (wa.0, wb.1)) };
    if gap.abs() > slack {
        return None;
    }
    let mut c = a;
    c.length += b.length;
    c.window = Some(w);
    c.set_fade_out(b.stored_fade_out());
    Some(c)
}

/// Which part of the clips goes: before the place, after it, or both sides of the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trim {
    Start,
    End,
    Both,
}

pub fn trim(app: &mut App, what: Trim) -> Option<String> {
    let s = &mut app.state;
    let (top, bottom) = tracks(s);
    let r = match s.lune.range {
        Some((from, to)) => Span { from, to, top, bottom },
        None if what == Trim::Both => return Some("Select a stretch of time first".into()),
        // One tick either side: the clip under the place.
        None => Span { from: head(s), to: head(s) + 1, top, bottom },
    };
    let end = if s.lune.range.is_some() { r.to } else { r.from };
    arr_edit(s, ARRANGER_EDIT, |s| {
        let hit: Vec<usize> = clips(&s.session).iter().enumerate().filter(|(_, c)| r.crosses(c)).map(|(i, _)| i).collect();
        for i in hit {
            let c = clips(&s.session)[i];
            if what != Trim::End && c.position < r.from {
                ed::resize_left(&mut s.session, i, &c, i64::from(r.from - c.position));
            }
            let c = clips(&s.session)[i];
            if what != Trim::Start && c.end() > end && end > c.position {
                ed::resize_right(&mut s.session, i, &c, end - c.position);
            }
        }
    });
    None
}

/// Fades of the audio clips under the selection or the place: in up to it (`Start`), out from it (`End`), or over the
/// edges the selection covers (`Both`; two clips that meet in it cross there).
pub fn fade(app: &mut App, what: Trim) -> Option<String> {
    let s = &mut app.state;
    let (top, bottom) = tracks(s);
    let (from, to) = s.lune.range.unwrap_or((head(s), head(s)));
    let r = Span { from, to: to.max(from + 1), top, bottom };
    let ms = ed::fade_ms_per_tick(&s.session);
    let len = |a: u32, b: u32| Some(((f64::from(b.saturating_sub(a)) * ms) as f32, 0.0)).filter(|f| f.0 > 0.0);
    let n = arr_edit(s, ARRANGER_EDIT, |s| {
        let hit: Vec<usize> = clips(&s.session)
            .iter()
            .enumerate()
            .filter(|(_, c)| r.crosses(c) && ed::source_kind(&s.session, c.source) == ed::PickKind::Audio)
            .map(|(i, _)| i)
            .collect();
        let mut n = 0;
        each(s, &hit, |c| {
            let (fin, fout) = match what {
                Trim::Start => (len(c.position, to), None),
                Trim::End => (None, len(from, c.end())),
                Trim::Both => (len(c.position, to).filter(|_| from <= c.position && to < c.end()), len(from, c.end()).filter(|_| to >= c.end() && from > c.position)),
            };
            if fin.is_some() {
                c.set_fade_in(fin);
            }
            if fout.is_some() {
                c.set_fade_out(fout);
            }
            n += usize::from(fin.is_some() || fout.is_some());
        });
        n
    });
    if n == 0 {
        crate::history::unrecord(&mut s.session);
        return Some("Fade: light an audio clip's edge first (or put the place inside the clip)".into());
    }
    None
}

/// The steps the nudge keys move by, as parts of a bar of four beats (0: one tick).
pub const NUDGES: [(&str, u32); 8] = [("1 bar", 1), ("1/2", 2), ("1/4", 4), ("1/8", 8), ("1/16", 16), ("1/32", 32), ("1/64", 64), ("1 tick", 0)];

/// The step in use, in ticks.
pub fn nudge_ticks(s: &State) -> i64 {
    let whole = u32::from(s.session.project.ppq.max(4)) * 4;
    match NUDGES[s.lune.nudge].1 {
        0 => 1,
        1 => i64::from(s.session.project.bar_ticks().max(1)),
        n => i64::from((whole / n).max(1)),
    }
}

/// The selection moves by `d` ticks; with nothing selected, the place does.
pub fn nudge(app: &mut App, d: i64) -> Option<String> {
    let s = &mut app.state;
    let Some(r) = selection(s) else {
        let t = (i64::from(s.session.song_pos) + d).max(0) as u32;
        set_place(s, t);
        return None;
    };
    let d = d.max(-i64::from(r.from));
    let moved = |t: u32| (i64::from(t) + d) as u32;
    on_selection(app, |s, _, idx| each(s, &idx, |c| c.position = moved(c.position)));
    let s = &mut app.state;
    if s.lune.range.is_some() {
        s.lune.range = Some((moved(r.from), moved(r.to)));
        set_pos(s, moved(r.from));
    }
    None
}

/// What plays in the selected clips moves by `d` ticks; the clips stay.
pub fn nudge_content(app: &mut App, d: i64) -> Option<String> {
    on_selection(app, |s, _, idx| {
        for i in idx {
            let c = clips(&s.session)[i];
            ed::slip(&mut s.session, i, &c, d);
        }
    })
}

// ---- moving the place -----------------------------------------------------------------------------------------

/// Where a key takes the place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Bar,
    /// A clip's edge on the selected tracks.
    Edge,
    /// A clip's edge or a hit in an audio clip.
    Hit,
    Marker,
    /// The song's start or end.
    Limit,
}

/// The place goes to the next (`on`) or the previous `to`; with `reach` the light goes there from where it was.
pub fn go(app: &mut App, to: To, on: bool, reach: bool) -> Option<String> {
    let s = &mut app.state;
    let (a, b) = s.lune.range.unwrap_or((s.session.song_pos, s.session.song_pos));
    // The light's far end is what reaches on; its near end what reaches back.
    let now = if on && reach { b } else { a };
    let end = song_end(s);
    let (top, bottom) = tracks(s);
    let mine = |s: &State| clips(&s.session).iter().filter(|c| (top..=bottom).contains(&c.track)).copied().collect::<Vec<Clip>>();
    let marks: Vec<u32> = match to {
        To::Bar => {
            let bar = s.session.project.bar_ticks().max(1);
            vec![if on { (now / bar + 1) * bar } else { now.div_ceil(bar).max(1) * bar - bar }]
        }
        To::Edge => mine(s).iter().flat_map(|c| [c.position, c.end()]).collect(),
        To::Hit => mine(s).iter().flat_map(|c| [c.position, c.end()].into_iter().chain(hits(s, c))).collect(),
        To::Marker => ed::markers(&s.session).iter().map(|m| m.position).collect(),
        To::Limit => vec![if on { end } else { 0 }],
    };
    let t = if on { marks.into_iter().filter(|&t| t > now).min() } else { marks.into_iter().filter(|&t| t < now).max() };
    let Some(t) = t else { return None };
    if reach {
        let (a, b) = if on { (a, t) } else { (t, b) };
        set_range(s, a, b);
    } else {
        set_place(s, t);
    }
    show(app, t);
    None
}

pub fn song_end(s: &State) -> u32 {
    clips(&s.session).iter().map(Clip::end).max().unwrap_or(0)
}

/// The selection moves `d` tracks down (up when negative); with `reach` it covers that track too.
pub fn go_track(app: &mut App, d: i32, reach: bool) {
    let s = &mut app.state;
    let (a, b) = tracks(s);
    let to = |t: u16| (i32::from(t) + d).clamp(0, i32::from(TRACKS) - 1) as u16;
    let (a, b) = match (reach, d > 0) {
        (false, _) => (to(a), to(b)),
        (true, true) => (a, to(b)),
        (true, false) => (to(a), b),
    };
    s.playlist.sel.clear();
    set_tracks(s, a, b);
    reveal_track(app, if d > 0 { b } else { a });
}

/// Every track with a clip, or all of the song on them (`time`).
pub fn select_all(app: &mut App, time: bool) {
    let s = &mut app.state;
    let last = clips(&s.session).iter().map(|c| c.track).max().unwrap_or(0);
    let end = song_end(s);
    set_tracks(s, 0, last);
    if time {
        set_range(s, 0, end);
    }
}

/// The light starts (or ends) where the song plays now.
pub fn mark_head(app: &mut App, start: bool) {
    let s = &mut app.state;
    let t = head(s);
    let (a, b) = s.lune.range.unwrap_or((s.session.song_pos, s.session.song_pos));
    if start {
        set_range(s, t, b.max(t));
    } else {
        set_range(s, a.min(t), t);
    }
}

/// The hits of the audio clip `c`, in the song's ticks.
fn hits(s: &State, c: &Clip) -> Vec<u32> {
    let os_model::ClipSource::Channel(ch) = c.source else { return Vec::new() };
    if ed::source_kind(&s.session, c.source) != ed::PickKind::Audio || c.reversed() {
        return Vec::new();
    }
    let path = s.session.project.channel(ch).and_then(|c| c.sample_path.clone());
    let Some(w) = path.and_then(|p| s.session.samples.wave(&s.session.settings, &p)) else { return Vec::new() };
    let (w0, _) = ed::play_window(&s.session, c);
    let (rate, _) = ed::clip_rate(&s.session, c);
    let ms = 1000.0 * w.per as f64 / f64::from(w.rate.max(1));
    onsets(&w.peaks, ms).into_iter().map(|t| f64::from(c.position) + (t - w0) / rate.max(1e-9)).filter(|&t| t > f64::from(c.position) && t < f64::from(c.end())).map(|t| t as u32).collect()
}

/// Where the hits of a sound start (ms): its level rises by 8 dB from one 5 ms frame to the next, 50 ms after the last
/// one at least. `peaks`: the lowest and highest sample of each `ms` milliseconds.
fn onsets(peaks: &[(f32, f32)], ms: f64) -> Vec<f64> {
    let per = (5.0 / ms).round().max(1.0) as usize;
    let db: Vec<f32> = peaks.chunks(per).map(|c| 20.0 * c.iter().fold(1e-6f32, |m, p| m.max(-p.0).max(p.1)).log10()).collect();
    let gap = (50.0 / (ms * per as f64)).ceil() as usize;
    let mut out: Vec<usize> = Vec::new();
    for i in 1..db.len() {
        if db[i] > -40.0 && db[i] - db[i - 1] >= 8.0 && out.last().is_none_or(|&l| i >= l + gap) {
            out.push(i);
        }
    }
    out.into_iter().map(|i| i as f64 * ms * per as f64).collect()
}

// ---- the view -------------------------------------------------------------------------------------------------

fn bar_ticks(s: &State) -> f32 {
    f32::from(s.session.project.ppq.max(4)) * 4.0
}

/// Ticks `a` to `b` fill the timeline.
fn fit(app: &mut App, a: u32, b: u32) {
    let Some(w) = app.pl_grid().map(|g| g.w) else { return };
    let s = &mut app.state;
    let bar = bar_ticks(s);
    s.playlist_bar_w = (w * 0.94 / ((b.max(a + 1) - a) as f32 / bar)).clamp(4.0, 600.0);
    s.playlist_scroll.0 = (a as f32 / bar * s.playlist_bar_w - w * 0.03).max(0.0);
}

/// The view on the selection; again, the view as it was.
pub fn zoom_selection(app: &mut App) -> Option<String> {
    if let Some(back) = app.state.lune.zoomed.take() {
        set_view(&mut app.state, back);
        return None;
    }
    let Some(r) = selection(&app.state) else { return Some(NOTHING.into()) };
    app.state.lune.zoomed = Some(view(&app.state));
    fit(app, r.from, r.to);
    reveal_track(app, r.top);
    None
}

pub fn zoom_song(app: &mut App) {
    let end = song_end(&app.state).max(app.state.session.project.bar_ticks() * 4);
    let now = view(&app.state);
    app.state.playlist.zoom_back = Some(now);
    fit(app, 0, end);
}

/// Tick `t` comes in view, when it is not.
fn show(app: &mut App, t: u32) {
    if let Some(w) = app.pl_grid().map(|g| g.w) {
        let s = &mut app.state;
        let x = t as f32 / bar_ticks(s) * s.playlist_bar_w;
        if x < s.playlist_scroll.0 || x > s.playlist_scroll.0 + w - 8.0 {
            s.playlist_scroll.0 = (x - w * 0.3).max(0.0);
        }
    }
}

/// The view at the selection's start (or its end).
pub fn scroll_edge(app: &mut App, end: bool) {
    let Some(w) = app.pl_grid().map(|g| g.w) else { return };
    let s = &mut app.state;
    let t = selection(s).map_or(s.session.song_pos, |r| if end { r.to } else { r.from });
    let x = t as f32 / bar_ticks(s) * s.playlist_bar_w;
    s.playlist_scroll.0 = (x - w * if end { 0.9 } else { 0.1 }).max(0.0);
}

/// Track `t` comes in view.
pub fn reveal_track(app: &mut App, t: u16) {
    let Some(h) = app.pl_grid().map(|g| g.h) else { return };
    let s = &mut app.state;
    let rows = pl::Rows::new(s);
    let (y0, y1) = (rows.top(t), rows.top(t) + rows.height(t));
    s.playlist_scroll.1 = s.playlist_scroll.1.min(y0).max(y1 - h).max(0.0);
}

/// Track `t` alone is selected, and in view, where it is heard too.
pub fn go_to_track(app: &mut App, t: u16) {
    set_tracks(&mut app.state, t, t);
    app.state.raise(Win::Playlist);
    reveal_track(app, t);
    app.invalidate();
}

/// The tracks that have a name or a clip, for the list that finds one.
pub fn track_items(s: &State) -> Vec<PItem> {
    let used: std::collections::BTreeSet<u16> = clips(&s.session).iter().map(|c| c.track).collect();
    let named = |t: &u16| used.contains(t) || pl::track_info(&s.session, *t).is_some_and(|x| x.name.as_deref().is_some_and(|n| !n.is_empty()));
    std::iter::once(PItem::head("Go to track")).chain((0..TRACKS).filter(named).map(|t| PItem::new(format!("{}  {}", t + 1, ed::track_name(&s.session, t)), pl::Cmd::LuneTrack(t)))).collect()
}

/// The selection as the timeline draws it: its stretch lit on its tracks, or the place standing on them.
pub fn lit(s: &State, g: &PGeom) -> Option<(Rect, bool)> {
    if !s.lune.on {
        return None;
    }
    let (top, bottom) = tracks(s);
    let (y0, y1) = (g.y_of(top), g.y_of(bottom) + g.rows.height(bottom) - 3.0);
    Some(match s.lune.range {
        Some((a, b)) => (Rect::span(g.x_of(a as f32), g.x_of(b as f32), y0, y1), true),
        None => {
            let x = g.x_of(s.session.song_pos as f32);
            (Rect::span(x, x + 2.0, y0, y1), false)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_are_where_the_level_jumps() {
        // 1 ms peaks: silence, a hit at 100 ms that dies away, another at 300 ms.
        let level = |t: usize| match t {
            100..300 => 0.8 * 0.98f32.powi(t as i32 - 100),
            300.. => 0.9,
            _ => 0.0005,
        };
        let peaks: Vec<(f32, f32)> = (0..400).map(|t| (-level(t), level(t))).collect();
        assert_eq!(onsets(&peaks, 1.0), [100.0, 300.0]);
    }
}
