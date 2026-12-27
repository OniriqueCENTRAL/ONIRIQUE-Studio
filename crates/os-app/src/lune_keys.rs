// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The keys of the interface Lune, those of LUNA on Windows; Studio keeps FL Studio's (`fl_keys`). One table (`KEYS`)
//! runs them, writes them beside the menus' entries and lists them (HELP ▸ Keyboard shortcuts).

use crate::app::{Action, App, State, Win};
use crate::keys::{Key, KeyCode, NamedKey};
use crate::lune::LHit;
use crate::lune_edit::{self as le, To, Trim};
use crate::lune_tracks::{self as lt, TCmd};
use crate::mixer::{self as mx, MCmd};
use crate::piano::Tool;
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
    name: &'static str,
    /// "Ctrl+Shift+L or Num 4"; "" for what only the menus and the list have.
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
    ("TRANSPORT", 21),
    ("SESSION", 14),
    ("WINDOWS", 17),
    ("TRACKS", 27),
    ("VIEW", 18),
    ("NAVIGATION", 32),
    ("EDIT", 28),
    ("GRID AND NUDGE", 17),
    ("RENDER", 5),
    ("CONSOLE", 6),
    ("CLIP EDITOR", 5),
    ("NOTES", 22),
];

// The names are LUNA's own, in English in every language, as she has them; what has none there is ONIRIQUE's.
const KEYS: &[Shortcut] = &[
    // TRANSPORT
    k(Any, "Toggle Playback", "Space or Num 0", |a| play_stop(a, false)),
    k(Any, "Toggle Stop Mode", "Shift+Space", |a| play_stop(a, true)),
    k(Any, PLAY_FROM_STOP, "", |a| {
        a.state.lune.stop_here = !a.state.lune.stop_here;
        does(a.state.lune.keep())
    }),
    k(Any, "Toggle Record", "Ctrl+Space or Num 3", record),
    k(Any, "Abort Recording", "Ctrl+Shift+.", |a| Some(a.cancel_recording())),
    k(Any, "Return To Zero", "Enter", |a| {
        a.state.set_song_mode(true);
        a.state.lune.range = None;
        a.set_song_pos(0, true);
        None
    }),
    k(Any, "Restart Playback", "Ctrl+Alt+Space", |a| {
        let from = a.state.session.song_pos;
        a.play_song_from(from);
        None
    }),
    k(Any, "Loop Playback", "Alt+L or Num 4", |a| lune(a, LHit::Loop)),
    k(Any, "Update Loop", "Ctrl+L", loop_selection),
    k(Any, "Loop Select", "Ctrl+Shift+L", |a| match a.state.playlist.range {
        Some(r) => {
            a.state.lune.range = Some(r);
            None
        }
        None => Some("There is no loop".into()),
    }),
    k(Any, "Toggle Metronome", "K or Num 7", |a| does(a.toggle_metronome())),
    k(Any, "Toggle Count-In Enabled", "Shift+K or Num 8", |a| does(a.toggle_record_option(Opt::Precount))),
    k(Any, "Toggle Pre/Post-Roll", "Ctrl+K", |a| {
        let n = u8::from(a.state.lune.roll == 0);
        lt::run(a, TCmd::Roll(n))
    }),
    k(Any, "MIDI Merge", "Num 9", |a| does(a.toggle_record_option(Opt::Blend))),
    k(Any, "MIDI Keyboard Mode", "Ctrl+Alt+M", |a| does(a.toggle_typing())),
    k(Any, "Auto-Scroll", "Shift+A", |a| does(a.toggle_autoscroll())),
    k(Any, "Create Marker", "Num Enter", |a| pl::run(a, Cmd::AddAutoMarker)),
    k(Any, "Move To Next Marker", "Ctrl+Alt+'", |a| le::go(a, To::Marker, true, false)),
    k(Any, "Move To Previous Marker", "Ctrl+Alt+;", |a| le::go(a, To::Marker, false, false)),
    k(Any, "Align Grid", "Ctrl+Alt+I", |a| le::align(a, false)),
    k(Any, "Align Bar", "Ctrl+Alt+Shift+I", |a| le::align(a, true)),
    // SESSION
    k(Any, "New Session", "Ctrl+N", |a| file(a, menus::FILE_NEW)),
    k(Any, "Open Session", "Ctrl+O", |a| file(a, menus::FILE_OPEN)),
    k(Any, "Browse All Recent", "Ctrl+Alt+O", recent),
    k(Any, "Save", "Ctrl+S", |a| file(a, menus::FILE_SAVE)),
    k(Any, "New Version", "Ctrl+Shift+S", |a| file(a, menus::FILE_SAVE_VERSION)),
    k(Any, "Open Version", "Ctrl+Shift+O", |a| {
        if a.state.session.path.is_none() {
            return Some("This session has no version yet: save it first".into());
        }
        does(a.revert_to_backup())
    }),
    k(Any, "Close Session", "Ctrl+Shift+W", |a| file(a, menus::FILE_NEW)),
    k(Any, "Import...", "Ctrl+I", |a| popup(a, crate::lune_menus::import_items(&a.state))),
    k(Any, "Export Session", "Ctrl+Shift+E", |a| does(crate::zipped_ui::export_dialog(a))),
    k(Any, "Export Mixdown", "Ctrl+Alt+B", |a| file(a, menus::FILE_EXPORT)),
    k(Any, "Undo", "Ctrl+Z", |a| does(a.undo_key(false))),
    k(Any, "Redo", "Ctrl+Shift+Z", |a| Some(crate::history_ui::ctrl_shift_z(&mut a.state))),
    k(Any, "Settings...", "Ctrl+, or Ctrl+F5", |a| does(a.open_settings(crate::views::settings::AUDIO))),
    k(Any, "Quit", "Ctrl+Q", |a| file(a, menus::FILE_EXIT)),
    // WINDOWS
    k(Any, "Toggle Timeline/Mixer", "Ctrl+= or Ctrl+Num =", |a| view(a, if a.state.docked() == Some(Win::Mixer) { Win::Playlist } else { Win::Mixer })),
    k(Any, "Show Timeline", "Ctrl+F1", |a| view(a, Win::Playlist)),
    k(Any, "Show Mixer", "Ctrl+F2", |a| view(a, Win::Mixer)),
    k(Any, "Show Clip Editor", "Ctrl+F3", |a| lune(a, LHit::View(Win::PianoRoll))),
    k(Any, "Show Instrument Rack", "Ctrl+F4", |a| act(a, Action::ToggleWin(Win::ChannelRack))),
    k(Any, "Show/Hide Browser", "` or Alt+F8", |a| act(a, Action::ToggleWin(Win::Browser))),
    k(Any, "Next Tab", "Alt+`", |a| does(a.lune_tab(1))),
    k(Any, "Previous Tab", "Alt+Shift+`", |a| does(a.lune_tab(-1))),
    k(Any, "New Window", "Ctrl+Shift+=", |a| {
        let on = !a.state.is_detached(Win::Mixer);
        pl::run(a, Cmd::Detach(Win::Mixer, on))
    }),
    k(Any, "Next Window", "Ctrl+`", |a| {
        if let Some(&w) = a.state.z.iter().find(|&&w| cycles(w)) {
            a.state.raise(w);
        }
        None
    }),
    k(Any, "Previous Window", "Ctrl+Shift+`", |a| {
        let z = &mut a.state.z;
        if let Some(i) = z.iter().rposition(|&w| cycles(w)) {
            let w = z.remove(i);
            z.insert(0, w);
        }
        None
    }),
    k(Any, "Close", "Ctrl+W", |a| match a.state.z.last().copied() {
        Some(w) if a.state.docked() != Some(w) => act(a, Action::CloseWin(w)),
        _ => None,
    }),
    k(Any, "Show/Hide Floating Windows", "Shift+W", |a| does(a.lune_floating())),
    k(Any, "Toggle Full Screen", "Ctrl+Shift+F", |a| act(a, Action::Maximize)),
    k(Any, "Manage Extensions", "Ctrl+Alt+L", |a| does(a.open_settings(crate::views::settings::PLUGINS))),
    k(Any, "Workflow Bar", "", |a| lune(a, LHit::CloseBar)),
    k(Any, "Show Keyboard Shortcuts...", "F1", |a| does(show(a))),
    // TRACKS
    k(Any, "New Tracks", "Ctrl+Shift+N", |a| popup(a, crate::lune_menus::new_track_items(&a.state))),
    k(Any, "New Instrument", "Ctrl+Shift+I", |a| {
        let t = pl::track_after_used(&a.state);
        let items = crate::track_links_ui::mode_items(&a.state, t, |m| Cmd::TrackMode(t, m));
        popup(a, items)
    }),
    k(Any, "Create Bus", "Ctrl+Shift+B", |a| {
        let n = mx::inserts(&a.state.session) + 1;
        mx::run(a, MCmd::InsertOne(n))
    }),
    k(Any, "New Track From Preset", "Ctrl+Shift+P", |a| popup(a, crate::lune_menus::preset_items(&a.state))),
    k(Any, "Save Track As Preset", "Alt+Shift+P", |a| {
        let n = a.state.selected_mixer;
        mx::run(a, MCmd::SaveState(n))
    }),
    k(Any, "Find Track", "Ctrl+Alt+F", |a| popup(a, le::track_items(&a.state))),
    k(Any, "Toggle Track Record Enable", "Shift+R", arm),
    k(Any, "Toggle Track Input Monitoring", "Shift+T", |a| {
        let all = strips(a);
        does(all.first().map_or((), |&n| a.lune_listen(n, &all)))
    }),
    k(Any, "Toggle Input Monitor for Record Tracks", "Alt+K", |a| lune(a, LHit::AllListen)),
    k(Any, "Toggle Track Solo", "Shift+S", |a| match (front(a), rows_of(a), strips(a)) {
        (Timeline, r, _) if r.len() == 1 => lune(a, LHit::RowSolo(r[0])),
        (_, _, n) if n.len() == 1 => lune(a, LHit::Solo(n[0])),
        (_, _, n) => does(mx::solo_set(&mut a.state, &n, false, true)),
    }),
    k(Any, "Toggle Track Mute", "Shift+M", |a| {
        if front(a) == Console {
            let n = a.state.selected_mixer;
            return lune(a, LHit::On(n, mx::MHit::Led(n)));
        }
        let rows = rows_of(a);
        let on = |a: &App, t: u16| pl::track_on(&a.state.session, t);
        let any = rows.iter().any(|&t| on(a, t));
        for t in rows {
            if on(a, t) == any {
                pl::toggle_track(&mut a.state, t);
            }
        }
        None
    }),
    k(Any, "Duplicate", "Alt+D", |a| {
        let rows = rows_of(a);
        crate::playlist_merge::clone_tracks(&mut a.state, &rows, true)
    }),
    k(Any, "Duplicate Without Content", "Alt+Shift+D", |a| {
        let rows = rows_of(a);
        crate::playlist_merge::clone_tracks(&mut a.state, &rows, false)
    }),
    k(Any, "Delete Selected Tracks", "Ctrl+Shift+Del", |a| {
        let strips = if front(a) == Console { strips(a) } else { Vec::new() };
        let rows = rows_of(a);
        lt::run(a, TCmd::DeleteTracks(rows, strips))
    }),
    k(Any, "Create Folder from Selection", "Ctrl+Shift+D", |a| lt::run(a, TCmd::Folder)),
    k(Any, "New Track Group", "Ctrl+G", |a| lt::run(a, TCmd::Group)),
    k(Any, "Suspend Groups", "Ctrl+Shift+G", |a| does(a.toggle_groups())),
    k(Any, "New Version For Selected Tracks", "Ctrl+\\", |a| versions(a, false, false)),
    k(Any, "New Version For All Tracks", "Ctrl+Shift+\\", |a| versions(a, true, false)),
    k(Any, "Duplicate Version For Selected Tracks", "Ctrl+Alt+\\", |a| versions(a, false, true)),
    k(Any, "Duplicate Version For All Tracks", "Ctrl+Alt+Shift+\\", |a| versions(a, true, true)),
    k(Any, "Next Version", "Shift+Up", |a| lt::run(a, TCmd::Step(a.state.playlist.track, true))),
    k(Any, "Previous Version", "Shift+Down", |a| lt::run(a, TCmd::Step(a.state.playlist.track, false))),
    k(Any, "Freeze", "Alt+F", |a| lt::run(a, TCmd::Freeze(a.state.playlist.track, lt::ALL))),
    k(Timeline, "Navigate Selected Lane Views Left", "Ctrl+Alt+Left", |a| lanes(a, |l, r| l.next_lane(r, -1), false)),
    k(Timeline, "Navigate Selected Lane Views Right", "Ctrl+Alt+Right", |a| lanes(a, |l, r| l.next_lane(r, 1), false)),
    k(Timeline, "Toggle Selected Lane Views", "-", |a| lanes(a, |l, r| l.other_lane(r), false)),
    // VIEW
    k(Timeline, "Toggle All Lane Views", "Alt+-", |a| lanes(a, |l, r| l.other_lane(r), true)),
    held(Any, "Zoom In", "Ctrl+] or T", |a| zoom(a, true)),
    held(Any, "Zoom Out", "Ctrl+[ or R", |a| zoom(a, false)),
    k(Timeline, "Frame Selection", "E", le::zoom_selection),
    k(Timeline, "Frame Entire Session", "Ctrl+Alt+Shift+Down", |a| does(le::zoom_song(a))),
    held(Timeline, "Zoom In Audio", "Ctrl+Alt+]", |a| waves(a, 1.25)),
    held(Timeline, "Zoom Out Audio", "Ctrl+Alt+[", |a| waves(a, 0.8)),
    k(Timeline, "Reset Audio Zoom", "Ctrl+Alt+Shift+[", |a| waves(a, 0.0)),
    held(Timeline, "Increase Selected Track Heights", "Ctrl+Up", |a| heights(a, 8.0, false)),
    held(Timeline, "Decrease Selected Track Heights", "Ctrl+Down", |a| heights(a, -8.0, false)),
    held(Timeline, "Increase All Track Heights", "Ctrl+Alt+Up", |a| heights(a, 8.0, true)),
    held(Timeline, "Decrease All Track Heights", "Ctrl+Alt+Down", |a| heights(a, -8.0, true)),
    k(Timeline, "Scroll To Selection Start", "Left or Q", |a| does(le::scroll_edge(a, false))),
    k(Timeline, "Scroll To Selection Stop", "Right or W", |a| does(le::scroll_edge(a, true))),
    k(Timeline, "Extend Scroll To Left Selection", "Shift+Left", |a| does(le::scroll_reach(a, false))),
    k(Timeline, "Extend Scroll To Right Selection", "Shift+Right", |a| does(le::scroll_reach(a, true))),
    k(Any, "Clip List", "Alt+C", |a| lune(a, LHit::Clips)),
    k(Any, "Compact Channels", "", |a| lune(a, LHit::Small)),
    // NAVIGATION
    k(Timeline, "Select All", "Ctrl+A", |a| does(le::select_all(a, true))),
    k(Any, "Select All Tracks", "Ctrl+Shift+A", |a| does(le::select_all(a, false))),
    k(Timeline, "Set Selection Start", "Down", |a| does(le::mark_head(a, true))),
    k(Timeline, "Set Selection Stop", "Up", |a| does(le::mark_head(a, false))),
    held(Timeline, "Move Up", "P", |a| does(le::go_track(a, -1, false))),
    held(Timeline, "Move Down", ";", |a| does(le::go_track(a, 1, false))),
    held(Timeline, "Extend Up", "Shift+P", |a| does(le::go_track(a, -1, true))),
    held(Timeline, "Extend Down", "Shift+;", |a| does(le::go_track(a, 1, true))),
    held(Any, "Move To Previous Bar", "[ or Num 1", |a| le::go(a, To::Bar, false, false)),
    held(Any, "Move To Next Bar", "] or Num 2", |a| le::go(a, To::Bar, true, false)),
    held(Timeline, "Extend To Previous Bar", "Shift+[ or Shift+Num 1", |a| le::go(a, To::Bar, false, true)),
    held(Timeline, "Extend To Next Bar", "Shift+] or Shift+Num 2", |a| le::go(a, To::Bar, true, true)),
    held(Timeline, "Move To Next Clip Edge", "'", |a| le::go(a, To::Edge, true, false)),
    held(Timeline, "Move To Previous Clip Edge", "L", |a| le::go(a, To::Edge, false, false)),
    held(Timeline, "Extend To Next Clip Edge", "Shift+'", |a| le::go(a, To::Edge, true, true)),
    held(Timeline, "Extend To Previous Clip Edge", "Shift+L", |a| le::go(a, To::Edge, false, true)),
    // Windows keeps Alt+Tab for itself: with Ctrl in its place too.
    held(Timeline, "Move To Next Transient", "Tab", |a| le::go(a, To::Hit, true, false)),
    held(Timeline, "Move To Previous Transient", "Ctrl+Tab or Alt+Tab", |a| le::go(a, To::Hit, false, false)),
    held(Timeline, "Extend To Next Transient", "Shift+Tab", |a| le::go(a, To::Hit, true, true)),
    held(Timeline, "Extend To Previous Transient", "Ctrl+Shift+Tab or Alt+Shift+Tab", |a| le::go(a, To::Hit, false, true)),
    k(Timeline, "Extend To Next Marker", "Ctrl+Alt+Shift+'", |a| le::go(a, To::Marker, true, true)),
    k(Timeline, "Extend To Previous Marker", "Ctrl+Alt+Shift+;", |a| le::go(a, To::Marker, false, true)),
    k(Timeline, "Extend To Session Start", "Shift+Enter", |a| le::go(a, To::Limit, false, true)),
    k(Timeline, "Extend To Session End", "Alt+Shift+Enter", |a| le::go(a, To::Limit, true, true)),
    held(Timeline, "Nudge Left", ", or Num -", |a| nudge(a, -1)),
    held(Timeline, "Nudge Right", ". or Num +", |a| nudge(a, 1)),
    held(Timeline, "Nudge Left 2X", "M", |a| nudge(a, -2)),
    held(Timeline, "Nudge Right 2X", "/", |a| nudge(a, 2)),
    k(Timeline, "Nudge Left 1 Bar", "", |a| nudge_bar(a, -1)),
    k(Timeline, "Nudge Right 1 Bar", "", |a| nudge_bar(a, 1)),
    k(Timeline, "Nudge To Prev Clip", "", |a| le::nudge_to_clip(a, false)),
    k(Timeline, "Nudge To Next Clip", "", |a| le::nudge_to_clip(a, true)),
    // EDIT
    k(Timeline, "Cut", "Ctrl+X or X", |a| le::cut(a, false)),
    k(Timeline, "Copy", "Ctrl+C or C", le::copy),
    k(Timeline, "Paste", "Ctrl+V or V", |a| le::paste(a, false)),
    k(Timeline, "Clear", "Del", |a| le::clear(a, false)),
    k(Timeline, "Delete", "Ctrl+Del", |a| le::clear(a, false)),
    k(Timeline, "Duplicate Selection", "Ctrl+D", |a| le::duplicate(a, false)),
    k(Timeline, "Shift Cut", "Shift+X", |a| le::cut(a, true)),
    k(Timeline, "Shift Clear", "Shift+Del", |a| le::clear(a, true)),
    k(Timeline, "Shift Paste", "Shift+V", |a| le::paste(a, true)),
    k(Timeline, "Shift Duplicate", "Shift+D", |a| le::duplicate(a, true)),
    k(Timeline, "Shift Insert Time", "Shift+I", le::insert_time),
    k(Timeline, "Mute Selection", "Ctrl+M", le::mute),
    k(Timeline, "Separate Selection", "Ctrl+E or B", le::split),
    k(Timeline, "Heal Separation", "Ctrl+H", le::heal),
    k(Timeline, "Strip Silence...", "Ctrl+Shift+X", |a| popup(a, crate::lune_menus::silence_items())),
    k(Timeline, "Consolidate Selection", "Alt+Shift+3 or Alt+Shift+Num 3", |a| le::consolidate(a, false)),
    k(Timeline, "Consolidate Signal", "Ctrl+Alt+Shift+3 or Ctrl+Alt+Shift+Num 3", |a| le::consolidate(a, true)),
    k(Timeline, "Quantize", "Ctrl+U", |a| on_clips(a, Cmd::QuantizeStarts)),
    k(Any, "Quantize Settings", "Ctrl+Shift+U", |a| {
        let (x, y) = a.mouse;
        a.state.playlist.popup = Some(pl::snap_menu(&a.state, x, y));
        None
    }),
    k(Timeline, "Reverse Selection", "Ctrl+Shift+R", |a| on_clips(a, Cmd::ReverseSelected)),
    k(Timeline, "Trim Clip To Selection", "Ctrl+T", |a| le::trim(a, Trim::Both)),
    k(Timeline, "Trim From Clip Start", "A", |a| le::trim(a, Trim::Start)),
    k(Timeline, "Trim From Clip End", "S", |a| le::trim(a, Trim::End)),
    k(Timeline, "Create Fades", "Ctrl+F or F", |a| le::fade(a, Trim::Both)),
    k(Timeline, "Fade To Clip Start", "D", |a| le::fade(a, Trim::Start)),
    k(Timeline, "Fade To Clip Stop", "G", |a| le::fade(a, Trim::End)),
    k(Timeline, "Write Control Value", "Ctrl+/", |a| lt::write_value(a, false)),
    k(Timeline, "Trim Control Value", "Ctrl+Alt+/", |a| lt::write_value(a, true)),
    // GRID AND NUDGE
    k(Any, "Toggle Snap To Grid", "Shift+\\ or Alt+Shift+/", |a| Some(crate::snap::toggle(&mut a.state))),
    k(Any, "Toggle Relative Grid Snap", "", |a| {
        a.state.lune.relative = !a.state.lune.relative;
        does(a.state.lune.keep())
    }),
    k(Timeline, "Increase Grid", "Shift+= or Shift+Num +", |a| grid(a, -1)),
    k(Timeline, "Decrease Grid", "Shift+- or Shift+Num -", |a| grid(a, 1)),
    k(Timeline, "Increment Nudge Value", "Ctrl+Alt+= or Ctrl+Alt+Num +", |a| nudge_step(a, -1)),
    k(Timeline, "Decrement Nudge Value", "Ctrl+Alt+- or Ctrl+Alt+Num -", |a| nudge_step(a, 1)),
    held(Timeline, "Shift Nudge Left", "Shift+,", |a| le::shift_nudge(a, -le::nudge_ticks(&a.state))),
    held(Timeline, "Shift Nudge Right", "Shift+.", |a| le::shift_nudge(a, le::nudge_ticks(&a.state))),
    held(Timeline, "Nudge Content Left", "Alt+,", |a| le::nudge_content(a, -le::nudge_ticks(&a.state))),
    held(Timeline, "Nudge Content Right", "Alt+.", |a| le::nudge_content(a, le::nudge_ticks(&a.state))),
    held(Timeline, "Nudge Content Left 2X", "Ctrl+Alt+,", |a| le::nudge_content(a, -2 * le::nudge_ticks(&a.state))),
    held(Timeline, "Nudge Content Right 2X", "Ctrl+Alt+.", |a| le::nudge_content(a, 2 * le::nudge_ticks(&a.state))),
    k(Timeline, "Group Clips", "Ctrl+Alt+G", |a| on_clips(a, Cmd::GroupClips)),
    k(Timeline, "Ungroup Clips", "Ctrl+Alt+Shift+G", |a| on_clips(a, Cmd::UngroupClips)),
    k(Timeline, "Transpose Clip Up", "Alt+Up", |a| on_clips(a, Cmd::PitchSelected(1))),
    k(Timeline, "Transpose Clip Down", "Alt+Down", |a| on_clips(a, Cmd::PitchSelected(-1))),
    k(Timeline, "Select Time Around Clips", "Ctrl+Alt+A", |a| match le::selection(&a.state) {
        Some(r) => {
            a.state.lune.range = Some((r.from, r.to));
            None
        }
        None => Some(le::NOTHING.into()),
    }),
    // RENDER
    k(Any, "Bounce", "Ctrl+B", |a| {
        let rows = rows_of(a);
        lt::bounce(a, rows, None)
    }),
    k(Any, "Bounce Range", "Alt+B", |a| {
        let Some(r) = le::selection(&a.state) else { return Some(le::NOTHING.into()) };
        lt::bounce(a, (r.top..=r.bottom).collect(), Some((r.from, r.to)))
    }),
    k(Any, "Bounce Settings", "Alt+Shift+B", |a| popup(a, crate::lune_menus::bounce_items(&a.state))),
    k(Timeline, "Bounce The Whole Mix There", "", bounce_mix),
    k(Timeline, "Export Clips", "Ctrl+Shift+K", |a| lt::run(a, TCmd::ExportClips)),
    // CONSOLE
    held(Console, "Mixer Scroll Left", "Left", |a| does(a.lune_scroll(-1.0))),
    held(Console, "Mixer Scroll Right", "Right", |a| does(a.lune_scroll(1.0))),
    held(Console, "Mixer Bank Left", "Ctrl+Left", |a| does(a.lune_scroll(-8.0))),
    held(Console, "Mixer Bank Right", "Ctrl+Right", |a| does(a.lune_scroll(8.0))),
    k(Console, "Mixer Far Left", "Ctrl+Alt+Left", |a| does(a.lune_scroll(-1e6))),
    k(Console, "Mixer Far Right", "Ctrl+Alt+Right", |a| does(a.lune_scroll(1e6))),
    // CLIP EDITOR
    k(Midi, "Default Tool", "1 or Num 1", |a| tool(a, Tool::Select)),
    k(Midi, "Pencil Tool", "2 or Num 2", |a| tool(a, Tool::Draw)),
    k(Midi, "Paint Tool", "3 or Num 3", |a| tool(a, Tool::Paint)),
    k(Midi, "Velocity Tool", "4 or Num 4", |a| tool(a, Tool::Velocity)),
    k(Midi, "Erase Tool", "5 or Num 5", |a| tool(a, Tool::Delete)),
    // NOTES
    held(Midi, "Transpose Semitone Up", "Up", |a| studio(a, "Shift+Up")),
    held(Midi, "Transpose Semitone Down", "Down", |a| studio(a, "Shift+Down")),
    held(Midi, "Transpose Octave Up", "Shift+Up", |a| studio(a, "Ctrl+Up")),
    held(Midi, "Transpose Octave Down", "Shift+Down", |a| studio(a, "Ctrl+Down")),
    k(Midi, "Select All Notes", "Ctrl+A", |a| studio(a, "Ctrl+A")),
    k(Midi, "Cut Notes", "Ctrl+X or X", |a| studio(a, "Ctrl+X")),
    k(Midi, "Copy Notes", "Ctrl+C or C", |a| studio(a, "Ctrl+C")),
    k(Midi, "Paste Notes", "Ctrl+V or V", |a| studio(a, "Ctrl+V")),
    k(Midi, "Clear Notes", "Del or Ctrl+Del", |a| studio(a, "Del")),
    k(Midi, "Duplicate Notes", "Ctrl+D", |a| crate::piano_tools::run(a, NCmd::Duplicate)),
    held(Midi, "Nudge Notes Left", ", or Num -", |a| studio(a, "Shift+Left")),
    held(Midi, "Nudge Notes Right", ". or Num +", |a| studio(a, "Shift+Right")),
    held(Midi, "Scroll Left", "Left", |a| studio(a, "Left")),
    held(Midi, "Scroll Right", "Right", |a| studio(a, "Right")),
    k(Midi, "Quantize Notes", "Ctrl+U", |a| crate::piano_tools::run(a, NCmd::Quantize { strength: 100, starts_only: false })),
    k(Midi, "Quantize Notes Settings", "Ctrl+Shift+U", |a| crate::piano_tools::run(a, NCmd::Dialog(crate::piano_dlg::Tool::Quantize))),
    k(Midi, "Mute Notes", "Ctrl+M", |a| {
        let notes = crate::piano::notes(&a.state.session);
        let on = crate::piano::targets(&a.state).iter().filter_map(|&i| notes.get(i)).any(|n| !n.muted());
        crate::piano_tools::run(a, NCmd::Mute(on))
    }),
    k(Midi, "Heal Notes", "Ctrl+H", |a| crate::piano_tools::run(a, NCmd::Glue)),
    k(Midi, "Separate Notes", "Ctrl+E or B", |a| crate::piano_tools::run(a, NCmd::QuickChop)),
    k(Midi, "Legato", "Ctrl+Alt+Shift+L", |a| crate::piano_tools::run(a, NCmd::Legato)),
    k(Midi, "Group Notes", "Ctrl+Alt+G", |a| crate::piano_tools::run(a, NCmd::Group)),
    k(Midi, "Ungroup Notes", "Ctrl+Alt+Shift+G", |a| crate::piano_tools::run(a, NCmd::Ungroup)),
];

