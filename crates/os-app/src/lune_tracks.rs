// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! What the interface Lune does with whole tracks, as LUNA does: a track's versions, its freeze, the groups of the
//! console, the headphone mixes; and with audio clips: the silences taken out, each written to its own file.

use crate::app::{Action, App, State};
use crate::control::command::Command;
use crate::edit::playlist as ed;
use crate::edit::versions::{Op, FROZEN};
use crate::knobs::KnobId;
use crate::lune::{Lane, Source};
use crate::lune_edit as le;
use crate::mixer as mx;
use crate::playlist::{self as pl, clips, track_name, track_on, Cmd, EditTarget, Mark, PItem, Part, Popup, Render};
use os_model::{AutoPoint, ChannelKind, Clip, ClipSource, LuneStrip, MixerTrack, Versions};
/// `TCmd::Freeze`: the whole of the track.
pub const ALL: u8 = LuneStrip::ALL;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum TCmd {
    /// Playlist track `.0`: its version of that name is shown, a new one (`true`: a copy of the shown one), the next or
    /// the one before, the shown one's name, the shown one gone.
    Show(u16, String),
    New(u16, bool),
    Step(u16, bool),
    Rename(u16),
    Delete(u16),
    /// Its mixer track rendered up to there (`LuneStrip::frozen`), or live again.
    Freeze(u16, u8),
    /// Its mixer track rendered to a new track, for good.
    Bounce(u16),
    /// The selected strips in a group of their own, or out of it.
    Group,
    /// Playlist tracks `.0` gone, and mixer tracks `.1` with those only they were heard through.
    DeleteTracks(Vec<u16>, Vec<u16>),
    /// The selected tracks under a new one that folds them.
    Folder,
    /// What a bounce does with its source.
    Source(crate::lune::Source),
    /// What track `.0` shows.
    Lane(u16, crate::lune::Lane),
    /// The height of every track (px).
    Heights(u16),
    /// One console on all of these strips.
    Console(Vec<u16>, u8),
    /// What a click on that does.
    Do(Box<Action>),
    /// The nudge's step, a place in `lune_edit::NUDGES`.
    Nudge(usize),
    /// So many new audio tracks, each with a mixer track of its own.
    NewAudio(u8),
    /// A file for the selected track, at the place.
    ImportAudio,
    /// A new headphone mix; the levels of the mix copied to the one on track `.0`; the device's output pair for it.
    NewCue,
    CopyToCue(u16),
    /// The passages of the selected audio clips under this level (dB) go.
    Strip(i32),
    /// The selected clips, each to its own file.
    ExportClips,
    /// The bars played before and after a recording.
    Roll(u8),
    /// The loudspeakers' correction: on or off, its file, none.
    Correct(crate::lune::Ears),
    CorrectionFile(crate::lune::Ears),
    NoCorrection(crate::lune::Ears),
}

pub fn run(app: &mut App, c: TCmd) -> Option<String> {
    let s = &mut app.state;
    match c {
        TCmd::Show(t, name) => version(s, t, vec![(Op::Show, name)]),
        TCmd::New(t, copy) => {
            let name = next_name(versions(s, t));
            version(s, t, vec![(if copy { Op::Copy } else { Op::New }, name)])
        }
        TCmd::Step(t, on) => {
            let all = names(versions(s, t));
            let now = all.iter().position(|n| *n == shown(versions(s, t))).unwrap_or(0);
            let to = if on { now + 1 } else { now + all.len() - 1 } % all.len();
            if all.len() < 2 {
                return Some("This track has one version only".into());
            }
            version(s, t, vec![(Op::Show, all[to].clone())]).or_else(|| Some(format!("{}: {}", track_name(&app.state.session, t), all[to])))
        }
        TCmd::Rename(t) => {
            if frozen(s, t) {
                return Some(FROZEN_FIRST.into());
            }
            let at = app.mouse;
            pl::start_edit(&mut app.state, EditTarget::VersionName(t), at);
            None
        }
        TCmd::Delete(t) => {
            let all = names(versions(s, t));
            let now = shown(versions(s, t)).to_string();
            let Some(to) = all.iter().rev().skip_while(|n| **n != now).nth(1).or_else(|| all.iter().find(|n| **n != now)) else {
                return Some("This track has one version only".into());
            };
            version(s, t, vec![(Op::Show, to.clone()), (Op::Delete, now)])
        }
        TCmd::Freeze(t, to) => Some(if frozen(s, t) { thaw(s, t) } else { freeze(app, t, to, None) }),
        TCmd::Bounce(t) => bounce(app, vec![t], None),
        TCmd::DeleteTracks(rows, strips) => delete_tracks(s, &rows, strips),
        TCmd::Folder => folder(s),
        TCmd::Source(to) => {
            s.lune.source = to;
            s.lune.keep();
            None
        }
        TCmd::Lane(t, l) => {
            show_lane(app, t, l);
            None
        }
        TCmd::Console(strips, kind) => mx::set_analog(s, strips, true, kind),
        TCmd::Do(a) => {
            app.act(*a);
            None
        }
        TCmd::Nudge(i) => {
            s.lune.nudge = i;
            None
        }
        TCmd::NewAudio(n) => {
            for _ in 0..n {
                let Some(t) = crate::track_links::new_track(&s.session) else { return Some("No free track in the arranger".into()) };
                if let Some(said) = pl::run(app, Cmd::TrackMode(t, crate::track_links::Mode::NewAudio)) {
                    app.state.message = Some(said);
                }
                le::go_to_track(app, t);
                return if n > 1 { run(app, TCmd::NewAudio(n - 1)) } else { None };
            }
            None
        }
        TCmd::ImportAudio => {
            let dlg = crate::filedlg::FileDlg::new(crate::filedlg::Mode::Open, "Import audio", "audio", crate::dialog::Then::ImportAudio).filter("Audio", &["wav", "mp3", "flac", "ogg", "aif", "aiff", "m4a"]);
            app.file_dialog(dlg);
            None
        }
        TCmd::Heights(h) => {
            s.playlist.row_h = f32::from(h);
            s.lune.heights.clear();
            None
        }
        TCmd::Group => group(s),
        TCmd::NewCue => Some(new_cue(s)),
        TCmd::CopyToCue(n) => copy_to_cue(s, n),
        TCmd::Strip(db) => strip_silence(app, db),
        TCmd::ExportClips => Some(export_clips(app)),
        TCmd::Roll(n) => {
            s.lune.roll = n;
            s.lune.keep();
            Some(if n == 0 { "Pre-roll off".into() } else { format!("Pre-roll and post-roll: {n} bar{}", if n == 1 { "" } else { "s" }) })
        }
        TCmd::Correct(e) => {
            let on = (s.lune.correct != Some(e)).then_some(e);
            app.lune_correct(on);
            None
        }
        TCmd::CorrectionFile(e) => {
            app.lune_correction_file(e);
            None
        }
        TCmd::NoCorrection(e) => {
            app.lune_no_correction(e);
            None
        }
    }
}

// ---- versions -------------------------------------------------------------------------------------------------

// The shown version of a frozen track is named "Frozen 2: Version 1": the tracks frozen together have the same number.
const FROZEN_FIRST: &str = "This track is frozen: unfreeze it first";

fn versions(s: &State, t: u16) -> &Versions {
    static ONE: Versions = Versions { now: String::new(), kept: Vec::new() };
    pl::track_info(&s.session, t).map_or(&ONE, |i| &i.versions)
}

fn shown(v: &Versions) -> &str {
    if v.now.is_empty() { "Version 1" } else { &v.now }
}

pub fn frozen(s: &State, t: u16) -> bool {
    versions(s, t).now.starts_with(FROZEN)
}

/// What playlist track `t`'s header says of its versions.
pub fn label(s: &State, t: u16) -> String {
    shown(versions(s, t)).to_string()
}

/// A track's versions in the order of their names, "Version 10" after "Version 9".
fn names(v: &Versions) -> Vec<String> {
    let mut all: Vec<String> = v.kept.iter().map(|k| k.0.clone()).chain([shown(v).to_string()]).collect();
    all.sort_by_key(|n| {
        let head = n.trim_end_matches(|c: char| c.is_ascii_digit());
        (head.to_string(), n[head.len()..].parse::<u64>().unwrap_or(0))
    });
    all
}

fn next_name(v: &Versions) -> String {
    let all = names(v);
    (all.len() + 1..).map(|k| format!("Version {k}")).find(|n| !all.contains(n)).unwrap_or_default()
}

