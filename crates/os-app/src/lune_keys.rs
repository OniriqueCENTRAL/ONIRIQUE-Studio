// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The keys of the interface Lune, those of LUNA on Windows; Studio keeps FL Studio's (`fl_keys`). One table (`KEYS`)
//! runs them, writes them beside the menus' entries and lists them (HELP ▸ Keyboard shortcuts).

use crate::app::{Action, App, CloseAll, State, Win};
use crate::keys::{Key, KeyCode, NamedKey};
use crate::lune::LHit;
use crate::lune_edit::{self as le, To, Trim};
use crate::lune_tracks::{self as lt, TCmd};
use crate::mixer::{self as mx, MCmd};
use crate::piano_tools::NCmd;
use crate::playlist::{self as pl, Cmd, PItem, Popup, Snap};
use crate::record::Opt;
use crate::snap::EditorSnap;
use crate::views::menus;
use std::borrow::Cow;

/// Where a key works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    Any,
    Timeline,
    Console,
    /// The piano roll.
    Midi,
}

struct Shortcut {
    on: On,
    /// As the menus call it when they have it.
    name: &'static str,
    /// "Ctrl+Shift+L or Num 4".
    keys: &'static str,
    /// Goes on while the key is held.
    held: bool,
    run: fn(&mut App) -> Option<String>,
}

const fn k(on: On, name: &'static str, keys: &'static str, run: fn(&mut App) -> Option<String>) -> Shortcut {
    Shortcut { on, name, keys, held: false, run }
}

const fn held(on: On, name: &'static str, keys: &'static str, run: fn(&mut App) -> Option<String>) -> Shortcut {
    Shortcut { on, name, keys, held: true, run }
}

use On::{Any, Console, Midi, Timeline};

/// The list's headings: how many of `KEYS` each takes, in order.
const GROUPS: [(&str, usize); 12] = [
    ("Transport", 17),
    ("Project", 9),
    ("Windows", 11),
    ("Tracks", 16),
    ("Zoom and scroll", 13),
    ("Selection", 23),
    ("Clips", 22),
    ("Trims and fades", 6),
    ("Grid and nudge", 11),
    ("Render", 4),
    ("Console", 7),
    ("Piano roll", 22),
];