/// TRANSPORT ▸ : the song stops where it is, instead of going back to where it started.
pub const PLAY_FROM_STOP: &str = "Play From Stop Location";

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

/// Play; or stop, as the stop mode says or (`other`) the other way: back to where it started, or right there.
fn play_stop(a: &mut App, other: bool) -> Option<String> {
    if !a.state.session.transport.playing() {
        return act(a, Action::Play);
    }
    let mode = a.state.lune.stop_here;
    a.state.lune.stop_here = mode != other;
    a.act(Action::Stop);
    a.state.lune.stop_here = mode;
    None
}

fn recent(a: &mut App) -> Option<String> {
    let items = crate::lune_menus::recent_items();
    popup(a, items)
}

/// The windows Ctrl+` goes through.
fn cycles(w: Win) -> bool {
    !matches!(w, Win::Browser | Win::Hosted(_))
}

/// The timeline's selected tracks, those of the selected strips on the console.
fn rows_of(a: &App) -> Vec<u16> {
    lt::rows(&a.state, front(a) == Console)
}

/// The view `to` picks, on the selected tracks or on all that have a mixer track of their own.
fn lanes(a: &mut App, to: fn(&crate::lune::Lune, &[u16]) -> crate::lune::Lane, all: bool) -> Option<String> {
    let mut rows = if all { lt::used(&a.state) } else { rows_of(a) };
    let heard = crate::lune::heard(&a.state, &rows);
    let mut of = heard.iter().map(|h| matches!(h, crate::lune::Heard::On(_)));
    rows.retain(|_| of.next().unwrap_or(false));
    let l = to(&a.state.lune, &rows);
    rows.into_iter().for_each(|t| lt::show_lane(a, t, l));
    None
}