/// Every step of `steps` on track `t`, as one undo step.
fn version(s: &mut State, t: u16, steps: Vec<(Op, String)>) -> Option<String> {
    if frozen(s, t) {
        return Some(FROZEN_FIRST.into());
    }
    let c = steps.into_iter().map(|(change, name)| Command::TrackVersion { track: t + 1, change, name }).collect();
    crate::control_ui::command(s, "Track version", None, c).err()
}

/// A new version (`copy`: of the shown one) on each of `rows`, one undo step.
pub fn new_versions(s: &mut State, rows: &[u16], copy: bool) -> Option<String> {
    let c: Vec<Command> = rows.iter().filter(|&&t| !frozen(s, t)).map(|&t| Command::TrackVersion { track: t + 1, change: if copy { Op::Copy } else { Op::New }, name: next_name(versions(s, t)) }).collect();
    let n = c.len();
    if n == 0 {
        return Some(FROZEN_FIRST.into());
    }
    let said = crate::control_ui::command(s, "Track version", None, c).err();
    said.or_else(|| Some(if n == 1 { label(s, rows[0]) } else { format!("New version on {n} tracks") }))
}

/// The tracks with a clip or a name.
pub fn used(s: &State) -> Vec<u16> {
    let with: std::collections::BTreeSet<u16> = clips(&s.session).iter().map(|c| c.track).collect();
    (0..pl::TRACKS).filter(|t| with.contains(t) || pl::track_info(&s.session, *t).is_some_and(|x| x.name.as_deref().is_some_and(|n| !n.is_empty()))).collect()
}

/// The mixer tracks the selected tracks are heard through; on the `console`, the selected strips.
pub fn strips(s: &State, console: bool) -> Vec<u16> {
    if console {
        return mx::selected(s);
    }
    let (a, b) = le::tracks(s);
    let mut v: Vec<u16> = crate::lune::heard(s, &(a..=b).collect::<Vec<_>>()).into_iter().filter_map(|h| if let crate::lune::Heard::On(n) = h { Some(n) } else { None }).collect();
    v.sort_unstable();
    v.dedup();
    if v.is_empty() { vec![s.selected_mixer] } else { v }
}

/// The selected playlist tracks; on the `console`, those the selected strips are heard on.
pub fn rows(s: &State, console: bool) -> Vec<u16> {
    let (a, b) = le::tracks(s);
    if !console {
        return (a..=b).collect();
    }
    let (rows, on) = (used(s), mx::selected(s));
    let heard = crate::lune::heard(s, &rows);
    rows.into_iter().zip(heard).filter(|(_, h)| matches!(h, crate::lune::Heard::On(n) if on.contains(n))).map(|(t, _)| t).collect()
}

/// `rows` go, with their clips, and mixer tracks `strips` and those that nothing else plays into.
fn delete_tracks(s: &mut State, rows: &[u16], mut strips: Vec<u16>) -> Option<String> {
    let through = |s: &State, on: bool| -> Vec<u16> { clips(&s.session).iter().filter(|c| rows.contains(&c.track) == on).flat_map(|c| through(s, c)).collect() };
    let (mine, others) = (through(s, true), through(s, false));
    strips.extend(mine.into_iter().filter(|n| !others.contains(n) && !s.session.project.mixer.iter().any(|m| m.index != *n && m.routes.contains(n))));
    strips.retain(|&n| n != 0);
    strips.sort_unstable();
    strips.dedup();
    mx::track_ids(s);
    s.playlist.hover_clip = None;
    let mut down = rows.to_vec();
    down.sort_unstable_by(|a, b| b.cmp(a));
    let mut c: Vec<Command> = down.iter().map(|&t| Command::DeletePlaylistTrack { track: t + 1 }).collect();
    let tracks: Vec<u32> = strips.iter().filter_map(|&n| mx::id_of(s, n)).collect();
    if !tracks.is_empty() {
        c.push(Command::RemoveTracks { tracks });
    }
    if c.is_empty() {
        return Some("The master track can't be deleted".into());
    }
    if let Err(e) = crate::control_ui::command(s, "Delete tracks", None, c) {
        return Some(e);
    }
    down.iter().for_each(|&t| s.lune.rows_moved(t, -1));
    s.playlist.sel.clear();
    None
}

/// A new track above the selected ones, their folder: its arrow folds them.
fn folder(s: &mut State) -> Option<String> {
    let (a, b) = le::tracks(s);
    if b + 1 >= pl::TRACKS {
        return Some("No free track in the arranger".into());
    }
    let k = 1 + (0..pl::TRACKS).filter(|&t| pl::track_info(&s.session, t).and_then(|i| i.name.as_deref()).is_some_and(|n| n.starts_with("Folder "))).count();
    let mut c = vec![Command::InsertPlaylistTrack { at: a + 1 }, row_of(a, Some(format!("Folder {k}")), None)];
    c.extend((a + 1..=b + 1).map(|t| {
        let mut c = Command::set_playlist_track(t + 1);
        if let Command::SetPlaylistTrack { grouped, .. } = &mut c {
            *grouped = Some(true);
        }
        c
    }));
    if let Err(e) = crate::control_ui::command(s, "New folder", None, c) {
        return Some(e);
    }
    s.lune.rows_moved(a, 1);
    s.lune.tracks = (a, b + 1);
    None
}

// ---- lanes ----------------------------------------------------------------------------------------------------

/// The control of a mixer track that automation clip `c` moves, when a track can show it.
fn lane_of(s: &State, c: &Clip) -> Option<Lane> {
    use os_model::target::{decode, Target};
    let ClipSource::Channel(n) = c.source else { return None };
    let a = s.session.project.automation(n)?;
    a.targets.iter().find_map(|&t| match decode(t) {
        Target::MixerVolume(_) => Some(Lane::Volume),
        Target::MixerPan(_) => Some(Lane::Pan),
        Target::MixerSeparation(_) => Some(Lane::Width),
        _ => None,
    })
}

/// The clips that their tracks' views (`Lune::lane`) leave out, and those they dim: a track showing its clips has the
/// automation that lies over them out of the way, one showing a control has that control's alone, over its clips.
pub fn out_of_view(s: &State) -> (Vec<usize>, Vec<usize>) {
    let (mut away, mut behind) = (Vec::new(), Vec::new());
    if !s.lune.on {
        return (away, behind);
    }
    let all = clips(&s.session);
    let auto = |c: &Clip| is_automation(&s.session.project, c);
    for (i, c) in all.iter().enumerate() {
        let shows = s.lune.lane(c.track);
        if !auto(c) {
            if shows != Lane::Clips {
                behind.push(i);
            }
            continue;
        }
        let out = match lane_of(s, c) {
            Some(own) if shows == Lane::Clips => own != Lane::Clips && all.iter().any(|o| o.track == c.track && o.position < c.end() && o.end() > c.position && !auto(o)),
            own => shows != Lane::Clips && own != Some(shows),
        };
        if out {
            away.push(i);
        }
    }
    (away, behind)
}

/// Track `t` shows `l`: a control without automation yet gets its own, flat, over the whole song.
pub fn show_lane(app: &mut App, t: u16, l: Lane) {
    app.state.lune.set_lane(t, l);
    if l != Lane::Clips && lane_clip(app, t, l).is_none() {
        app.state.lune.set_lane(t, Lane::Clips);
        app.state.message = Some("This track has no mixer track of its own".into());
    }
}

/// The automation clip of `l` on track `t`, made when there is none; with the control's level now.
fn lane_clip(app: &mut App, t: u16, l: Lane) -> Option<(usize, f64)> {
    let crate::lune::Heard::On(n) = crate::lune::heard(&app.state, &[t])[0] else { return None };
    let (target, name, now) = app.automation_target(&l.control(n)?)?;
    let find = |s: &State| {
        let auto = |c: &Clip| matches!(c.source, ClipSource::Channel(ch) if s.session.project.automation(ch).is_some_and(|a| a.targets.contains(&target)));
        clips(&s.session).iter().position(|c| c.track == t && auto(c))
    };
    let s = &mut app.state;
    if find(s).is_none() {
        let end = le::song_end(s).max(s.session.project.bar_ticks() * 4);
        pl::create_automation_at(s, target, &name, now, (0, end, t));
    }
    Some((find(s)?, now))
}