const KEYS: &[Shortcut] = &[
    // Transport
    k(Any, "Play / stop", "Space or Num 0", |a| act(a, if a.state.session.transport.playing() { Action::Stop } else { Action::Play })),
    k(Any, "Record", "Ctrl+Space or Num 3", record),
    k(Any, "Cancel the recording", "Ctrl+Shift+.", |a| Some(a.cancel_recording())),
    k(Any, "Return to zero", "Enter", |a| {
        a.state.set_song_mode(true);
        a.state.lune.range = None;
        a.set_song_pos(0, true);
        None
    }),
    k(Any, "Play again from the start point", "Ctrl+Alt+Space", |a| {
        let from = a.state.session.song_pos;
        a.play_song_from(from);
        None
    }),
    k(Any, "Loop", "Alt+L or Num 4", |a| lune(a, LHit::Loop)),
    k(Any, "Loop the selection", "Ctrl+L", loop_selection),
    k(Any, "Select the loop", "Ctrl+Shift+L", |a| match a.state.playlist.range {
        Some(r) => {
            a.state.lune.range = Some(r);
            None
        }
        None => Some("There is no loop".into()),
    }),
    k(Any, "Metronome", "K or Num 7", |a| does(a.toggle_metronome())),
    k(Any, "Count-in", "Shift+K or Num 8", |a| does(a.toggle_record_option(Opt::Precount))),
    k(Any, "Pre-roll", "Ctrl+K", |a| {
        let n = u8::from(a.state.lune.roll == 0);
        lt::run(a, TCmd::Roll(n))
    }),
    k(Any, "Blend recorded notes", "Num 9", |a| does(a.toggle_record_option(Opt::Blend))),
    k(Any, "Follow the playhead", "Shift+A", |a| does(a.toggle_autoscroll())),
    k(Any, "Marker at the playhead", "Num Enter", |a| pl::run(a, Cmd::AddAutoMarker)),
    k(Any, "Next marker", "Ctrl+Alt+'", |a| le::go(a, To::Marker, true, false)),
    k(Any, "Previous marker", "Ctrl+Alt+L", |a| le::go(a, To::Marker, false, false)),
    k(Any, "Computer MIDI keyboard", "Ctrl+Alt+M", |a| does(a.toggle_typing())),
    // Project
    k(Any, "New", "Ctrl+N", |a| file(a, menus::FILE_NEW)),
    k(Any, "Open...", "Ctrl+O", |a| file(a, menus::FILE_OPEN)),
    k(Any, "Recent projects", "Ctrl+Alt+O", |a| act(a, Action::Menu(0))),
    k(Any, "Save", "Ctrl+S", |a| file(a, menus::FILE_SAVE)),
    k(Any, "Save new version", "Ctrl+Shift+S", |a| file(a, menus::FILE_SAVE_VERSION)),
    k(Any, "Undo", "Ctrl+Z", |a| does(a.undo_key(false))),
    k(Any, "Redo", "Ctrl+Shift+Z", |a| Some(crate::history_ui::ctrl_shift_z(&mut a.state))),
    k(Any, "Settings", "Ctrl+, or Ctrl+F5", |a| does(a.open_settings(crate::views::settings::AUDIO))),
    k(Any, "Exit", "Ctrl+Q", |a| file(a, menus::FILE_EXIT)),
    // Windows
    k(Any, "Timeline / console", "Ctrl+=", |a| view(a, if a.state.docked() == Some(Win::Mixer) { Win::Playlist } else { Win::Mixer })),
    k(Any, "Arranger", "Ctrl+F1", |a| view(a, Win::Playlist)),
    k(Any, "Mixer", "Ctrl+F2", |a| view(a, Win::Mixer)),
    k(Any, "Piano roll", "Ctrl+F3", |a| lune(a, LHit::View(Win::PianoRoll))),
    k(Any, "Instrument rack", "Ctrl+F4", |a| act(a, Action::ToggleWin(Win::ChannelRack))),
    k(Any, "Browser", "Alt+F8", |a| act(a, Action::ToggleWin(Win::Browser))),
    k(Any, "Next window", "Ctrl+`", |a| {
        if let Some(&w) = a.state.z.iter().find(|w| !matches!(w, Win::Browser | Win::Hosted(_))) {
            a.state.raise(w);
        }
        None
    }),
    k(Any, "Close the window in front", "Ctrl+W", |a| match a.state.z.last().copied() {
        Some(w) if a.state.docked() != Some(w) => act(a, Action::CloseWin(w)),
        _ => None,
    }),
    k(Any, "Close all plugin windows", "Shift+W", |a| does(a.close_windows(CloseAll::Plugins))),
    k(Any, "Full window", "Ctrl+Shift+F", |a| act(a, Action::Maximize)),
    k(Any, "Keyboard shortcuts", "F1", |a| does(show(a))),
    // Tracks
    k(Any, "Record arm", "Shift+R", arm),
    k(Any, "Input monitoring", "Shift+T", |a| lune(a, LHit::Listen(a.state.selected_mixer))),
    k(Any, "Input monitoring when armed, all tracks", "Alt+K", |a| lune(a, LHit::AllListen)),
    k(Any, "Solo", "Shift+S", |a| if front(a) == Console { lune(a, LHit::Solo(a.state.selected_mixer)) } else { lune(a, LHit::RowSolo(a.state.playlist.track)) }),
    k(Any, "Mute the track", "Shift+M", |a| if front(a) == Console { lune(a, LHit::On(a.state.selected_mixer, mx::MHit::Led(a.state.selected_mixer))) } else { { let t = a.state.playlist.track; does(pl::toggle_track(&mut a.state, t)) } }),
    k(Any, "New audio track", "Ctrl+Shift+N", |a| {
        let t = pl::track_after_used(&a.state);
        le::go_to_track(a, t);
        pl::run(a, Cmd::TrackMode(t, crate::track_links::Mode::NewAudio))
    }),
    k(Any, "New instrument track...", "Ctrl+Shift+I", |a| {
        let t = pl::track_after_used(&a.state);
        le::go_to_track(a, t);
        let items = crate::track_links_ui::mode_items(&a.state, t, |m| Cmd::TrackMode(t, m));
        popup(a, items)
    }),
    k(Any, "New bus", "Ctrl+Shift+B", |a| {
        let n = mx::inserts(&a.state.session) + 1;
        mx::run(a, MCmd::InsertOne(n))
    }),
    k(Any, "Find a track...", "Ctrl+Alt+F", |a| popup(a, le::track_items(&a.state))),
    k(Timeline, "Duplicate the track", "Alt+D", |a| pl::run(a, Cmd::CloneTrack(a.state.playlist.track))),
    k(Timeline, "New version", "Alt+\\", |a| lt::run(a, TCmd::New(a.state.playlist.track, false))),
    k(Timeline, "Duplicate the version", "Ctrl+Alt+\\", |a| lt::run(a, TCmd::New(a.state.playlist.track, true))),
    k(Timeline, "Next version", "Shift+Down", |a| lt::run(a, TCmd::Step(a.state.playlist.track, true))),
    k(Timeline, "Previous version", "Shift+Up", |a| lt::run(a, TCmd::Step(a.state.playlist.track, false))),
    k(Timeline, "Freeze", "Alt+F", |a| lt::run(a, TCmd::Freeze(a.state.playlist.track, lt::ALL))),
    k(Timeline, "Delete the track", "Ctrl+Shift+Del", |a| pl::run(a, Cmd::TrackDelete(a.state.playlist.track))),
    // Zoom and scroll
    held(Any, "Zoom in", "T or Ctrl+]", |a| zoom(a, true)),
    held(Any, "Zoom out", "R or Ctrl+[", |a| zoom(a, false)),
    k(Timeline, "Zoom on the selection, and back", "E", le::zoom_selection),
    k(Timeline, "Whole song", "Ctrl+Alt+Shift+Down", |a| does(le::zoom_song(a))),
    held(Timeline, "Waveforms taller", "Ctrl+Alt+]", |a| waves(a, 1.25)),
    held(Timeline, "Waveforms lower", "Ctrl+Alt+[", |a| waves(a, 0.8)),
    k(Timeline, "Waveforms as they are", "Ctrl+Alt+Shift+[", |a| waves(a, 0.0)),
    held(Timeline, "Tracks taller", "Ctrl+Up", |a| rows(a, 8.0)),
    held(Timeline, "Tracks lower", "Ctrl+Down", |a| rows(a, -8.0)),
    k(Timeline, "View at the selection's start", "Q or Shift+Left", |a| does(le::scroll_edge(a, false))),
    k(Timeline, "View at the selection's end", "W or Shift+Right", |a| does(le::scroll_edge(a, true))),
    k(Any, "Clips and patterns column", "Alt+C", |a| lune(a, LHit::Clips)),
    k(Any, "Automation of the track's volume", "Ctrl+/", |a| lune(a, LHit::Auto(a.state.selected_mixer))),
    // Selection
    k(Timeline, "Select all", "Ctrl+A", |a| does(le::select_all(a, true))),
    k(Timeline, "Select every track", "Ctrl+Shift+A", |a| does(le::select_all(a, false))),
    k(Timeline, "Start at the playhead", "Down", |a| does(le::mark_head(a, true))),
    k(Timeline, "End at the playhead", "Up", |a| does(le::mark_head(a, false))),
    held(Timeline, "Track above", "P", |a| does(le::go_track(a, -1, false))),
    held(Timeline, "Track below", ";", |a| does(le::go_track(a, 1, false))),
    held(Timeline, "Track above too", "Shift+P", |a| does(le::go_track(a, -1, true))),
    held(Timeline, "Track below too", "Shift+;", |a| does(le::go_track(a, 1, true))),
    held(Any, "Previous bar", "[ or Num 1", |a| le::go(a, To::Bar, false, false)),
    held(Any, "Next bar", "] or Num 2", |a| le::go(a, To::Bar, true, false)),
    held(Timeline, "Select back a bar", "Shift+[", |a| le::go(a, To::Bar, false, true)),
    held(Timeline, "Select on a bar", "Shift+]", |a| le::go(a, To::Bar, true, true)),
    held(Timeline, "Next clip edge", "'", |a| le::go(a, To::Edge, true, false)),
    held(Timeline, "Previous clip edge", "L", |a| le::go(a, To::Edge, false, false)),
    held(Timeline, "Select to the next edge", "Shift+'", |a| le::go(a, To::Edge, true, true)),
    held(Timeline, "Select to the previous edge", "Shift+L", |a| le::go(a, To::Edge, false, true)),
    held(Timeline, "Next hit", "Tab", |a| le::go(a, To::Hit, true, false)),
    held(Timeline, "Previous hit", "Ctrl+Tab", |a| le::go(a, To::Hit, false, false)),
    held(Timeline, "Select to the next hit", "Shift+Tab", |a| le::go(a, To::Hit, true, true)),
    held(Timeline, "Select to the previous hit", "Ctrl+Shift+Tab", |a| le::go(a, To::Hit, false, true)),
    k(Timeline, "Select to the song's start", "Shift+Enter", |a| le::go(a, To::Limit, false, true)),
    k(Timeline, "Select to the song's end", "Alt+Shift+Enter", |a| le::go(a, To::Limit, true, true)),
    k(Timeline, "Select time around the clips", "Ctrl+Alt+A", |a| match le::selection(&a.state) {
        Some(r) => {
            a.state.lune.range = Some((r.from, r.to));
            None
        }
        None => Some(le::NOTHING.into()),
    }),
    // Clips
    k(Timeline, "Cut", "Ctrl+X or X", |a| le::cut(a, false)),
    k(Timeline, "Copy", "Ctrl+C or C", le::copy),
    k(Timeline, "Paste", "Ctrl+V or V", |a| le::paste(a, false)),
    k(Timeline, "Delete", "Del", |a| le::clear(a, false)),
    k(Timeline, "Duplicate", "Ctrl+D", |a| le::duplicate(a, false)),
    k(Timeline, "Cut and close the gap", "Shift+X", |a| le::cut(a, true)),
    k(Timeline, "Delete and close the gap", "Shift+Del", |a| le::clear(a, true)),
    k(Timeline, "Paste and make room", "Shift+V", |a| le::paste(a, true)),
    k(Timeline, "Duplicate and make room", "Shift+D", |a| le::duplicate(a, true)),
    k(Timeline, "Insert time", "Shift+I", le::insert_time),
    k(Timeline, "Mute", "Ctrl+M", le::mute),
    k(Timeline, "Split", "Ctrl+E or B", le::split),
    k(Timeline, "Heal", "Ctrl+H", le::heal),
    k(Timeline, "Group", "Ctrl+G", |a| on_clips(a, Cmd::GroupClips)),
    k(Timeline, "Ungroup", "Ctrl+Alt+G", |a| on_clips(a, Cmd::UngroupClips)),
    k(Any, "Suspend the groups", "Ctrl+Shift+G", |a| does(a.toggle_groups())),
    k(Timeline, "Make unique", "Ctrl+Shift+D", |a| on_clips(a, Cmd::MakeUnique)),
    k(Timeline, "Reverse", "Ctrl+R", |a| on_clips(a, Cmd::ReverseSelected)),
    k(Timeline, "Quantize the clips' starts", "Ctrl+U", |a| on_clips(a, Cmd::QuantizeStarts)),
    k(Timeline, "One semitone up", "Alt+Up", |a| on_clips(a, Cmd::PitchSelected(1))),
    k(Timeline, "One semitone down", "Alt+Down", |a| on_clips(a, Cmd::PitchSelected(-1))),
    k(Timeline, "Consolidate", "Alt+Shift+3", |a| bounce(a, false)),
    // Trims and fades
    k(Timeline, "Trim to the selection", "Ctrl+T", |a| le::trim(a, Trim::Both)),
    k(Timeline, "Trim the start", "A", |a| le::trim(a, Trim::Start)),
    k(Timeline, "Trim the end", "S", |a| le::trim(a, Trim::End)),
    k(Timeline, "Fade over the selection", "F or Ctrl+F", |a| le::fade(a, Trim::Both)),
    k(Timeline, "Fade in to here", "D", |a| le::fade(a, Trim::Start)),
    k(Timeline, "Fade out from here", "G", |a| le::fade(a, Trim::End)),
    // Grid and nudge
    k(Any, "Snap to the grid", "Shift+\\", |a| Some(crate::snap::toggle(&mut a.state))),
    k(Timeline, "Finer grid", "Shift+=", |a| grid(a, 1)),
    k(Timeline, "Coarser grid", "Shift+-", |a| grid(a, -1)),
    held(Timeline, "Nudge back", ",", |a| nudge(a, -1)),
    held(Timeline, "Nudge on", ".", |a| nudge(a, 1)),
    held(Timeline, "Nudge back, large", "M", |a| nudge(a, -4)),
    held(Timeline, "Nudge on, large", "/", |a| nudge(a, 4)),
    held(Timeline, "Nudge the content back", "Alt+,", |a| le::nudge_content(a, -le::nudge_ticks(&a.state))),
    held(Timeline, "Nudge the content on", "Alt+.", |a| le::nudge_content(a, le::nudge_ticks(&a.state))),
    k(Timeline, "Larger nudge", "Ctrl+Alt+=", |a| nudge_step(a, -1)),
    k(Timeline, "Smaller nudge", "Ctrl+Alt+-", |a| nudge_step(a, 1)),
    // Render
    k(Timeline, "Bounce the selection to a new clip", "Ctrl+B", |a| bounce(a, false)),
    k(Timeline, "Bounce the whole mix there", "Alt+B", |a| bounce(a, true)),
    k(Timeline, "Export the clips", "Ctrl+Shift+K", |a| lt::run(a, TCmd::ExportClips)),
    k(Any, "Export audio...", "Ctrl+Alt+B", |a| file(a, menus::FILE_EXPORT)),
    // Console
    held(Console, "Track on the left", "Left", |a| strip(a, -1)),
    held(Console, "Track on the right", "Right", |a| strip(a, 1)),
    held(Console, "Eight tracks left", "Ctrl+Left", |a| strip(a, -8)),
    held(Console, "Eight tracks right", "Ctrl+Right", |a| strip(a, 8)),
    k(Console, "First track", "Ctrl+Alt+Left", |a| strip(a, -10_000)),
    k(Console, "Last track", "Ctrl+Alt+Right", |a| strip(a, 10_000)),
    k(Console, "Group the tracks", "Ctrl+G", |a| lt::run(a, TCmd::Group)),
    // Piano roll
    k(Midi, "Select all notes", "Ctrl+A", |a| studio(a, "Ctrl+A")),
    k(Midi, "Cut notes", "Ctrl+X or X", |a| studio(a, "Ctrl+X")),
    k(Midi, "Copy notes", "Ctrl+C or C", |a| studio(a, "Ctrl+C")),
    k(Midi, "Paste notes", "Ctrl+V or V", |a| studio(a, "Ctrl+V")),
    k(Midi, "Delete notes", "Del", |a| studio(a, "Del")),
    k(Midi, "Duplicate notes", "Ctrl+D", |a| crate::piano_tools::run(a, NCmd::Duplicate)),
    held(Midi, "A semitone up", "Up", |a| studio(a, "Shift+Up")),
    held(Midi, "A semitone down", "Down", |a| studio(a, "Shift+Down")),
    held(Midi, "An octave up", "Shift+Up", |a| studio(a, "Ctrl+Up")),
    held(Midi, "An octave down", "Shift+Down", |a| studio(a, "Ctrl+Down")),
    held(Midi, "Nudge notes back", ",", |a| studio(a, "Shift+Left")),
    held(Midi, "Nudge notes on", ".", |a| studio(a, "Shift+Right")),
    held(Midi, "Scroll back a bar", "Left", |a| studio(a, "Left")),
    held(Midi, "Scroll on a bar", "Right", |a| studio(a, "Right")),
    k(Midi, "Quantize notes", "Ctrl+U", |a| crate::piano_tools::run(a, NCmd::Quantize { strength: 100, starts_only: false })),
    k(Midi, "Quantize options...", "Ctrl+Shift+U", |a| crate::piano_tools::run(a, NCmd::Dialog(crate::piano_dlg::Tool::Quantize))),
    k(Midi, "Mute notes", "Ctrl+M", |a| {
        let notes = crate::piano::notes(&a.state.session);
        let on = crate::piano::targets(&a.state).iter().filter_map(|&i| notes.get(i)).any(|n| !n.muted());
        crate::piano_tools::run(a, NCmd::Mute(on))
    }),
    k(Midi, "Join notes", "Ctrl+H", |a| crate::piano_tools::run(a, NCmd::Glue)),
    k(Midi, "Split notes on the grid", "Ctrl+E", |a| crate::piano_tools::run(a, NCmd::QuickChop)),
    k(Midi, "Legato", "Ctrl+Alt+Shift+L", |a| crate::piano_tools::run(a, NCmd::Legato)),
    k(Midi, "Group notes", "Ctrl+G", |a| crate::piano_tools::run(a, NCmd::Group)),
    k(Midi, "Ungroup notes", "Ctrl+Alt+G", |a| crate::piano_tools::run(a, NCmd::Ungroup)),
];