/// The mixer tracks a command on the selected tracks is for.
fn strips(a: &App) -> Vec<u16> {
    lt::strips(&a.state, front(a) == Console)
}

fn versions(a: &mut App, all: bool, copy: bool) -> Option<String> {
    let rows = if all { lt::used(&a.state) } else { rows_of(a) };
    lt::new_versions(&mut a.state, &rows, copy)
}

fn tool(a: &mut App, t: Tool) -> Option<String> {
    (a.state.piano.tool, a.state.piano.overlay) = (t, None);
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
    let all = strips(a);
    if let ([n], Console) = (&all[..], front(a)) {
        if mx::receives(&a.state.session, *n) {
            return lune(a, LHit::Spill(*n));
        }
    }
    let on = all.iter().all(|&n| mx::track(&a.state.session, n).is_some_and(|m| m.armed));
    a.arm_tracks(&all, !on)
}

fn zoom(a: &mut App, closer: bool) -> Option<String> {
    if front(a) == Midi { studio(a, if closer { "PageUp" } else { "PageDown" }) } else { lune(a, LHit::Zoom(closer)) }
}

fn waves(a: &mut App, by: f32) -> Option<String> {
    let w = &mut a.state.lune.waves;
    *w = if by == 0.0 { 1.0 } else { (*w * by).clamp(0.2, 20.0) };
    Some(format!("Waveforms drawn at {:.0} %", *w * 100.0))
}