/// The level each selected track's control (that of its view, else its volume) has now, written over the lit stretch;
/// `trim`: the automation there moves by as much as the control did since.
pub fn write_value(app: &mut App, trim: bool) -> Option<String> {
    let Some((a, b)) = app.state.lune.range else { return Some("Select a stretch of time first".into()) };
    let mut n = 0;
    for t in rows(&app.state, false) {
        let l = match app.state.lune.lane(t) {
            Lane::Clips => Lane::Volume,
            l => l,
        };
        let Some((i, now)) = lane_clip(app, t, l) else { continue };
        let s = &mut app.state;
        s.lune.set_lane(t, l);
        let c = clips(&s.session)[i];
        let ClipSource::Channel(ch) = c.source else { continue };
        let ppq = f64::from(s.session.project.ppq.max(1));
        let from = pl::window(&s.session, &c).0;
        let beat = |tick: u32| from + (f64::from(tick) - f64::from(c.position)) / ppq;
        pl::auto_begin(s, ch, "Write automation");
        if let Some(points) = s.session.project.automation(ch).map(|au| over_stretch(&au.points, beat(a).max(0.0), beat(b), 1.0 / ppq, now, trim)) {
            ed::put_points(&mut s.session, ch, points);
        }
        n += usize::from(pl::auto_commit(s));
    }
    Some(match n {
        0 => "Nothing changed: no track with a mixer track of its own there".into(),
        n => format!("Automation written on {n} tracks"),
    })
}

/// `points` with `now` from beat `a` to `b`, or moved there so that `a` is at `now`; as they were outside, `step` away.
fn over_stretch(points: &[AutoPoint], a: f64, b: f64, step: f64, now: f64, trim: bool) -> Vec<AutoPoint> {
    let at = |x: f64| os_model::curve::value_at(points, x).unwrap_or(now);
    let by = now - at(a);
    let point = |beat: f64, value: f64| AutoPoint { id: os_model::Id::NONE, beat, value: value.clamp(0.0, 1.0), tension: 0.0, mode: os_model::AutoMode::Single, flag: 2 };
    let new = |x: f64| if trim { at(x) + by } else { now };
    let mut out: Vec<AutoPoint> = points.iter().filter(|p| p.beat < a - step).copied().collect();
    if a > step {
        out.push(point(a - step, at(a - step)));
    }
    out.push(point(a, new(a)));
    if trim {
        out.extend(points.iter().filter(|p| p.beat > a && p.beat < b).map(|p| AutoPoint { value: (p.value + by).clamp(0.0, 1.0), ..*p }));
    }
    out.push(point(b, new(b)));
    out.push(point(b + step, at(b + step)));
    out.extend(points.iter().filter(|p| p.beat > b + step).copied());
    out
}

/// The name typed for track `t`'s shown version.
pub fn rename(s: &mut State, t: u16, name: &str) {
    if name.trim() != shown(versions(s, t)) {
        s.message = version(s, t, vec![(Op::Rename, name.into())]);
    }
}

/// Whether the track menu has them: in Lune, and in Studio for a track that already has versions or is frozen.
pub fn in_menu(s: &State, t: u16) -> bool {
    s.lune.on || !versions(s, t).kept.is_empty()
}

/// Track `t`'s versions and its freeze.
pub fn version_items(s: &State, t: u16) -> Vec<PItem> {
    let of = |c: TCmd| Cmd::Lune(c);
    let v = versions(s, t);
    let mut items = vec![PItem::head("Version")];
    let still = frozen(s, t);
    for n in names(v) {
        let on = n == shown(v);
        let it = PItem::new(n.clone(), of(TCmd::Show(t, n))).mark(Mark::Radio(on));
        items.push(if still && !on { it.off() } else { it });
    }
    items.push(PItem::sep());
    let more = [
        PItem::new("New version", of(TCmd::New(t, false))).key(crate::lune_keys::of("New Version For Selected Tracks")),
        PItem::new("Duplicate the version", of(TCmd::New(t, true))).key(crate::lune_keys::of("Duplicate Version For Selected Tracks")),
        PItem::new("Rename...", of(TCmd::Rename(t))),
        PItem::new("Delete this version", of(TCmd::Delete(t))),
    ];
    items.extend(more.into_iter().map(|i| if still { i.off() } else { i }));
    items.push(PItem::sep());
    items.extend(freeze_items(s, t).split_off(1));
    items
}

/// The same for the header's menu in Lune, its versions in lists as in LUNA.
pub fn version_subs(s: &State, t: u16) -> Vec<PItem> {
    let v = versions(s, t);
    let still = frozen(s, t);
    let each = |cmd: fn(u16, String) -> TCmd| -> Vec<PItem> { names(v).into_iter().map(|n| PItem::new(n.clone(), Cmd::Lune(cmd(t, n.clone()))).mark(Mark::Radio(n == shown(v)))).collect() };
    let of = |label: &'static str, c: TCmd| PItem::new(label, Cmd::Lune(c)).own();
    let items = vec![
        of("New Version", TCmd::New(t, false)).key(crate::lune_keys::of("New Version For Selected Tracks")),
        of("Duplicate Version", TCmd::New(t, true)).key(crate::lune_keys::of("Duplicate Version For Selected Tracks")),
        PItem::sub("Select Version", each(TCmd::Show)).own(),
        of("Rename Version...", TCmd::Rename(t)),
        of("Delete Version", TCmd::Delete(t)),
    ];
    items.into_iter().map(|i| if still { i.off() } else { i }).collect()
}

/// How far track `t` can be frozen: its instrument alone, up to one of its effects, all of it; and its bounce.
pub fn freeze_items(s: &State, t: u16) -> Vec<PItem> {
    let still = frozen(s, t);
    let of = |to: u8| Cmd::Lune(TCmd::Freeze(t, to));
    let mut items = vec![PItem::head("Freeze"), PItem::new(if still { "Unfreeze" } else { "Freeze" }, of(ALL)).key(crate::lune_keys::of("Freeze"))];
    if let (false, crate::lune::Heard::On(n)) = (still, crate::lune::heard(s, &[t])[0]) {
        let mut to = Vec::new();
        if clips(&s.session).iter().any(|c| c.track == t && matches!(c.source, ClipSource::Pattern(_))) {
            to.push(PItem::new("The instrument only", of(LuneStrip::INSTRUMENT)));
        }
        if mx::track(&s.session, n).is_some_and(|m| m.lune.tape != 0 || m.lune.sum != 0) {
            to.push(PItem::new("Its tape and console", of(3)));
        }
        // shortcut: up to slot 61, the most the project's file has room for.
        to.extend((0..61u8).filter_map(|k| Some(PItem::new(format!("{}. {}", k + 1, mx::slot_name(&s.session, n, k)?), of(4 + k)))));
        if !to.is_empty() {
            items.push(PItem::sub("Freeze up to", to));
        }
    }
    items.push(PItem::new("Bounce to a new track", Cmd::Lune(TCmd::Bounce(t))));
    items
}

/// Under it, a render is silent.
const QUIET: i32 = -96;

// ---- freeze ---------------------------------------------------------------------------------------------------

/// The mixer tracks clip `c` is heard through.
fn through(s: &State, c: &Clip) -> Vec<u16> {
    let p = &s.session.project;
    let of = |n: u16| p.channel(n).into_iter().flat_map(|c| {
        let kids: &[u16] = if c.kind == ChannelKind::Layer { &c.layer_children } else { &[] };
        (c.kind != ChannelKind::Automation).then_some(c.mixer_track).into_iter().chain(kids.iter().filter_map(|&k| p.channel(k)).map(|c| c.mixer_track))
    });
    let mut out: Vec<u16> = match c.source {
        ClipSource::Channel(n) => of(n).collect(),
        ClipSource::Pattern(n) => {
            let mut chs: Vec<u16> = p.pattern(n).into_iter().flat_map(|p| p.notes.iter().map(|n| n.channel)).collect();
            chs.sort_unstable();
            chs.dedup();
            chs.into_iter().flat_map(of).collect()
        }
    };
    out.sort_unstable();
    out.dedup();
    out
}

fn is_automation(p: &os_model::Project, c: &Clip) -> bool {
    matches!(c.source, ClipSource::Channel(n) if p.channel(n).is_some_and(|c| c.kind == ChannelKind::Automation))
}