// ---- what they run --------------------------------------------------------------------------------------------

fn does((): ()) -> Option<String> {
    None
}

fn act(a: &mut App, what: Action) -> Option<String> {
    does(a.act(what))
}

fn lune(a: &mut App, h: LHit) -> Option<String> {
    does(a.lune_act(h, false))
}

fn file(a: &mut App, i: usize) -> Option<String> {
    act(a, Action::MenuItem(0, i))
}

fn view(a: &mut App, w: Win) -> Option<String> {
    does(a.state.raise(w))
}

fn popup(a: &mut App, items: Vec<PItem>) -> Option<String> {
    let (x, y) = a.mouse;
    a.state.playlist.popup = Some(Popup { x, y, items, sub: None, scroll: [0; 2] });
    None
}

/// Recording starts at once; while it records it stops there and the song goes on.
fn record(a: &mut App) -> Option<String> {
    let playing = a.state.session.transport.playing();
    if playing || !a.state.session.rec.armed {
        a.toggle_record();
    }
    if !playing && a.state.session.rec.armed && !a.state.session.transport.playing() && !a.modal_open() {
        a.play_from_stop();
    }
    None
}

fn loop_selection(a: &mut App) -> Option<String> {
    let s = &mut a.state;
    let Some(r) = le::selection(s) else { return Some(le::NOTHING.into()) };
    s.playlist.range = Some((r.from, r.to));
    s.set_song_mode(true);
    None
}

