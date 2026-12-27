// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The playlist's tracks in the interface Studio, as FL Studio 2026 handles them (measured): each one's own height, the
//! divider under its header, and the lines of its menu.

use os_model::{ClipSource, PlaylistTrack, Rgb};

use crate::app::{App, State};
use crate::control::command::{color_text, Command, LockIn};
use crate::edit::playlist::{arr_mut, clips, group_track, is_group_track, source_name, track_info, track_name};
use crate::playlist::{arr_apply, snap, track_cmd, ARRANGER_EDIT, Cmd, Mark, PItem, ROW_MIN, TRACKS};

/// The tallest track.
pub const TALLEST: f32 = 600.0;

/// How tall track `tr` is among rows `row_h` tall: the pixels it is locked to, else its size's part of what a row has
/// over the smallest one (a size of 0).
pub fn height(tr: Option<&PlaylistTrack>, row_h: f32) -> f32 {
    let h = tr.map_or(row_h, |t| t.size_lock.map_or(ROW_MIN + t.size * (row_h - ROW_MIN), f32::from));
    snap(f64::from(h.clamp(ROW_MIN, TALLEST)))
}

/// The menu's lines about one track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TkCmd {
    /// The name box, its colours open.
    Name(bool),
    RandomColor,
    AutoName,
    AutoNameClips,
    Reset,
    /// Percent of the other tracks' height.
    Size(u16),
    SizeLock,
    AutoColorGroup,
    Source(ClipSource),
    LockContent,
    Consolidate,
}

/// Track `t`'s menu, in FL's order; `own`: what only ONIRIQUE Studio has.
pub fn items(s: &State, t: u16, own: Vec<PItem>) -> Vec<PItem> {
    let new = PlaylistTrack::new(u32::from(t) + 1);
    let tr = track_info(&s.session, t).unwrap_or(&new);
    let on = |label: &'static str, c: TkCmd| PItem::new(label, Cmd::Track(c, t));
    let when = |ok: bool, it: PItem| if ok { it } else { it.off() };
    let lead = group_track(&s.session, t).or_else(|| is_group_track(&s.session, t).then_some(t));
    let folded = lead.and_then(|g| track_info(&s.session, g)).is_some_and(|x| x.collapsed);
    let sizes = [33, 50, 100, 150, 200].map(|p| PItem::new(format!("{p}%"), Cmd::Track(TkCmd::Size(p), t)).mark(Mark::Radio((tr.size * 100.0).round() == f32::from(p))));
    let sources: Vec<PItem> = sources(s, t).into_iter().map(|src| PItem::new(source_name(&s.session, src), Cmd::Track(TkCmd::Source(src), t)).mark(Mark::Radio(crate::playlist::source(s) == src))).collect();
    let mut v = vec![
        on("Rename, color and icon...", TkCmd::Name(false)),
        on("Change color...", TkCmd::Name(true)),
        on("Random color", TkCmd::RandomColor),
        when(!sources.is_empty(), on("Auto name", TkCmd::AutoName)),
        when(!sources.is_empty(), on("Auto name clips", TkCmd::AutoNameClips)),
        on("Reset", TkCmd::Reset),
        PItem::sep(),
        PItem::sub("Track mode", crate::track_links_ui::mode_items(s, t, |m| Cmd::TrackMode(t, m))),
        PItem::sub("Performance settings", crate::playlist::perf_items(&s.session, t)),
        PItem::sep(),
        PItem::sub("Size", sizes.into()),
        on("Lock to this size", TkCmd::SizeLock).mark(Mark::Check(tr.size_lock.is_some())),
        PItem::sep(),
        when(t > 0 && !tr.grouped, PItem::new("Group with above track", Cmd::TrackGroup(t))),
        when(tr.grouped, PItem::new("Ungroup", Cmd::TrackGroup(t))),
        when(lead.is_some(), on("Auto color group", TkCmd::AutoColorGroup)),
        when(lead.is_some(), PItem::new("Collapse grouped tracks", Cmd::GroupCollapse(t))).mark(Mark::Check(folded)),
        PItem::sep(),
        when(!sources.is_empty(), PItem::sub("Current clip source", sources.clone())),
        on("Lock to content", TkCmd::LockContent).mark(Mark::Check(tr.clip_lock.is_some())),
        PItem::new("Merge pattern clips", Cmd::MergeTrack(t)),
        when(!sources.is_empty(), on("Consolidate track", TkCmd::Consolidate)),
        PItem::new("Mute all clips", Cmd::TrackMuteClips(t, true)),
        PItem::new("Unmute all clips", Cmd::TrackMuteClips(t, false)),
        PItem::sep(),
        PItem::new("Insert one", Cmd::TrackInsert(t)),
        PItem::new("Clone...", Cmd::CloneTrack(t)),
        PItem::new("Delete", Cmd::TrackDelete(t)),
        PItem::sep(),
        when(t > 0, PItem::new("Move up", Cmd::TrackUp(t))),
        when(t + 1 < TRACKS, PItem::new("Move down", Cmd::TrackDown(t))),
        PItem::head("ONIRIQUE"),
    ];
    v.extend(own);
    v
}