/// The mixer track of playlist track `t` rendered with its instruments, machines and effects, from every playlist track
/// it plays: the render goes on `t` as a version of its own, the mixer track keeps its fader, its sends and what comes
/// after `depth` (`LuneStrip::frozen`). With `depth` 0 it goes on a track of its own ([`bounce_place`]), of `range` alone when
/// it is given.
fn freeze(app: &mut App, t: u16, depth: u8, range: Option<(u32, u32)>) -> String {
    if app.state.session.export.is_some() {
        return "Freeze: another render is running".into();
    }
    let s = &app.state;
    let ses = &s.session;
    let mine: Vec<(u16, Vec<u16>)> = clips(ses).iter().filter(|c| !is_automation(&ses.project, c)).map(|c| (c.track, through(s, c))).collect();
    let mut to: Vec<u16> = mine.iter().filter(|c| c.0 == t).flat_map(|c| c.1.clone()).collect();
    to.sort_unstable();
    to.dedup();
    let n = match to[..] {
        [] => return "Freeze: this track plays nothing".into(),
        [0] => return "Freeze: this track goes straight to the master: give it a mixer track of its own first".into(),
        [n] => n,
        _ => return "Freeze: this track plays through several mixer tracks".into(),
    };
    let name = mx::name(ses, n);
    let sent = |level: fn(f64) -> bool| ses.project.mixer.iter().any(|m| m.index != n && m.routes.contains(&n) && level(m.send_levels.iter().find(|l| l.0 == n).map_or(0.8, |l| l.1)));
    if sent(|v| v > 0.0) {
        return format!("Freeze: other mixer tracks go through {name}: freeze those");
    }
    let mut rows = vec![t];
    for (row, to) in mine.iter().filter(|c| c.1.contains(&n)) {
        if to.len() > 1 {
            return format!("Freeze: {} plays through {name} and others", track_name(ses, *row));
        }
        if !track_on(ses, *row) {
            return format!("Freeze: {} is muted: unmute it first", track_name(ses, *row));
        }
        if !rows.contains(row) {
            rows.push(*row);
        }
    }
    let end = range.map_or_else(|| clips(ses).iter().filter(|c| rows.contains(&c.track)).map(Clip::end).max().unwrap_or(1), |r| r.1);

    let mut own: Vec<u32> = [Action::Fader(n), Action::Knob(KnobId::MixPan(n)), Action::Knob(KnobId::MixSep(n))].iter().filter_map(|a| app.automation_target(a)).map(|x| x.0).collect();
    // What stays live is not in the render, nor what moves it.
    let (machines, slots, eq) = LuneStrip { frozen: if depth == 0 { ALL } else { depth }, ..LuneStrip::default() }.done();
    // A plugin that plays the clips itself (ARA) is in the render: it reads their files, not what comes in.
    if ses.plugins.hosted.iter().any(|(&k, h)| h.ara.is_some() && crate::plugins::fx_of(k).is_some_and(|(m, k)| m == n && usize::from(k) >= slots)) {
        return format!("Freeze: an ARA plugin plays the clips of {name}: freeze through it");
    }
    {
        use os_model::target;
        own.extend((slots..os_model::SLOTS).flat_map(|k| [target::SLOT_ON, target::SLOT_MIX].map(|id| target::slot(n, k as u8, id))));
        if !eq {
            own.extend((0..3).flat_map(|b| [target::EQ_GAIN, target::EQ_FREQ, target::EQ_WIDTH].map(|id| target::mixer(n, id + b))));
        }
    }
    let mut p = crate::rack::play_project(s);
    for a in &mut p.automations {
        a.targets.retain(|t| !own.contains(t));
    }
    // What a slot listens to (a sidechain) plays too, unheard.
    let keyed = sent(|v| v <= 0.0);
    let keep: Vec<bool> = clips(ses).iter().map(|c| keyed || rows.contains(&c.track) || is_automation(&ses.project, c)).collect();
    if let Some(a) = p.arrangement_mut() {
        let mut k = keep.iter();
        a.clips.retain(|_| k.next().copied().unwrap_or(false));
    }
    p.main_volume = None;
    for m in &mut p.mixer {
        if m.index == 0 {
            *m = MixerTrack { id: m.id, ..MixerTrack::new(0) };
        } else if m.index == n {
            (m.enabled, m.volume, m.pan, m.stereo_separation, m.polarity, m.swap) = (true, None, None, None, false, false);
            (m.routes, m.send_levels, m.audio_in, m.audio_out) = (vec![0], Vec::new(), -1, -1);
            m.slot_on[slots..].fill(false);
            if !machines {
                (m.lune.tape, m.lune.sum) = (0, 0);
            }
            if !eq {
                m.eq = os_model::EQ_DEFAULT;
            }
        } else {
            m.routes.retain(|&r| r != 0);
        }
    }
    let dir = pl::render_dir(s);
    let file = match std::fs::create_dir_all(&dir).and_then(|()| pl::claim_render(&dir, if depth == 0 { "Bounce" } else { "Frozen" })) {
        Ok(f) => f,
        Err(e) => return format!("Freeze: {e}"),
    };
    let stem = file.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut job = pl::render_job(s, &dir, &stem, end, range.is_none());
    if let Some((a, b)) = range {
        job.span = Some((u64::from(a), u64::from(b)));
    }
    app.playlist_render = Some(Render::Freeze { rows, mixer: n, file, to: depth });
    app.start_export_of(job, p, true);
    format!("{} {name}...", if depth == 0 { "Bouncing" } else { "Freezing" })
}

/// The render of mixer track `n` is done: it takes the place of what `rows` played, in clips around its silences.
pub fn freeze_place(s: &mut State, rows: &[u16], n: u16, file: &std::path::Path, to: u8) -> String {
    let path = file.to_string_lossy().into_owned();
    if s.session.samples.wave(&s.session.settings, &path).is_none() {
        return format!("Freeze: could not read back {}", file.display());
    }
    if mx::track(&s.session, n).is_none() {
        return "Freeze: its mixer track is gone".into();
    }
    let k = (1..).find(|k| !(0..pl::TRACKS).any(|t| versions(s, t).now.starts_with(&format!("{FROZEN}{k}: ")))).unwrap_or(1);
    let now: Vec<(u16, String)> = rows.iter().map(|&t| (t, format!("{FROZEN}{k}: {}", shown(versions(s, t))))).collect();
    crate::control_ui::edit(s, "Freeze", crate::control::command::Region::Project, |s| {
        for (t, name) in &now {
            if let Err(e) = crate::edit::versions::change(&mut s.session, *t, Op::New, name) {
                return format!("Freeze: {e}");
            }
        }
        if let Some(i) = ed::add_audio_clip_on(&mut s.session, &path, rows[0], 0, Some(n), None) {
            let c = clips(&s.session)[i];
            if let Some(parts) = loud(s, &c, QUIET) {
                cut(s, c, &parts);
            }
        }
        if let Some(m) = crate::edit::mixer::track_mut(&mut s.session, n) {
            m.lune.frozen = to;
        }
        crate::edit::mixer::changed(&mut s.session);
        format!("{} is frozen", mx::name(&s.session, n))
    })
}

/// Each of `rows` that plays (in `range`, when given) rendered to a new track, one after another; those heard through
/// one mixer track go together. `Lune::source` says what becomes of them.
pub fn bounce(app: &mut App, mut rows: Vec<u16>, range: Option<(u32, u32)>) -> Option<String> {
    let s = &mut app.state;
    if s.session.export.is_some() {
        return Some("Bounce: another render is running".into());
    }
    rows.retain(|&t| clips(&s.session).iter().any(|c| c.track == t && !is_automation(&s.session.project, c) && range.is_none_or(|(a, b)| c.position < b && c.end() > a)));
    if rows.is_empty() {
        return Some("Bounce: these tracks play nothing there".into());
    }
    rows.reverse();
    s.lune.bounces = (rows, range);
    next_bounce(app)
}

/// The next track of `bounce`; none when there is none left.
pub fn next_bounce(app: &mut App) -> Option<String> {
    let mut said = None;
    while let Some(t) = app.state.lune.bounces.0.pop() {
        let range = app.state.lune.bounces.1;
        said = Some(freeze(app, t, 0, range));
        if app.playlist_render.is_some() {
            break;
        }
    }
    said
}