fn arm(a: &mut App) -> Option<String> {
    let n = a.state.selected_mixer;
    if front(a) == Console && mx::receives(&a.state.session, n) {
        return lune(a, LHit::Spill(n));
    }
    let on = mx::track(&a.state.session, n).is_some_and(|m| m.armed);
    a.arm_tracks(&[n], !on)
}

fn zoom(a: &mut App, closer: bool) -> Option<String> {
    if front(a) == Midi { studio(a, if closer { "PageUp" } else { "PageDown" }) } else { lune(a, LHit::Zoom(closer)) }
}

fn waves(a: &mut App, by: f32) -> Option<String> {
    let w = &mut a.state.lune.waves;
    *w = if by == 0.0 { 1.0 } else { (*w * by).clamp(0.2, 20.0) };
    Some(format!("Waveforms drawn at {:.0} %", *w * 100.0))
}

fn rows(a: &mut App, by: f32) -> Option<String> {
    let h = &mut a.state.playlist.row_h;
    *h = (*h + by).clamp(pl::ROW_MIN, pl::ROW_MAX);
    None
}

fn grid(a: &mut App, by: i32) -> Option<String> {
    const STEPS: [Snap; 6] = [Snap::Bar, Snap::Beat, Snap::HalfBeat, Snap::Step, Snap::HalfStep, Snap::QuarterStep];
    let s = &mut a.state;
    let ppq = u32::from(s.session.project.ppq);
    let now = s.playlist.snap.grid(s.global_snap.now).unwrap_or(Snap::Line).ticks(ppq, s.playlist_bar_w);
    let at = STEPS.iter().position(|sn| sn.ticks(ppq, s.playlist_bar_w) <= now).unwrap_or(STEPS.len() - 1);
    let to = STEPS[(at as i32 + by).clamp(0, STEPS.len() as i32 - 1) as usize];
    pl::run(a, Cmd::Snap(EditorSnap::Grid(to)))
}