/// The sources of track `t`'s clips, in the order they are first heard.
fn sources(s: &State, t: u16) -> Vec<ClipSource> {
    let mut on: Vec<_> = clips(&s.session).iter().filter(|c| c.track == t).collect();
    on.sort_by_key(|c| c.position);
    let mut v = Vec::new();
    for c in on {
        if !v.contains(&c.source) {
            v.push(c.source);
        }
    }
    v
}

/// `src` as a command names it (`None`: no lock).
pub fn lock_in(p: &os_model::Project, src: Option<ClipSource>) -> LockIn {
    match src {
        Some(ClipSource::Pattern(n)) => LockIn { pattern: Some(n), channel: None },
        Some(ClipSource::Channel(i)) => LockIn { pattern: None, channel: p.channels.iter().find(|c| c.index == i).map(|c| c.id.0) },
        None => LockIn { pattern: None, channel: None },
    }
}

/// Names track `t` `text` (nothing, or the name it has by its place: none of its own).
pub fn rename(s: &mut State, t: u16, text: &str) -> Option<String> {
    let mut c = track_cmd(t);
    if let Command::SetPlaylistTrack { name, .. } = &mut c {
        *name = Some(if text == format!("Track {}", t + 1) { String::new() } else { text.to_string() });
    }
    arr_apply(s, ARRANGER_EDIT, vec![c])
}

/// The command that colours track `t` (`None`: its default).
fn color_cmd(s: &State, t: u16, c: Option<Rgb>) -> Command {
    let mut cmd = track_cmd(t);
    if let Command::SetPlaylistTrack { color, name, .. } = &mut cmd {
        *color = Some(color_text(c).unwrap_or_default());
        // FL writes the default name when a track is recoloured (flp playlist.md).
        if c.is_some() && track_info(&s.session, t).is_some_and(|x| x.name.is_none()) {
            *name = Some(format!("Track {}", t + 1));
        }
    }
    cmd
}

pub fn recolor(s: &mut State, t: u16, c: Option<Rgb>) -> Option<String> {
    let cmd = color_cmd(s, t, c);
    arr_apply(s, ARRANGER_EDIT, vec![cmd])
}

/// Track `t`'s height as a command: its size, or the pixels it is locked to.
fn size_cmd(t: u16, v: f32, lock: Option<u16>) -> Command {
    let mut c = track_cmd(t);
    if let Command::SetPlaylistTrack { size, size_lock, .. } = &mut c {
        (*size, *size_lock) = (Some(v), Some(lock.unwrap_or(0)));
    }
    c
}