/// The render of all of mixer track `n` but its fader is done: it goes on a playlist track and a mixer track of its own,
/// with the same fader and the same ways out, and `Lune::source` says what becomes of `rows`.
pub fn bounce_place(s: &mut State, rows: &[u16], n: u16, file: &std::path::Path) -> String {
    let path = file.to_string_lossy().into_owned();
    if s.session.samples.wave(&s.session.settings, &path).is_none() {
        return format!("Bounce: could not read back {}", file.display());
    }
    let Some(row) = crate::track_links::new_track(&s.session) else { return "Bounce: no free track in the arranger".into() };
    mx::track_ids(s);
    let Some(m) = mx::track(&s.session, n).cloned() else { return "Bounce: its mixer track is gone".into() };
    let name = format!("{} bounce", mx::name(&s.session, n));
    let level = |d: u16| m.send_levels.iter().find(|l| l.0 == d).map_or(0.8, |l| l.1);
    let sends: Vec<(u32, f64)> = m.routes.iter().filter_map(|&d| Some((mx::id_of(s, d)?, level(d)))).collect();
    let master = mx::id_of(s, 0);
    let (queue, range) = std::mem::take(&mut s.lune.bounces);
    s.lune.bounces = (queue.into_iter().filter(|t| !rows.contains(t)).collect(), range);
    let source = s.lune.source;
    let was = mx::id_of(s, n);
    let (title, mut mine) = (name.clone(), rows.to_vec());
    mine.sort_unstable_by(|a, b| b.cmp(a));
    let gone = mine.clone();
    let then = move |_: &State, r: &[serde_json::Value]| {
        let id = r.first().and_then(|v| v["track"].as_u64()).unwrap_or(0) as u32;
        let mut set = Command::set_track(id);
        if let Command::SetTrack { name, volume, pan, stereo, audio_out, .. } = &mut set {
            (*name, *volume, *pan, *stereo, *audio_out) = (Some(title.clone()), m.volume, m.pan, m.stereo_separation, Some(m.audio_out));
        }
        let mut c = vec![set, Command::AddAudioClip { path, track: row + 1, position: range.map_or(0, |r| r.0), mixer: Some(id) }, row_of(row, Some(title), None)];
        c.extend(master.filter(|d| !sends.iter().any(|s| s.0 == *d)).map(|to| Command::SetSend { from: id, to, level: None }));
        c.extend(sends.into_iter().map(|(to, v)| Command::SetSend { from: id, to, level: Some(v) }));
        match source {
            Source::Archive => c.extend(mine.into_iter().map(|t| row_of(t, None, Some(false)))),
            Source::Delete => {
                c.extend(mine.into_iter().map(|t| Command::DeletePlaylistTrack { track: t + 1 }));
                c.extend(was.map(|id| Command::RemoveTracks { tracks: vec![id] }));
            }
            Source::Keep => {}
        }
        c
    };
    match crate::control_ui::command_then(s, "Bounce", vec![Command::AddTrack { at: None }], then) {
        Ok(_) if source == Source::Delete => {
            gone.iter().for_each(|&t| s.lune.rows_moved(t, -1));
            format!("{name}: in place of what it was made from")
        }
        Ok(_) if source == Source::Archive => format!("{name}: on track {}, what it was made from is muted", row + 1),
        Ok(_) => format!("{name}: on track {}", row + 1),
        Err(e) => format!("Bounce: {e}"),
    }
}

/// The tracks frozen with `t` play live again; the render's clip and channel go.
fn thaw(s: &mut State, t: u16) -> String {
    let Some((tag, _)) = versions(s, t).now.split_once(": ").map(|(a, b)| (format!("{a}: "), b)) else { return String::new() };
    mx::track_ids(s);
    let rows: Vec<u16> = (0..pl::TRACKS).filter(|&t| versions(s, t).now.starts_with(&tag)).collect();
    let mut c = Vec::new();
    for &t in &rows {
        let now = versions(s, t).now.clone();
        c.push(Command::TrackVersion { track: t + 1, change: Op::Show, name: now[tag.len()..].to_string() });
        c.push(Command::TrackVersion { track: t + 1, change: Op::Delete, name: now });
    }
    let p = &s.session.project;
    // The render's channel; and every mixer track no other frozen track plays through, should the render be gone.
    let audio = |c: &Clip| match c.source {
        ClipSource::Channel(n) => p.channel(n).filter(|c| c.kind == ChannelKind::AudioClip),
        ClipSource::Pattern(_) => None,
    };
    let mut renders: Vec<u32> = clips(&s.session).iter().filter(|c| rows.contains(&c.track)).filter_map(audio).map(|ch| ch.id.0).collect();
    renders.sort_unstable();
    renders.dedup();
    c.extend(renders.into_iter().map(|channel| Command::DeleteChannel { channel }));
    let still: Vec<u16> = clips(&s.session).iter().filter(|c| !rows.contains(&c.track) && frozen(s, c.track)).filter_map(audio).map(|ch| ch.mixer_track).collect();
    let live: Vec<&MixerTrack> = p.mixer.iter().filter(|m| m.lune.frozen != 0 && !still.contains(&m.index)).collect();
    let name = live.first().map_or_else(|| track_name(&s.session, t), |m| mx::name(&s.session, m.index));
    c.extend(live.iter().map(|m| lune_of(m.id.0, |l| l.frozen = Some(0))));
    match crate::control_ui::command(s, "Unfreeze", None, c) {
        Ok(_) => format!("{name} plays live again"),
        Err(e) => format!("Unfreeze: {e}"),
    }
}

/// Playlist track `t` named `name`, and on or off.
fn row_of(t: u16, title: Option<String>, on: Option<bool>) -> Command {
    let mut c = Command::set_playlist_track(t + 1);
    if let Command::SetPlaylistTrack { name, enabled, .. } = &mut c {
        (*name, *enabled) = (title, on);
    }
    c
}

/// What of a `Command::SetLune` this file sets.
#[derive(Default)]
struct Set {
    frozen: Option<u8>,
    cue: Option<bool>,
    group: Option<u8>,
}

fn lune_of(track: u32, f: impl FnOnce(&mut Set)) -> Command {
    let mut l = Set::default();
    f(&mut l);
    Command::SetLune { track, tape: None, tape_drive: None, sum: None, sum_drive: None, frozen: l.frozen, cue: l.cue, group: l.group }
}

// ---- groups ---------------------------------------------------------------------------------------------------

/// A group's letter.
pub fn letter(g: u8) -> Option<char> {
    (1..=26).contains(&g).then(|| char::from(b'a' + g - 1))
}

/// The other strips a click on strip `n` selects with it.
pub fn mates(s: &State, n: u16) -> Vec<u16> {
    let m = &s.session.project.mixer;
    let g = m.iter().find(|m| m.index == n).map_or(0, |m| m.lune.group);
    if !s.lune.on || g == 0 || !crate::enable_groups::on() {
        return Vec::new();
    }
    m.iter().filter(|m| m.lune.group == g).map(|m| m.index).collect()
}

fn group(s: &mut State) -> Option<String> {
    mx::track_ids(s);
    let sel: Vec<u16> = mx::selected(s).into_iter().filter(|&n| n != 0).collect();
    let of = |n: u16| mx::track(&s.session, n).map_or(0, |m| m.lune.group);
    let g = match sel.first().map(|&n| of(n)) {
        Some(g) if g != 0 && sel.iter().all(|&n| of(n) == g) => 0,
        _ if sel.len() < 2 => return Some("Group: select several tracks first (Ctrl+click)".into()),
        _ => (1..=26).find(|g| !s.session.project.mixer.iter().any(|m| m.lune.group == *g))?,
    };
    let c = sel.iter().filter_map(|&n| mx::id_of(s, n)).map(|id| lune_of(id, |l| l.group = Some(g))).collect();
    let said = crate::control_ui::command(s, "Group", None, c).err();
    said.or_else(|| Some(letter(g).map_or("Ungrouped".to_string(), |l| format!("Group {l}: {} tracks", sel.len()))))
}

// ---- headphone mixes ------------------------------------------------------------------------------------------

/// The mixer tracks something plays into: what a headphone mix is made of.
fn sources(s: &State) -> Vec<(u16, f64)> {
    let p = &s.session.project;
    let plays = |m: &MixerTrack| m.audio_in >= 0 || p.channels.iter().any(|c| c.kind != ChannelKind::Automation && c.mixer_track == m.index);
    p.mixer.iter().filter(|m| m.index != 0 && m.index <= mx::inserts(&s.session) && !m.lune.cue && plays(m)).map(|m| (m.index, m.volume.unwrap_or(0.8))).collect()
}

/// A mixer track of its own that every source sends to before its fader, at the level it has in the mix, and that goes
/// to the next output pair of the device, never to the master.
fn new_cue(s: &mut State) -> String {
    let from = sources(s);
    let k = 1 + s.session.project.mixer.iter().filter(|m| m.lune.cue).count();
    let pairs = mx::output_choices(crate::device::last().as_ref());
    let out = pairs.get(k).cloned();
    mx::track_ids(s);
    let ids: Vec<(u32, f64)> = from.iter().filter_map(|&(n, v)| Some((mx::id_of(s, n)?, v))).collect();
    let master = mx::id_of(s, 0);
    let name = format!("Cue {k}");
    let (title, pair) = (name.clone(), out.as_ref().map_or(-1, |o| o.0));
    let then = move |_: &State, r: &[serde_json::Value]| {
        let id = r.first().and_then(|v| v["track"].as_u64()).unwrap_or(0) as u32;
        let mut set = Command::set_track(id);
        if let Command::SetTrack { name, audio_out, .. } = &mut set {
            (*name, *audio_out) = (Some(title), Some(pair));
        }
        let mut c = vec![set, lune_of(id, |l| l.cue = Some(true))];
        c.extend(master.map(|m| Command::SetSend { from: id, to: m, level: None }));
        c.extend(ids.into_iter().map(|(from, v)| Command::SetSend { from, to: id, level: Some(v) }));
        c
    };
    if let Err(e) = crate::control_ui::command_then(s, "New cue mix", vec![Command::AddTrack { at: None }], then) {
        return format!("Cue mix: {e}");
    }
    let n = mx::inserts(&s.session);
    mx::select(s, n, false);
    match out {
        Some((_, o)) => format!("{name}: {} tracks, to {o}", from.len()),
        None => format!("{name}: {} tracks. The audio device has no other output pair: choose where it goes in its OUTPUT", from.len()),
    }
}