fn nudge(a: &mut App, by: i64) -> Option<String> {
    le::nudge(a, by * le::nudge_ticks(&a.state))
}

fn nudge_step(a: &mut App, by: i32) -> Option<String> {
    let l = &mut a.state.lune;
    l.nudge = (l.nudge as i32 + by).clamp(0, le::NUDGES.len() as i32 - 1) as usize;
    Some(format!("Nudge: {}", le::NUDGES[l.nudge].0))
}

fn strip(a: &mut App, by: i32) -> Option<String> {
    let last = i32::from(mx::inserts(&a.state.session));
    let n = (i32::from(a.state.selected_mixer) + by).clamp(0, last) as u16;
    lune(a, LHit::Goto(n))
}

/// An arranger command on the clips of the selection.
fn on_clips(a: &mut App, c: Cmd) -> Option<String> {
    le::take(&mut a.state);
    if a.state.playlist.sel.is_empty() {
        return Some(le::NOTHING.into());
    }
    pl::run(a, c)
}

/// The selection rendered to one clip on a free track, its clips muted; `all`: every track over its stretch.
fn bounce(a: &mut App, all: bool) -> Option<String> {
    let Some(r) = le::selection(&a.state) else { return Some(le::NOTHING.into()) };
    let s = &mut a.state;
    let (looped, tracks) = (s.playlist.range.replace((r.from, r.to)), s.lune.tracks);
    s.playlist.sel = if all { Vec::new() } else { le::under(s, r) };
    let said = if all || !s.playlist.sel.is_empty() { pl::run(a, Cmd::Consolidate) } else { Some("Nothing to render there".into()) };
    (a.state.playlist.range, a.state.lune.tracks) = (looped, tracks);
    said
}