pub fn run(app: &mut App, c: TkCmd, t: u16) -> Option<String> {
    let s = &mut app.state;
    let own = track_info(&s.session, t).cloned().unwrap_or_else(|| PlaylistTrack::new(u32::from(t) + 1));
    crate::control_ui::settle_ids(s);
    match c {
        TkCmd::Name(colours) => {
            crate::rack::open_box(s, crate::rack::RBox::PlTrack(t), crate::patterns::box_at_mouse(app.mouse));
            if let Some(b) = s.pat_ui.name_box.as_mut() {
                b.palette = colours;
            }
            None
        }
        TkCmd::RandomColor => recolor(s, t, Some(crate::edit::rack::random_color_of(u64::from(t)))),
        TkCmd::AutoName => {
            // The first pattern clip's name and colour, or the first clip's on a track without one.
            let all = sources(s, t);
            let src = *all.iter().find(|x| matches!(x, ClipSource::Pattern(_))).or(all.first())?;
            let color = crate::edit::playlist::clip_tint(&s.session, src).or_else(|| crate::edit::playlist::source_color(&s.session, src));
            let mut cmd = color_cmd(s, t, color);
            if let Command::SetPlaylistTrack { name, .. } = &mut cmd {
                *name = Some(source_name(&s.session, src));
            }
            arr_apply(s, ARRANGER_EDIT, vec![cmd])
        }
        TkCmd::AutoNameClips => {
            let (name, color) = (Some(track_name(&s.session, t)), color_text(own.color));
            let p = &s.session.project;
            let cmds = sources(s, t)
                .into_iter()
                .filter_map(|src| match src {
                    ClipSource::Pattern(n) => p.pattern(n).map(|p| Command::SetPattern { pattern: p.id.0, name: name.clone(), color: color.clone(), length: None }),
                    ClipSource::Channel(ch) => p.channels.iter().find(|c| c.index == ch).map(|c| {
                        let mut cmd = Command::set_channel(c.id.0);
                        if let Command::SetChannel { name: n, color: k, .. } = &mut cmd {
                            (*n, *k) = (name.clone(), color.clone());
                        }
                        cmd
                    }),
                })
                .collect();
            arr_apply(s, "Auto name clips", cmds)
        }
        TkCmd::Reset => {
            let mut cmd = track_cmd(t);
            if let Command::SetPlaylistTrack { name, color, .. } = &mut cmd {
                (*name, *color) = (Some(String::new()), Some(String::new()));
            }
            arr_apply(s, ARRANGER_EDIT, vec![cmd])
        }
        TkCmd::Size(p) => arr_apply(s, "Track height", vec![size_cmd(t, f32::from(p) / 100.0, None)]),
        TkCmd::SizeLock => {
            let lock = own.size_lock.is_none().then(|| height(Some(&own), s.playlist.row_h).round() as u16);
            arr_apply(s, "Track height", vec![size_cmd(t, own.size, lock)])
        }
        TkCmd::AutoColorGroup => {
            let (a, b) = crate::playlist::group_span(s, t)?;
            let cmds = (a..=b).map(|x| color_cmd(s, x, own.color)).collect();
            arr_apply(s, ARRANGER_EDIT, cmds)
        }
        TkCmd::Source(src) => {
            s.playlist.picker = crate::edit::playlist::source_kind(&s.session, src);
            crate::playlist::pick_source(s, src);
            if own.clip_lock.is_some() { lock(s, t, Some(src)) } else { None }
        }
        TkCmd::LockContent => {
            let to = own.clip_lock.is_none().then(|| s.session.project.arrangement().and_then(|a| a.content(t)).unwrap_or_else(|| crate::playlist::source(s)));
            lock(s, t, to)
        }
        TkCmd::Consolidate => {
            s.playlist.range = None;
            s.playlist.sel = clips(&s.session).iter().enumerate().filter(|(_, c)| c.track == t && !c.muted).map(|(i, _)| i).collect();
            crate::playlist::run(app, Cmd::Consolidate)
        }
    }
}

fn lock(s: &mut State, t: u16, src: Option<ClipSource>) -> Option<String> {
    let mut c = track_cmd(t);
    if let Command::SetPlaylistTrack { clip_lock, .. } = &mut c {
        *clip_lock = Some(lock_in(&s.session.project, src));
    }
    arr_apply(s, ARRANGER_EDIT, vec![c])
}