fn copy_to_cue(s: &mut State, cue: u16) -> Option<String> {
    mx::track_ids(s);
    let to = mx::id_of(s, cue)?;
    let c = sources(s).into_iter().filter_map(|(n, v)| Some(Command::SetSend { from: mx::id_of(s, n)?, to, level: Some(v) })).collect();
    crate::control_ui::command(s, "Copy the mix to the cue", None, c).err()
}

/// The menu of a headphone mix's output: the device's pairs, then the mix's levels copied to it.
pub fn cue_items(s: &State, n: u16) -> Vec<PItem> {
    let now = mx::track(&s.session, n).map_or(-1, |m| m.audio_out);
    let mut items = vec![PItem::head("Headphones on")];
    let mut pairs = mx::output_choices(crate::device::last().as_ref());
    pairs.push((-1, "(none)".into()));
    items.extend(pairs.into_iter().map(|(v, name)| PItem::new(name, Cmd::Mixer(mx::MCmd::Output(n, v))).mark(Mark::Radio(v == now))));
    items.extend([PItem::sep(), PItem::new("Copy the mix to it", Cmd::Lune(TCmd::CopyToCue(n)))]);
    items
}

// ---- clips ----------------------------------------------------------------------------------------------------

/// The levels under which `TCmd::Strip` takes a passage for silence.
pub const FLOORS: [i32; 4] = [-60, -50, -40, -30];

/// Every selected audio clip cut around what it plays above `db`: 20 ms kept before, 120 ms after, and no gap under
/// 250 ms opened.
fn strip_silence(app: &mut App, db: i32) -> Option<String> {
    let s = &mut app.state;
    le::take(s);
    let mut gone = 0;
    let found: Vec<(u32, Vec<(u32, u32)>)> = {
        pl::clip_ids(s);
        s.playlist.sel.iter().filter_map(|&i| clips(&s.session).get(i)).filter_map(|c| Some((c.id.0, loud(s, c, db)?))).collect()
    };
    if found.is_empty() {
        return Some("Strip silence: select audio clips first".into());
    }
    let before = clips(&s.session).len();
    pl::arr_edit(s, "Strip silence", |s| {
        for (id, parts) in found {
            let Some(c) = clips(&s.session).iter().find(|c| c.id.0 == id).copied() else { continue };
            gone += cut(s, c, &parts);
        }
    });
    app.state.playlist.sel.clear();
    if gone == 0 {
        if clips(&app.state.session).len() == before {
            crate::history::unrecord(&mut app.state.session);
        }
        return Some(format!("Strip silence: nothing under {db} dB there"));
    }
    Some(format!("Strip silence: {gone} silence{} taken out", if gone == 1 { "" } else { "s" }))
}

/// Clip `c` cut around `parts`, the rest gone: how many pieces.
fn cut(s: &mut State, c: Clip, parts: &[(u32, u32)]) -> usize {
    for t in parts.iter().flat_map(|p| [p.0, p.1]).filter(|&t| t > c.position && t < c.end()) {
        ed::slice(&mut s.session, t, c.track, c.track);
    }
    let all = clips(&s.session);
    let quiet: Vec<usize> = (0..all.len())
        .filter(|&i| {
            let p = &all[i];
            p.track == c.track && p.source == c.source && p.position >= c.position && p.end() <= c.end() && !parts.iter().any(|x| p.position < x.1 && p.end() > x.0)
        })
        .collect();
    let gone = quiet.len();
    pl::remove(s, quiet);
    gone
}

/// Where audio clip `c` plays above `db`, in ticks. None: not an audio clip played forwards.
fn loud(s: &State, c: &Clip, db: i32) -> Option<Vec<(u32, u32)>> {
    let ClipSource::Channel(ch) = c.source else { return None };
    if ed::source_kind(&s.session, c.source) != ed::PickKind::Audio || c.reversed() {
        return None;
    }
    let path = s.session.project.channel(ch)?.sample_path.clone()?;
    let w = s.session.samples.wave(&s.session.settings, &path)?;
    let (w0, _) = ed::play_window(&s.session, c);
    let (rate, _) = ed::clip_rate(&s.session, c);
    let ms = 1000.0 * w.per as f64 / f64::from(w.rate.max(1));
    let tick = |t: f64| (f64::from(c.position) + (t - w0) / rate.max(1e-9)).round().clamp(f64::from(c.position), f64::from(c.end())) as u32;
    Some(passages(&w.peaks, ms, db).into_iter().map(|(a, b)| (tick(a), tick(b))).filter(|p| p.1 > p.0).collect())
}