/// What FL's key `keys` does in the Studio interface.
fn studio(a: &mut App, keys: &str) -> Option<String> {
    let c = combos(keys).next()?;
    let key = NAMED.iter().find(|n| n.1 == c.key).map_or_else(|| Key::Character(c.key.to_lowercase()), |n| Key::Named(n.0));
    let was = (std::mem::replace(&mut a.shift, c.shift), a.code.take());
    a.studio_key(&key, c.ctrl, c.alt);
    (a.shift, a.code) = was;
    None
}

// ---- which key it is ------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Combo<'a> {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: &'a str,
}

/// The key combinations written in `keys`.
fn combos(keys: &str) -> impl Iterator<Item = Combo<'_>> {
    keys.split(" or ").map(|key| {
        let mut c = Combo { ctrl: false, alt: false, shift: false, key };
        loop {
            let (held, rest) = match c.key.split_once('+') {
                Some(("Ctrl", r)) => (&mut c.ctrl, r),
                Some(("Alt", r)) => (&mut c.alt, r),
                Some(("Shift", r)) => (&mut c.shift, r),
                _ => return c,
            };
            (*held, c.key) = (true, rest);
        }
    })
}

const NAMED: [(NamedKey, &str); 21] = [
    (NamedKey::Space, "Space"),
    (NamedKey::Enter, "Enter"),
    (NamedKey::Tab, "Tab"),
    (NamedKey::Delete, "Del"),
    (NamedKey::Backspace, "Del"),
    (NamedKey::ArrowUp, "Up"),
    (NamedKey::ArrowDown, "Down"),
    (NamedKey::ArrowLeft, "Left"),
    (NamedKey::ArrowRight, "Right"),
    (NamedKey::PageUp, "PageUp"),
    (NamedKey::PageDown, "PageDown"),
    (NamedKey::F1, "F1"),
    (NamedKey::F2, "F2"),
    (NamedKey::F3, "F3"),
    (NamedKey::F4, "F4"),
    (NamedKey::F5, "F5"),
    (NamedKey::F6, "F6"),
    (NamedKey::F7, "F7"),
    (NamedKey::F8, "F8"),
    (NamedKey::F9, "F9"),
    (NamedKey::F10, "F10"),
];