impl App {
    /// The divider under track `t`'s header pressed: held to drag; Alt gives the track the others' height back.
    pub fn track_foot(&mut self, t: u16) {
        let was = track_info(&self.state.session, t).cloned().unwrap_or_else(|| PlaylistTrack::new(u32::from(t) + 1));
        if self.alt {
            self.state.message = arr_apply(&mut self.state, "Track height", vec![size_cmd(t, 1.0, None)]);
            return self.invalidate();
        }
        self.drag = Some(crate::app::Drag::TrackFoot { t, y0: self.mouse.1, was: Box::new(was) });
    }

    /// The held divider moved: the track is as tall as it says; past its top, the track joins the one above, or leaves
    /// its group.
    pub fn track_foot_drag(&mut self, t: u16, y0: f32, was: &PlaylistTrack) {
        let s = &mut self.state;
        let row_h = s.playlist.row_h;
        let h = height(Some(was), row_h) + self.mouse.1 - y0;
        let past = h < 0.0 && t > 0;
        let tr = &mut arr_mut(&mut s.session).tracks[usize::from(t)];
        (tr.grouped, tr.size, tr.size_lock) = (was.grouped != past, was.size, was.size_lock);
        let h = h.clamp(ROW_MIN, TALLEST);
        if !past && was.size_lock.is_some() {
            tr.size_lock = Some(h.round() as u16);
        } else if !past && row_h > ROW_MIN {
            tr.size = ((h - ROW_MIN) / (row_h - ROW_MIN)).min(PlaylistTrack::SIZE_MAX);
        }
        let said = tr.size_lock.map_or_else(|| format!("{:.0}%", tr.size * 100.0), |px| format!("{px} px"));
        self.hint = format!("{}: {said}", track_name(&self.state.session, t)).into();
        self.invalidate();
    }