/// The passages (ms) of a sound over `db`. `peaks`: the lowest and highest sample of each `ms` milliseconds.
fn passages(peaks: &[(f32, f32)], ms: f64, db: i32) -> Vec<(f64, f64)> {
    let floor = 10f32.powf(db as f32 / 20.0);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (i, _) in peaks.iter().enumerate().filter(|(_, p)| p.1.max(-p.0) > floor) {
        let (a, b) = ((i as f64 * ms - 20.0).max(0.0), (i + 1) as f64 * ms + 120.0);
        match out.last_mut() {
            Some(l) if a - l.1 < 250.0 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// The selected clips as they sound without the mixer, each from its own start, into `Rendered/<project> clips`.
fn export_clips(app: &mut App) -> String {
    if app.state.session.export.is_some() {
        return "Export clips: another render is running".into();
    }
    let s = &mut app.state;
    le::take(s);
    let mut sel: Vec<Clip> = s.playlist.sel.iter().filter_map(|&i| clips(&s.session).get(i)).filter(|c| !is_automation(&s.session.project, c)).copied().collect();
    if sel.is_empty() {
        return "Export clips: select clips first".into();
    }
    sel.sort_by_key(|c| (c.track, c.position));
    // Each on a track and at the start of its own, so each is a file of its own.
    sel.truncate(usize::from(pl::TRACKS));
    let todo = sel
        .iter()
        .enumerate()
        .map(|(i, c)| Part { tracks: vec![i as u16], name: format!("{:02} {}", i + 1, pl::file_safe(&ed::source_name(&s.session, c.source))), end: c.length, ring: false, dry: true })
        .collect();
    for (i, c) in sel.iter_mut().enumerate() {
        (c.track, c.position, c.muted) = (i as u16, 0, false);
    }
    let stem = s.session.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| "Untitled".to_string(), |n| n.to_string_lossy().into_owned());
    let dir: PathBuf = pl::render_dir(s).join(format!("{stem} clips"));
    match std::fs::create_dir_all(&dir) {
        Ok(()) => pl::start_parts(app, todo, sel, dir),
        Err(e) => format!("Export clips: {e}"),
    }
}

/// A popup of `items` at the mouse.
pub fn popup(app: &mut App, items: Vec<PItem>) {
    let (x, y) = app.mouse;
    app.state.playlist.popup = Some(Popup { x, y: y + 10.0, items, sub: None, scroll: [0; 2] });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lune::Lune;
    use os_engine::{Engine, PlayMode, SampleLibrary};

    const RATE: usize = 8000;

    /// A tone of `parts` (seconds, amplitude) as a file, in stereo at 8000 Hz.
    fn tone(dir: &std::path::Path, name: &str, parts: &[(f64, f64)]) -> String {
        let mut v = Vec::new();
        for &(secs, amp) in parts {
            for i in 0..(secs * RATE as f64) as usize {
                let x = (amp * (std::f64::consts::TAU * 440.0 * i as f64 / RATE as f64).sin()) as f32;
                v.extend([x, x]);
            }
        }
        let p = dir.join(name);
        os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&p).unwrap(), RATE as u32, &v).unwrap();
        p.to_string_lossy().into_owned()
    }

    /// An app in Lune with the audio clips `clips` (file, playlist track, position, mixer track), saved nowhere.
    fn app(name: &str, make: impl Fn(&std::path::Path) -> Vec<(String, u16, u32, u16)>) -> (App, PathBuf) {
        let dir = std::env::temp_dir().join(format!("onirique-pistes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = App::new(None);
        a.state.lune = Lune { on: true, ..Lune::default() };
        a.state.session.path = Some(dir.join("Essai.onir"));
        mx::track_ids(&mut a.state);
        let c = make(&dir).into_iter().map(|(path, t, position, n)| Command::AddAudioClip { path, track: t + 1, position, mixer: mx::id_of(&a.state, n) }).collect();
        crate::control_ui::command(&mut a.state, "Add", None, c).unwrap();
        (a, dir)
    }

    fn at(a: &App, t: u16) -> Vec<(u32, ClipSource)> {
        clips(&a.state.session).iter().filter(|c| c.track == t).map(|c| (c.position, c.source)).collect()
    }

    fn done(a: &mut App) -> String {
        let t0 = std::time::Instant::now();
        while a.state.session.export.is_some() || a.playlist_render.is_some() {
            assert!(t0.elapsed().as_secs() < 60, "the render did not finish");
            a.export_tick();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        a.state.message.clone().unwrap_or_default()
    }

    fn heard(a: &App) -> Vec<f32> {
        let mut lib = SampleLibrary::new(None);
        Engine::new(&crate::rack::play_project(&a.state), &mut lib, crate::transport::Transport::device_rate().unwrap_or(44100), PlayMode::Song).render_all(512)
    }

    /// A version has its own clips, the others keep theirs, in the project's file too; each change is one undo step.
    /// Written automation is as it was outside the stretch; a trim keeps its shape inside.
    #[test]
    fn a_written_stretch_leaves_the_rest() {
        let p = |beat: f64, value: f64| AutoPoint { id: os_model::Id::NONE, beat, value, tension: 0.0, mode: os_model::AutoMode::Single, flag: 2 };
        let was = [p(0.0, 0.2), p(4.0, 0.8)];
        let at = |points: &[AutoPoint], x: f64| (os_model::curve::value_at(points, x).unwrap() * 1000.0).round();
        let written = over_stretch(&was, 1.0, 2.0, 0.01, 0.9, false);
        assert_eq!([0.5, 1.5, 3.0].map(|x| at(&written, x)), [275.0, 900.0, 650.0]);
        let trimmed = over_stretch(&was, 1.0, 2.0, 0.01, 0.45, true);
        assert_eq!([0.5, 1.0, 1.5, 2.0, 3.0].map(|x| at(&trimmed, x)), [275.0, 450.0, 525.0, 600.0, 650.0]);
    }

    #[test]
    fn a_track_has_versions() {
        let (mut a, dir) = app("versions", |d| vec![(tone(d, "Un.wav", &[(0.5, 0.2)]), 0, 0, 1), (tone(d, "Deux.wav", &[(0.5, 0.2)]), 1, 96, 2)]);
        let (first, other) = (at(&a, 0), at(&a, 1));
        assert_eq!(run(&mut a, TCmd::New(0, false)), None);
        assert_eq!((label(&a.state, 0).as_str(), at(&a, 0).len()), ("Version 2", 0));
        run(&mut a, TCmd::Show(0, "Version 1".into()));
        assert_eq!(at(&a, 0), first);
        run(&mut a, TCmd::New(0, true));
        assert_eq!((label(&a.state, 0).as_str(), at(&a, 0)), ("Version 3", first.clone()), "a copy");
        arr(&mut a).iter_mut().find(|c| c.track == 0).unwrap().position = 384;
        run(&mut a, TCmd::Step(0, false));
        assert_eq!((label(&a.state, 0).as_str(), at(&a, 0).len()), ("Version 2", 0));
        run(&mut a, TCmd::Step(0, false));
        assert_eq!(at(&a, 0), first, "moving the copy left the first alone");
        run(&mut a, TCmd::Step(0, false));
        assert_eq!((label(&a.state, 0).as_str(), at(&a, 0)[0].0), ("Version 3", 384), "round to the last");
        rename(&mut a.state, 0, "Prise du soir");
        assert_eq!(label(&a.state, 0), "Prise du soir");
        rename(&mut a.state, 0, "Version 1");
        assert!(a.state.message.take().is_some_and(|m| m.contains("already")));
        assert_eq!(at(&a, 1), other, "the other track");

        let listed = |s: &State| pl::track_menu(s, 0, 0.0, 0.0).items.iter().any(|i| i.label == "Version");
        assert!(pl::track_menu(&a.state, 0, 0.0, 0.0).items.iter().any(|i| i.label == "New Version"));
        a.state.lune.on = false;
        assert!(listed(&a.state), "Studio shows them once there are some");
        assert!(!pl::track_menu(&a.state, 1, 0.0, 0.0).items.iter().any(|i| i.label == "Version"));
        a.state.lune.on = true;

        let path = dir.join("Essai.onir");
        a.save_to(path.clone());
        let mut b = App::new(None);
        b.open(path);
        assert!(!b.unsaved());
        assert_eq!((label(&b.state, 0).as_str(), at(&b, 0)[0].0), ("Prise du soir", 384));
        run(&mut b, TCmd::Show(0, "Version 1".into()));
        assert_eq!(at(&b, 0)[0].0, 0);

        run(&mut a, TCmd::Delete(0));
        assert_eq!((names(versions(&a.state, 0)), label(&a.state, 0).as_str()), (vec!["Version 1".to_string(), "Version 2".into()], "Version 1"));
        a.undo_key(false);
        assert_eq!((names(versions(&a.state, 0)).len(), at(&a, 0)[0].0), (3, 384), "one step");
        // The first sound's channel goes: every version loses its clips of it, the other sound's stay.
        let gone = a.state.session.project.channels.iter().find(|c| first[0].1 == ClipSource::Channel(c.index)).unwrap().id.0;
        crate::control_ui::command(&mut a.state, "Delete", None, vec![Command::DeleteChannel { channel: gone }]).unwrap();
        run(&mut a, TCmd::Show(0, "Version 1".into()));
        assert_eq!((at(&a, 0).len(), at(&a, 1).len()), (0, 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn arr(a: &mut App) -> &mut Vec<Clip> {
        &mut ed::arr_mut(&mut a.state.session).clips
    }

    /// Two playlist tracks through one mixer track with an equaliser, a tape and its fader down: frozen, they sound as
    /// they did, from one render; unfrozen, everything is as it was.
    #[test]
    fn a_frozen_track_sounds_the_same() {
        let (mut a, dir) = app("gel", |d| {
            let (un, deux, trois) = (tone(d, "Un.wav", &[(0.6, 0.3)]), tone(d, "Deux.wav", &[(0.4, 0.2)]), tone(d, "Trois.wav", &[(0.5, 0.1)]));
            vec![(un, 0, 0, 1), (deux, 1, 96, 1), (trois, 2, 0, 2)]
        });
        let m = &mut a.state.session.project.get_mut().mixer[1];
        (m.volume, m.pan) = (Some(0.6), Some(-0.4));
        m.eq[1] = [900, 30000, 20000];
        (m.lune.tape, m.lune.tape_drive) = (2, 80);
        let (before, was) = (heard(&a), a.state.session.project.clone());
        let said = run(&mut a, TCmd::Freeze(1, ALL)).unwrap();
        assert!(said.starts_with("Freezing"), "{said}");
        let said = done(&mut a);
        assert!(said.ends_with("is frozen"), "{said}");
        assert!(frozen(&a.state, 0) && frozen(&a.state, 1) && !frozen(&a.state, 2) && a.state.session.project.mixer[1].lune.frozen == ALL);
        assert_eq!((at(&a, 0).len() + at(&a, 1).len(), at(&a, 2).len()), (1, 1), "one render");
        let after = heard(&a);
        let n = before.len().min(after.len());
        let off = before[..n].iter().zip(&after[..n]).map(|(x, y)| (x - y).abs()).fold(0f32, f32::max);
        let top = before.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(top > 0.05 && off < top * 0.02, "{off} of {top}");
        assert_eq!(run(&mut a, TCmd::New(0, false)).as_deref(), Some(FROZEN_FIRST));

        let said = run(&mut a, TCmd::Freeze(0, ALL)).unwrap();
        assert!(said.ends_with("plays live again"), "{said}");
        assert_eq!((at(&a, 0).len(), at(&a, 1).len()), (1, 1));
        assert!(!a.state.session.project.mixer.iter().any(|m| m.lune.frozen != 0));
        assert_eq!(a.state.session.project.channels.len(), was.channels.len(), "the render's channel is gone");
        assert_eq!(heard(&a), before);

        // Up to its tape, its equaliser still live; then bounced, with what it was made from muted: the same sound.
        let same = |a: &App, what: &str| {
            let after = heard(a);
            let off = before.iter().zip(&after).map(|(x, y)| (x - y).abs()).fold(0f32, f32::max);
            assert!(off < top * 0.02, "{what}: {off} of {top}");
        };
        run(&mut a, TCmd::Freeze(0, 3));
        assert!(done(&mut a).ends_with("is frozen"));
        assert_eq!(a.state.session.project.mixer[1].lune.done(), (true, 0, false));
        same(&a, "frozen up to its tape");
        a.undo_key(false);
        assert!(!frozen(&a.state, 0) && heard(&a) == before, "one step");
        run(&mut a, TCmd::Bounce(0));
        let said = done(&mut a);
        assert!(said.starts_with("Bus 1 bounce"), "{said}");
        let ses = &a.state.session;
        assert_eq!([0, 1, 2, 3].map(|t| track_on(ses, t)), [false, false, true, true]);
        let to = ses.project.channels.last().unwrap().mixer_track;
        assert_eq!((at(&a, 3).len(), mx::name(ses, to), mx::track(ses, to).unwrap().volume), (1, "Bus 1 bounce".to_string(), Some(0.6)));
        same(&a, "bounced");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A render is cut around its silences, and its pieces go together when it plays live again.
    #[test]
    fn a_frozen_track_is_cut_around_its_silences() {
        let (mut a, dir) = app("gel-coupe", |d| vec![(tone(d, "Un.wav", &[(0.5, 0.3), (3.0, 0.0), (0.5, 0.3)]), 0, 0, 1)]);
        let (before, channels) = (heard(&a), a.state.session.project.channels.len());
        run(&mut a, TCmd::Freeze(0, ALL));
        let said = done(&mut a);
        assert_eq!(at(&a, 0).len(), 2, "{said} {:?}", clips(&a.state.session));
        run(&mut a, TCmd::Freeze(0, ALL));
        assert_eq!((heard(&a), a.state.session.project.channels.len()), (before, channels));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A group's strips are selected together, move together, and leave it as one.
    #[test]
    fn strips_go_in_groups() {
        let (mut a, dir) = app("groupes", |_| Vec::new());
        mx::select(&mut a.state, 1, false);
        mx::select(&mut a.state, 3, true);
        run(&mut a, TCmd::Group);
        mx::select(&mut a.state, 2, false);
        assert_eq!(mx::selected(&a.state), [2]);
        mx::select(&mut a.state, 3, false);
        assert_eq!(mx::selected(&a.state), [3, 1]);
        mx::hit(&mut a, mx::MHit::Led(1));
        let on = |a: &App| a.state.session.project.mixer[1..4].iter().map(|m| m.enabled).collect::<Vec<_>>();
        assert_eq!(on(&a), [false, true, false]);
        run(&mut a, TCmd::Group);
        mx::select(&mut a.state, 1, false);
        assert_eq!(mx::selected(&a.state), [1], "out of it");
        assert!(a.state.session.project.mixer.iter().all(|m| m.lune.group == 0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A headphone mix has every source at its level, before the faders, and never reaches the master.
    #[test]
    fn a_cue_mix_is_its_own() {
        let (mut a, dir) = app("casque", |d| vec![(tone(d, "Un.wav", &[(0.6, 0.3)]), 0, 0, 1), (tone(d, "Deux.wav", &[(0.4, 0.2)]), 1, 0, 2)]);
        a.state.session.project.get_mut().mixer[1].volume = Some(0.5);
        let before = heard(&a);
        let said = run(&mut a, TCmd::NewCue).unwrap();
        assert!(said.starts_with("Cue 1: "), "{said}");
        let p = &a.state.session.project;
        let n = a.state.selected_mixer;
        let cue = mx::track(&a.state.session, n).unwrap();
        assert!(cue.lune.cue && cue.routes.is_empty() && cue.name.as_deref() == Some("Cue 1"));
        assert_eq!((p.mixer[1].routes.contains(&n), mx::send(&a.state.session, 1, n), mx::send(&a.state.session, 2, n)), (true, Some(0.5), Some(0.8)));
        assert_eq!(heard(&a), before, "the mix is the same");
        a.state.session.project.get_mut().mixer[1].volume = Some(0.3);
        run(&mut a, TCmd::CopyToCue(n));
        assert_eq!(mx::send(&a.state.session, 1, n), Some(0.3));
        a.undo_key(false);
        a.undo_key(false);
        assert!(!a.state.session.project.mixer.iter().any(|m| m.lune.cue), "one step each");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A recording with a pre-roll: a bar before the selection, the clip shows the selection only, notes too, and
    /// playback stops a bar after it.
    #[test]
    fn a_pre_roll_keeps_the_stretch_only() {
        use crate::step_edit::Src;
        use os_engine::RecordTap;
        let (mut a, dir) = app("preroll", |_| Vec::new());
        a.state.set_song_mode(true);
        a.state.set_tempo(240.0);
        a.arm_tracks(&[1], true);
        a.state.session.rec.armed = true;
        assert_eq!(crate::lune::roll(&a.state), None, "off");
        run(&mut a, TCmd::Roll(1));
        a.state.session.song_pos = 192;
        assert_eq!(crate::lune::roll(&a.state), Some((0, (192, u32::MAX, u32::MAX))));
        a.state.lune.range = Some((768, 1152));
        let r = crate::lune::roll(&a.state).unwrap();
        assert_eq!(r, (384, (768, 1152, 1536)));
        a.state.session.rec.roll = Some(r.1);
        a.state.session.rec_files.insert(1, dir.join("Prise.wav"));
        a.state.session.transport.pretend_at(384.0, true);
        a.record_tick();
        let takes = a.state.session.track_rec.as_ref().expect("a take").takes.clone();
        // Three bars at 240 beats a minute, by the device's rate or 48000 Hz.
        let rate = a.state.session.transport.opened().map_or(48000, |d| d.rate) as usize;
        takes.push(1, 384, &vec![0.25; 3 * rate * 2]);
        for (tick, key) in [(500.0, 60), (800.0, 62), (1300.0, 64)] {
            a.state.session.transport.pretend_at(tick, true);
            crate::record::down_in(&mut a.state.session, Src::Midi(key as u8), key, 100, 0, Default::default());
            a.state.session.transport.pretend_at(tick + 24.0, true);
            a.record_up_with(Src::Midi(key as u8), None, None);
        }
        a.state.session.transport.pretend_at(1540.0, true);
        a.record_tick();
        assert!(!a.state.session.transport.playing(), "the post-roll ends");
        for _ in 0..500 {
            a.record_tick();
            if a.state.session.track_rec.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(a.state.session.rec.roll.is_none());
        let p = &a.state.session.project;
        let audio: Vec<(u32, u32)> = clips(&a.state.session).iter().filter(|c| matches!(c.source, ClipSource::Channel(_))).map(|c| (c.position, c.end())).collect();
        assert_eq!(audio, [(768, 1152)], "{:?}", a.state.message);
        let keys: Vec<u16> = p.patterns.iter().flat_map(|p| p.notes.iter().map(|n| n.key)).collect();
        assert_eq!(keys, [62], "the note of the stretch");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The silences between the passages go; the passages stay where they were. Each clip then makes its own file.
    #[test]
    fn silences_go_and_clips_are_exported() {
        let one = |v: f32| (-v, v);
        let peaks: Vec<_> = [vec![one(0.5); 100], vec![one(0.0001); 50], vec![one(0.3); 10], vec![one(0.0); 10], vec![one(0.3); 10]].concat();
        assert_eq!(passages(&peaks, 10.0, -50), [(0.0, 1120.0), (1480.0, 1920.0)]);
        assert_eq!(passages(&peaks, 10.0, -90).len(), 1);

        let (mut a, dir) = app("silences", |d| vec![(tone(d, "Voix.wav", &[(0.5, 0.3), (1.0, 0.0), (0.5, 0.3)]), 0, 192, 1)]);
        let end = clips(&a.state.session)[0].end();
        a.state.playlist.sel = vec![0];
        let said = run(&mut a, TCmd::Strip(-50)).unwrap();
        assert_eq!(said, "Strip silence: 1 silence taken out");
        let left = clips(&a.state.session).to_vec();
        assert_eq!((left.len(), left[0].position, left[1].end()), (2, 192, end));
        assert!(left[0].end() < left[1].position);
        a.state.playlist.sel = vec![0, 1];
        run(&mut a, TCmd::ExportClips);
        let said = done(&mut a);
        assert!(said.starts_with("Exported 2 clips to"), "{said}");
        let out = dir.join("Rendered").join("Essai clips");
        let files: Vec<_> = std::fs::read_dir(&out).unwrap().map(|f| os_engine::sample::load(&f.unwrap().path()).unwrap()).collect();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|f| (f.left.iter().fold(0f32, |m, x| m.max(x.abs())) - 0.3).abs() < 0.03), "at the level of the sound");
        let _ = std::fs::remove_dir_all(dir);
    }
}