const DIGITS: [KeyCode; 10] =
    [KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
const PAD: [KeyCode; 10] =
    [KeyCode::Numpad0, KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3, KeyCode::Numpad4, KeyCode::Numpad5, KeyCode::Numpad6, KeyCode::Numpad7, KeyCode::Numpad8, KeyCode::Numpad9];
/// The signs' places on an American keyboard.
const SIGNS: [(KeyCode, &str); 11] = [
    (KeyCode::Backquote, "`"),
    (KeyCode::Minus, "-"),
    (KeyCode::Equal, "="),
    (KeyCode::BracketLeft, "["),
    (KeyCode::BracketRight, "]"),
    (KeyCode::Backslash, "\\"),
    (KeyCode::Semicolon, ";"),
    (KeyCode::Quote, "'"),
    (KeyCode::Comma, ","),
    (KeyCode::Period, "."),
    (KeyCode::Slash, "/"),
];

/// What the key may be called in the table, the likeliest first: what is written on it, then the sign an American
/// keyboard has there (a French one types its [ and ] with AltGr: ^ and $ are at their place), then what it typed.
fn names(app: &App, key: &Key) -> Vec<String> {
    let pad = app.code.and_then(|c| PAD.iter().position(|&p| p == c));
    let typed = match key {
        Key::Named(NamedKey::Enter) if app.code == Some(KeyCode::NumpadEnter) => return vec!["Num Enter".into()],
        Key::Named(n) => return NAMED.iter().find(|x| x.0 == *n).map(|x| x.1.to_string()).into_iter().collect(),
        Key::Character(_) if pad.is_some() => return vec![format!("Num {}", pad.unwrap_or_default())],
        Key::Character(c) => Some(c.to_uppercase()),
        _ => None,
    };
    let digit = app.code.and_then(|c| DIGITS.iter().position(|&d| d == c)).map(|d| d.to_string());
    let sign = SIGNS.iter().find(|s| Some(s.0) == app.code).map(|s| s.1.to_string());
    [app.base.map(|c| c.to_uppercase().to_string()), sign, digit, typed].into_iter().flatten().collect()
}

/// Which of Lune's views has the keys.
fn front(app: &App) -> On {
    let s = &app.state;
    match s.z.last() {
        Some(Win::Mixer) => Console,
        Some(Win::PianoRoll) => Midi,
        Some(Win::Playlist) => Timeline,
        _ => match s.docked() {
            Some(Win::Mixer) => Console,
            Some(Win::PianoRoll) => Midi,
            _ => Timeline,
        },
    }
}

fn find(app: &App, key: &Key, ctrl: bool, alt: bool, on: On) -> Option<usize> {
    names(app, key).iter().find_map(|name| {
        let c = Combo { ctrl, alt, shift: app.shift, key: name };
        KEYS.iter().position(|k| (k.on == Any || k.on == on) && combos(k.keys).any(|x| x == c))
    })
}

/// A key pressed in Lune, once no box, dialog or list has it. True: it is done with.
pub fn key(app: &mut App, key: &Key, ctrl: bool, alt: bool) -> bool {
    let s = &app.state;
    if s.menu_open.is_some() || s.playlist.edit.is_some() || s.playlist.popup.is_some() || s.piano.overlay.is_some() {
        return false;
    }
    if *key == Key::Named(NamedKey::Escape) {
        if s.settings.open {
            return false;
        }
        let s = &mut app.state;
        (s.lune.range, s.lune.zoomed, s.playlist.leveler, s.playlist.takes) = (None, None, None, false);
        s.playlist.sel.clear();
        s.piano.clear_selection();
        return true;
    }
    let on = front(app);
    let Some(i) = find(app, key, ctrl, alt, on).filter(|&i| !app.state.settings.open || KEYS[i].on == Any) else { return false };
    if !app.repeat || KEYS[i].held {
        run(app, i);
    }
    true
}

/// Shortcut `i` of the table, from its key or its line in a menu.
pub fn run(app: &mut App, i: usize) {
    let Some(k) = KEYS.get(i) else { return };
    if let Some(m) = (k.run)(app) {
        app.say(m);
    }
    app.invalidate();
}

// ---- where they are written -----------------------------------------------------------------------------------

/// The keys of the entry `name`.
pub fn of(name: &str) -> &'static str {
    KEYS.iter().find(|k| k.name == name).map_or("", |k| k.keys)
}

/// The key to write beside a menu's entry in Lune: hers, or the window's own (the rack's, the piano roll's) when she
/// has no other use for it.
pub fn beside(app_on: Win, it: &PItem) -> &'static str {
    let on = if app_on == Win::PianoRoll { Midi } else { Timeline };
    match &it.cmd {
        Cmd::LuneKey(_) | Cmd::Lune(_) => it.key,
        Cmd::Piano(_) | Cmd::Rack(_) | Cmd::Events(_) => {
            let taken = combos(it.key).any(|c| KEYS.iter().any(|k| (k.on == Any || k.on == on) && combos(k.keys).any(|x| x == c)));
            if taken { "" } else { it.key }
        }
        Cmd::Cut | Cmd::Copy | Cmd::Paste | Cmd::Duplicate | Cmd::Delete | Cmd::Undo | Cmd::MakeUnique | Cmd::GroupClips | Cmd::UngroupClips | Cmd::SelectAll | Cmd::ZoomIn | Cmd::ZoomOut => of(&it.label),
        _ => "",
    }
}

/// A control's hint without the key Studio has for it, "(Ctrl+P)"; Lune's own hints write hers in brackets, "[K]".
pub fn hint(text: Cow<'static, str>) -> Cow<'static, str> {
    let is_key = |s: &str| {
        combos(s).next().is_some_and(|c| {
            let mut k = c.key.chars();
            matches!((k.next(), k.next()), (Some('A'..='Z' | '0'..='9'), None)) || c.key.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok()) || NAMED.iter().any(|n| n.1 == c.key)
        })
    };
    let at = text.match_indices(" (").find_map(|(a, _)| {
        let b = a + text[a..].find(')')?;
        is_key(&text[a + 2..b]).then_some((a, b))
    });
    match at {
        Some((a, b)) => Cow::Owned(format!("{}{}", &text[..a], &text[b + 1..])),
        None => text,
    }
}

/// A menu's entry `name` doing `cmd`, with the key of that name.
pub fn keyed(name: &'static str, cmd: Cmd) -> PItem {
    PItem::new(name, cmd).key(of(name))
}

fn item(i: usize) -> PItem {
    PItem::new(KEYS[i].name, Cmd::LuneKey(i)).key(KEYS[i].keys)
}