    /// The divider let go: what the drag made of the track is one undo step.
    pub fn track_foot_drop(&mut self, t: u16, was: PlaylistTrack) {
        let s = &mut self.state;
        let now = std::mem::replace(&mut arr_mut(&mut s.session).tracks[usize::from(t)], was.clone());
        if now != was {
            let mut c = size_cmd(t, now.size, now.size_lock);
            if let Command::SetPlaylistTrack { grouped, .. } = &mut c {
                *grouped = Some(now.grouped);
            }
            s.message = arr_apply(s, "Track height", vec![c]);
        }
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Action;
    use crate::playlist::{Rows, ROW_H};

    fn press(a: &mut App, what: &Action) -> (f32, f32) {
        a.state.hide(crate::app::Win::ChannelRack);
        a.paint(&mut os_ui::Canvas::new(1920, 1080, 1.0).unwrap(), None);
        let r = a.hits.iter().find(|h| h.action == *what).expect("shown").rect;
        a.mouse_move(r.x + 9.0, r.cy());
        a.mouse_down();
        (r.x + 9.0, r.cy())
    }

    /// The divider under a header: its own track alone grows, by what FL shows for the same drag (319 % at 70 px down
    /// a 48 px row); past the top it joins the track above, and again leaves it; Alt+click puts the height back. One
    /// undo step each.
    #[test]
    fn the_divider_sizes_groups_and_resets_a_track() {
        let mut a = App::new(None);
        a.state.playlist.row_h = ROW_H;
        let tr = |a: &App, t: u16| track_info(&a.state.session, t).cloned().unwrap_or_else(|| PlaylistTrack::new(u32::from(t) + 1));
        let (x, y) = press(&mut a, &Action::PlFoot(2));
        a.mouse_move(x, y + 30.0);
        a.mouse_move(x, y + 70.0);
        assert_eq!(a.hint, "Track 3: 319%");
        a.mouse_up();
        let rows = Rows::new(&a.state);
        assert_eq!((rows.height(1), rows.height(2), rows.height(3)), (ROW_H, ROW_H + 70.0, ROW_H));
        // The others' height scales it too, a locked one keeps its pixels.
        run(&mut a, TkCmd::SizeLock, 1);
        a.state.playlist.row_h = 80.0;
        let rows = Rows::new(&a.state);
        assert_eq!((rows.height(1), rows.height(2)), (ROW_H, 16.0 + 64.0 * 102.0 / 32.0));
        a.state.playlist.row_h = ROW_H;
        crate::playlist::run(&mut a, Cmd::Undo);
        crate::playlist::run(&mut a, Cmd::Undo);
        assert_eq!((tr(&a, 1).size_lock, tr(&a, 2).size), (None, 1.0), "a step each");
        // Up past the top, twice: in the group, out of it, the height as it was.
        for grouped in [true, false] {
            let (x, y) = press(&mut a, &Action::PlFoot(2));
            a.mouse_move(x, y - 40.0);
            assert_eq!((tr(&a, 2).grouped, tr(&a, 2).size), (!grouped, 0.0), "the smallest first");
            a.mouse_move(x, y - 60.0);
            a.mouse_up();
            assert_eq!((tr(&a, 2).grouped, tr(&a, 2).size), (grouped, 1.0));
        }
        run(&mut a, TkCmd::Size(200), 2);
        assert_eq!(Rows::new(&a.state).height(2), 80.0);
        a.alt = true;
        press(&mut a, &Action::PlFoot(2));
        a.mouse_up();
        assert_eq!(tr(&a, 2).size, 1.0);
        // The first track has none above it.
        a.alt = false;
        let (x, y) = press(&mut a, &Action::PlFoot(0));
        a.mouse_move(x, y - 90.0);
        a.mouse_up();
        assert_eq!((tr(&a, 0).grouped, tr(&a, 0).size), (false, 0.0));
        // Lune keeps heights of its own.
        a.state.lune.on = true;
        assert_eq!(Rows::new(&a.state).height(0), ROW_H);
    }

    /// The menu's own lines, and a light locked by Shift+click.
    #[test]
    fn the_menu_names_locks_and_colours() {
        let mut a = App::new(None);
        let red = Rgb::new(200, 40, 40);
        let one = ClipSource::Pattern(1);
        a.state.session.project.get_mut().patterns[0].name = Some("Drums".into());
        arr_mut(&mut a.state.session).clips = vec![os_model::Clip::new(0, 384, 1, one), os_model::Clip::new(384, 384, 1, one)];
        let tr = |a: &App, t: u16| track_info(&a.state.session, t).cloned().unwrap();
        run(&mut a, TkCmd::AutoName, 1);
        assert_eq!(tr(&a, 1).name.as_deref(), Some("Drums"));
        run(&mut a, TkCmd::LockContent, 1);
        assert_eq!(tr(&a, 1).clip_lock, Some(one));
        run(&mut a, TkCmd::LockContent, 1);
        assert_eq!(tr(&a, 1).clip_lock, None);
        rename(&mut a.state, 1, "Kicks");
        recolor(&mut a.state, 1, Some(red));
        run(&mut a, TkCmd::AutoNameClips, 1);
        let p = &a.state.session.project.patterns[0];
        assert_eq!((p.name.as_deref(), p.color), (Some("Kicks"), Some(red)));
        crate::playlist::run(&mut a, Cmd::TrackGroup(2));
        run(&mut a, TkCmd::AutoColorGroup, 1);
        assert_eq!(tr(&a, 2).color, Some(red));
        run(&mut a, TkCmd::Reset, 1);
        assert_eq!((tr(&a, 1).name, tr(&a, 1).color), (None, None));
        // Locked: neither its own click nor another's solo changes it.
        a.shift = true;
        crate::playlist::press_led(&mut a, 3, false);
        a.shift = false;
        crate::playlist::press_led(&mut a, 3, false);
        crate::playlist::press_led(&mut a, 0, true);
        assert_eq!([0, 1, 3].map(|t| tr(&a, t).enabled), [true, false, true]);
        crate::playlist::press_led(&mut a, 0, true);
        assert!(tr(&a, 1).enabled, "the solo ends as before");
    }
}