fn heights(a: &mut App, by: f32, all: bool) -> Option<String> {
    let rows = rows_of(a);
    let s = &mut a.state;
    let now = s.playlist.row_h;
    if all {
        s.playlist.row_h = (now + by).clamp(pl::ROW_MIN, pl::ROW_MAX);
        s.lune.heights.clear();
    } else {
        for t in rows {
            let h = s.lune.heights.entry(t).or_insert(now);
            *h = (*h + by).clamp(pl::ROW_MIN, pl::ROW_MAX);
        }
    }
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

fn nudge_bar(a: &mut App, by: i64) -> Option<String> {
    let bar = i64::from(a.state.session.project.bar_ticks().max(1));
    le::nudge(a, by * bar)
}

fn nudge_step(a: &mut App, by: i32) -> Option<String> {
    let l = &mut a.state.lune;
    l.nudge = (l.nudge as i32 + by).clamp(0, le::NUDGES.len() as i32 - 1) as usize;
    Some(format!("Nudge: {}", le::NUDGES[l.nudge].0))
}

/// An arranger command on the clips of the selection.
fn on_clips(a: &mut App, c: Cmd) -> Option<String> {
    le::take(&mut a.state);
    if a.state.playlist.sel.is_empty() {
        return Some(le::NOTHING.into());
    }
    pl::run(a, c)
}

/// Every track over the selection's stretch, as heard, to one clip on a free track; what it is made of is muted.
fn bounce_mix(a: &mut App) -> Option<String> {
    let Some(r) = le::selection(&a.state) else { return Some(le::NOTHING.into()) };
    let s = &mut a.state;
    let looped = s.playlist.range.replace((r.from, r.to));
    s.playlist.sel.clear();
    let said = pl::run(a, Cmd::Consolidate);
    a.state.playlist.range = looped;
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
    keys.split(" or ").filter(|k| !k.is_empty()).map(|key| {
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
const PAD_SIGNS: [(KeyCode, &str); 4] = [(KeyCode::NumpadAdd, "Num +"), (KeyCode::NumpadSubtract, "Num -"), (KeyCode::NumpadEqual, "Num ="), (KeyCode::NumpadEnter, "Num Enter")];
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
        _ if PAD_SIGNS.iter().any(|p| Some(p.0) == app.code) => return PAD_SIGNS.iter().filter(|p| Some(p.0) == app.code).map(|p| p.1.to_string()).collect(),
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
        // What a view does with a key goes before what the program does with it.
        [on, Any].iter().find_map(|&on| KEYS.iter().position(|k| k.on == on && combos(k.keys).any(|x| x == c)))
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

/// The keys beside the entry `label` of Studio's menus: those of LUNA's command that does the same.
pub fn beside_studio(label: &str) -> &'static str {
    of(match label {
        "New" => "New Session",
        "Open..." => "Open Session",
        "Save new version" => "New Version",
        "Export audio..." => "Export Mixdown",
        "Exit" => "Quit",
        "Playlist" => "Show Timeline",
        "Piano roll" => "Show Clip Editor",
        "Channel rack" => "Show Instrument Rack",
        "Mixer" => "Show Mixer",
        "Browser" => "Show/Hide Browser",
        "Audio settings" => "Settings...",
        "Metronome" => "Toggle Metronome",
        same => same,
    })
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
        Cmd::Cut => of("Cut"),
        Cmd::Copy => of("Copy"),
        Cmd::Paste => of("Paste"),
        Cmd::Duplicate => of("Duplicate Selection"),
        Cmd::Delete => of("Clear"),
        Cmd::Undo => of("Undo"),
        Cmd::GroupClips => of("Group Clips"),
        Cmd::UngroupClips => of("Ungroup Clips"),
        Cmd::SelectAll => of("Select All"),
        Cmd::ZoomIn => of("Zoom In"),
        Cmd::ZoomOut => of("Zoom Out"),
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
    PItem::new(name, cmd).key(of(name)).own()
}

fn item(i: usize) -> PItem {
    PItem::new(KEYS[i].name, Cmd::LuneKey(i)).key(KEYS[i].keys).own()
}

/// The place of the shortcut `name` in the table.
pub fn place(name: &str) -> usize {
    KEYS.iter().position(|k| k.name == name).unwrap_or_else(|| panic!("no shortcut {name}"))
}

/// A menu's entry for the shortcut `name`, with the first of its keys.
pub fn entry(name: &str) -> PItem {
    let i = place(name);
    item(i).key(KEYS[i].keys.split(" or ").next().unwrap_or(""))
}

/// The shortcut `name`, for a control that does the same.
pub fn at(name: &str) -> Action {
    Action::Lune(LHit::Key(place(name)))
}

/// The commands of the timeline and of the whole program that are not among `labels`.
#[cfg(test)]
pub fn missing(labels: &[String]) -> Vec<&'static str> {
    KEYS.iter().filter(|k| matches!(k.on, Any | Timeline) && !labels.iter().any(|l| l == k.name)).map(|k| k.name).collect()
}

/// The timeline's right-click menu, above the clip's own entries.
pub fn edit_items(clip: bool) -> Vec<PItem> {
    let of = |names: &[&str]| names.iter().map(|n| entry(n)).collect::<Vec<_>>();
    let mut items = of(&["Cut", "Copy", "Paste", "Duplicate Selection", "Clear"]);
    items.push(PItem::sep());
    items.extend(of(&["Separate Selection", "Heal Separation", "Trim Clip To Selection", "Create Fades", "Mute Selection", "Group Clips", "Consolidate Selection", "Consolidate Signal", "Reverse Selection", "Export Clips"]));
    items.push(PItem::sub("Strip Silence", crate::lune_menus::silence_items().split_off(1)).own());
    items.push(PItem::sep());
    items.extend(of(&["Shift Insert Time", "Shift Clear"]));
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
        items.push(PItem::head(name).own());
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
                let known = c.key.chars().count() == 1 || NAMED.iter().any(|n| n.1 == c.key) || PAD_SIGNS.iter().any(|p| p.1 == c.key) || c.key.strip_prefix("Num ").is_some_and(|d| d.len() == 1);
                assert!(known, "{}: {}", k.name, k.keys);
                let twin = seen.iter().find(|(on, x, _)| *x == c && *on == k.on);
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
        assert_eq!(on(KeyCode::KeyQ, Some('a'), ch("a"), true, false, false, Timeline), Some("Select All"));
        // ^ is a dead key at the place of [.
        assert_eq!(on(KeyCode::BracketLeft, None, Key::Dead(Some('^')), false, false, false, Timeline), Some("Move To Previous Bar"));
        assert_eq!(on(KeyCode::BracketRight, Some('$'), ch("$"), true, false, false, Timeline), Some("Zoom In"));
        // , is where M is in America, ; where , is, : where . is.
        assert_eq!(on(KeyCode::KeyM, Some(','), ch(","), false, false, false, Timeline), Some("Nudge Left"));
        assert_eq!(on(KeyCode::Comma, Some(';'), ch(";"), false, false, false, Timeline), Some("Move Down"));
        assert_eq!(on(KeyCode::Period, Some(':'), ch(":"), false, false, false, Timeline), Some("Nudge Right"));
        assert_eq!(on(KeyCode::Semicolon, Some('m'), ch("m"), true, false, false, Timeline), Some("Mute Selection"));
        assert_eq!(on(KeyCode::Digit3, Some('"'), ch("3"), false, true, true, Timeline), Some("Consolidate Selection"));
        assert_eq!(on(KeyCode::Numpad3, Some('3'), ch("3"), false, false, false, Timeline), Some("Toggle Record"));
        assert_eq!(on(KeyCode::NumpadAdd, Some('+'), ch("+"), true, true, false, Timeline), Some("Increment Nudge Value"));
        // The key left of 1, ² on it.
        assert_eq!(on(KeyCode::Backquote, Some('²'), ch("²"), true, false, false, Timeline), Some("Next Window"));
        // The same key in another view.
        assert_eq!(on(KeyCode::ArrowUp, None, Key::Named(NamedKey::ArrowUp), false, false, false, Midi), Some("Transpose Semitone Up"));
        assert_eq!(on(KeyCode::Numpad3, Some('3'), ch("3"), false, false, false, Midi), Some("Paint Tool"));
        assert_eq!(on(KeyCode::ArrowUp, None, Key::Named(NamedKey::ArrowUp), false, false, true, Timeline), Some("Next Version"));
    }
}