/// The timeline's right-click menu, above the clip's own entries.
pub fn edit_items(clip: bool) -> Vec<PItem> {
    let of = |names: &[&str]| names.iter().filter_map(|n| KEYS.iter().position(|k| k.name == *n && k.on == Timeline)).map(item).collect::<Vec<_>>();
    let mut items = of(&["Cut", "Copy", "Paste", "Duplicate", "Delete"]);
    items.push(PItem::sep());
    items.extend(of(&["Split", "Heal", "Trim to the selection", "Fade over the selection", "Mute", "Group", "Consolidate", "Export the clips"]));
    items.push(PItem::sub("Strip silence", lt::FLOORS.iter().map(|&db| PItem::new(format!("Under {db} dB"), Cmd::Lune(TCmd::Strip(db)))).collect()));
    items.push(PItem::sep());
    items.extend(of(&["Insert time", "Delete and close the gap"]));
    if clip {
        items.push(PItem::sep());
    }
    items
}

/// HELP ▸ Keyboard shortcuts: all of them, under their headings; a click does what the key does.
pub fn show(app: &mut App) {
    let mut items = vec![PItem::head("French keyboard: ^ $ are [ ]   ù is '"), PItem::head("* is \\   : is .   ! is /   ² is `")];
    let mut at = 0;
    for (name, n) in GROUPS {
        items.push(PItem::head(name));
        items.extend((at..at + n).map(item));
        at += n;
    }
    app.state.menu_open = None;
    app.state.settings.open = false;
    app.state.playlist.popup = Some(Popup { x: 0.0, y: crate::views::work_y(&app.state), items, sub: None, scroll: [0; 2] });
    app.invalidate();
}

impl State {
    /// The window whose keys the menus write.
    pub fn keys_of(&self) -> Win {
        if self.z.last() == Some(&Win::PianoRoll) || self.docked() == Some(Win::PianoRoll) { Win::PianoRoll } else { Win::Playlist }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key is one the program knows, and does one thing where it works.
    #[test]
    fn each_key_does_one_thing() {
        assert_eq!(GROUPS.iter().map(|g| g.1).sum::<usize>(), KEYS.len());
        let mut seen: Vec<(On, Combo, &str)> = Vec::new();
        for k in KEYS {
            for c in combos(k.keys) {
                let known = c.key.chars().count() == 1 || NAMED.iter().any(|n| n.1 == c.key) || c.key == "Num Enter" || c.key.strip_prefix("Num ").is_some_and(|d| d.len() == 1);
                assert!(known, "{}: {}", k.name, k.keys);
                let twin = seen.iter().find(|(on, x, _)| *x == c && (*on == k.on || *on == Any || k.on == Any));
                assert!(twin.is_none(), "{} and {:?} share {c:?}", k.name, twin);
                seen.push((k.on, c, k.name));
            }
        }
    }

    #[test]
    fn a_hint_loses_studio_s_key() {
        let h = |t: &'static str| hint(Cow::Borrowed(t)).into_owned();
        assert_eq!(h("Count-in (Ctrl+P) - right-click for the length"), "Count-in - right-click for the length");
        assert_eq!((h("Playback (Y)"), h("Mixer (F9)"), h("Metronome [K]")), ("Playback".into(), "Mixer".into(), "Metronome [K]".into()));
        assert_eq!(h("Level (dB)"), "Level (dB)");
    }

    /// The signs by their place on a French keyboard, the letters by what is written on them.
    #[test]
    fn a_french_keyboard_has_them_all() {
        let mut a = App::new(None);
        let mut on = |code, base: Option<char>, typed: Key, ctrl, alt, shift, front| {
            (a.code, a.base, a.shift) = (Some(code), base, shift);
            find(&a, &typed, ctrl, alt, front).map(|i| KEYS[i].name)
        };
        let ch = |c: &str| Key::Character(c.into());
        // A is where Q is in America.
        assert_eq!(on(KeyCode::KeyQ, Some('a'), ch("a"), true, false, false, Timeline), Some("Select all"));
        // ^ is a dead key at the place of [.
        assert_eq!(on(KeyCode::BracketLeft, None, Key::Dead(Some('^')), false, false, false, Timeline), Some("Previous bar"));
        assert_eq!(on(KeyCode::BracketRight, Some('$'), ch("$"), true, false, false, Timeline), Some("Zoom in"));
        // , is where M is in America, ; where , is, : where . is.
        assert_eq!(on(KeyCode::KeyM, Some(','), ch(","), false, false, false, Timeline), Some("Nudge back"));
        assert_eq!(on(KeyCode::Comma, Some(';'), ch(";"), false, false, false, Timeline), Some("Track below"));
        assert_eq!(on(KeyCode::Period, Some(':'), ch(":"), false, false, false, Timeline), Some("Nudge on"));
        assert_eq!(on(KeyCode::Semicolon, Some('m'), ch("m"), true, false, false, Timeline), Some("Mute"));
        assert_eq!(on(KeyCode::Digit3, Some('"'), ch("3"), false, true, true, Timeline), Some("Consolidate"));
        assert_eq!(on(KeyCode::Numpad3, Some('3'), ch("3"), false, false, false, Timeline), Some("Record"));
        // The same key in another view.
        assert_eq!(on(KeyCode::ArrowUp, None, Key::Named(NamedKey::ArrowUp), false, false, false, Midi), Some("A semitone up"));
    }
}
