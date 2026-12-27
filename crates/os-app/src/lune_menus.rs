// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The menus of the interface Lune, in LUNA's order and words, and the lists its commands open. A command is written
//! once, with its key, in `lune_keys`; Studio's own menus stay within reach in the first one.

use crate::app::{Action, App, State, Win};
use crate::lune::{Ears, Flow, LHit, Lane, List, Row, Side, Source, ROLLS};
use crate::lune_keys::{self, entry};
use crate::lune_tracks::{TCmd, FLOORS};
use crate::mixer::{self as mx, MCmd};
use crate::playlist::{Cmd, Mark, PItem, Popup};
use crate::record::Opt;
use crate::views::menus;

/// The menus of the caption row.
pub const TITLES: [&str; 11] = ["ONIRIQUE", "File", "Edit", "Track", "Mixing", "Assistant", "Transport", "Navigation", "View", "Windows", "Help"];
/// The one with the project's files.
pub const FILE: usize = 1;

/// The entry `label`, which does what a click on `action` does.
pub fn act(label: &'static str, action: Action) -> PItem {
    PItem::new(label, Cmd::Lune(TCmd::Do(Box::new(action))))
}

/// The entry `label` of Studio's menu `menu`.
fn studio(menu: usize, label: &'static str) -> PItem {
    act(label, menu_action(menu, label))
}

/// What stops every sound: Studio's "Stop sound".
pub fn panic() -> Action {
    menu_action(menus::OPTIONS_MENU, "Stop sound")
}

/// What the entry `label` of Studio's menu `menu` does.
pub fn menu_action(menu: usize, label: &str) -> Action {
    let i = (0..).map_while(|i| menus::item_at(menu, i)).position(|it| it.label == label);
    Action::MenuItem(menu, i.unwrap_or(usize::MAX))
}

fn check(it: PItem, on: bool) -> PItem {
    it.mark(Mark::Check(on))
}

fn sub(label: &'static str, items: Vec<PItem>) -> PItem {
    PItem::sub(label, items).own()
}

/// The entries of the shortcuts `names`, a line where a name is empty.
fn list(names: &[&str]) -> Vec<PItem> {
    names.iter().map(|n| if n.is_empty() { PItem::sep() } else { entry(n) }).collect()
}

/// The entries of menu `i`.
pub fn items(app: &App, i: usize) -> Vec<PItem> {
    let s = &app.state;
    let l = &s.lune;
    let store = crate::settings_file::store();
    let hit = |label: &'static str, h: LHit| act(label, Action::Lune(h)).own();
    match TITLES[i] {
        "ONIRIQUE" => {
            let open = |m: usize, label: &'static str| act(label, Action::Menu(m));
            vec![
                studio(menus::HELP_MENU, "About..."),
                studio(menus::HELP_MENU, "Check for updates"),
                studio(menus::HELP_MENU, "ONIRIQUE account..."),
                PItem::sep(),
                entry("Settings..."),
                act("Theme settings", Action::MenuItem(menus::OPTIONS_MENU, theme_settings())),
                PItem::sub("Studio's menus", vec![open(0, "FILE"), open(menus::ADD_MENU, "ADD"), open(3, "PATTERNS"), open(4, "VIEW"), open(menus::OPTIONS_MENU, "OPTIONS"), open(menus::TOOLS_MENU, "TOOLS")]),
                PItem::sep(),
                entry("Quit"),
            ]
        }
        "File" => {
            let mut v = list(&["New Session", "Open Session", "Browse All Recent", "", "Save"]);
            v.push(studio(0, "Save as..."));
            v.extend(list(&["New Version", "Open Version", "", "Close Session", "", "Import..."]));
            v.extend(list(&["Export Session"]));
            v.push(studio(0, crate::flp_export::LABEL));
            v.push(entry("Export Mixdown"));
            v.push(studio(0, crate::release_ui::LABEL));
            v
        }
        "Edit" => {
            let mut v = list(&["Undo", "Redo", "", "Cut", "Copy", "Paste", "Clear", "Delete", "Duplicate Selection"]);
            v.push(sub("Shift", list(&["Shift Cut", "Shift Clear", "Shift Paste", "Shift Duplicate", "Shift Insert Time"])));
            v.extend(list(&["", "Select All", "Select All Tracks", "Select Time Around Clips", "Mute Selection"]));
            v.push(sub("Nudge", nudge_items(s)));
            v.extend(list(&["", "Separate Selection", "Heal Separation", "Strip Silence...", "Trim Clip To Selection", "Trim From Clip Start", "Trim From Clip End"]));
            v.push(sub("Fades", list(&["Create Fades", "Fade To Clip Start", "Fade To Clip Stop"])));
            v.extend(list(&["", "Consolidate Selection", "Consolidate Signal", "Reverse Selection", "Group Clips", "Ungroup Clips", "Export Clips"]));
            v.push(sub("Transpose", list(&["Transpose Clip Up", "Transpose Clip Down"])));
            v.extend(list(&["", "Quantize", "Quantize Settings", "", "Write Control Value", "Trim Control Value"]));
            v
        }
        "Track" => {
            let mut v = list(&["New Tracks", "New Instrument", "Create Bus", "New Track From Preset", "Save Track As Preset", "", "Duplicate", "Duplicate Without Content", "Delete Selected Tracks", ""]);
            v.extend(list(&["Create Folder from Selection", "New Track Group"]));
            v.push(check(entry("Suspend Groups"), !crate::enable_groups::on()));
            v.extend(list(&["", "Toggle Track Record Enable", "Toggle Track Input Monitoring", "Toggle Input Monitor for Record Tracks", "Toggle Track Solo", "Toggle Track Mute", ""]));
            v.push(sub("Versions", list(&["New Version For Selected Tracks", "New Version For All Tracks", "Duplicate Version For Selected Tracks", "Duplicate Version For All Tracks", "", "Next Version", "Previous Version"])));
            v.push(check(act("Takes", Action::PlTakes).own(), s.playlist.takes));
            v.push(sub("Timeline View", lane_items(s, s.playlist.track)));
            v.extend(list(&["", "Freeze", "Bounce", "Bounce Range", "Bounce Settings", "", "Find Track"]));
            v
        }
        "Mixing" => {
            use os_engine::engine as e;
            let part = |label: &'static str, p: u8| check(hit(label, LHit::Bypass(p)), l.bypass & p != 0);
            let mut v = vec![part("Bypass Extensions", e::BYPASS_TAPE | e::BYPASS_SUM), part("Bypass Inserts", e::BYPASS_INSERTS), part("Bypass Sends", e::BYPASS_SENDS), PItem::sep()];
            v.push(sub("Assign Console", console_items(crate::lune_tracks::strips(s, s.docked() == Some(Win::Mixer)))));
            v.push(PItem::sep());
            v.extend([hit("Clear Solos", LHit::AllSolo), hit("Clear Mutes", LHit::AllMute), hit("Clear Overloads", LHit::AllHolds), PItem::sep()]);
            v.extend([PItem::new("New Cue Output", Cmd::Lune(TCmd::NewCue)).own(), sub("Monitor Correction", vec![check(hit("Headphones", LHit::Correct(Ears::Phones)), l.correct == Some(Ears::Phones)), check(hit("Main Monitors", LHit::Correct(Ears::Main)), l.correct == Some(Ears::Main))]), check(hit("Mono", LHit::Mono), l.mono), check(hit("Dim", LHit::Dim), l.dim), check(hit("Mute", LHit::Mute), l.mute), PItem::sep()]);
            v.extend([check(act("MIDI Learn", Action::Multilink).own(), s.multilink.on), act("ONIRIQUE STREAM", Action::Mix(crate::mixer::MHit::Stream)).own()]);
            v
        }
        "Assistant" => vec![
            act("LEVELER", Action::PlLeveler),
            studio(menus::ADD_MENU, crate::voice_ui::LABEL),
            studio(menus::TOOLS_MENU, "Chord progression tool..."),
            act("Tap tempo", Action::ToggleWin(Win::Tapper)),
            PItem::sep(),
            studio(menus::TOOLS_MENU, crate::reference_ui::LABEL),
            studio(menus::TOOLS_MENU, crate::reference_ui::CHOOSE),
        ],
        "Transport" => {
            let mut v = list(&["Toggle Playback", "Toggle Stop Mode", "Toggle Record", "Abort Recording", "Return To Zero", "Restart Playback", ""]);
            v.push(check(entry(lune_keys::PLAY_FROM_STOP), l.stop_here));
            v.push(check(entry("Loop Playback"), s.playlist.range.is_some()));
            v.extend(list(&["Update Loop", "Loop Select", ""]));
            v.push(check(entry("Toggle Metronome"), crate::metronome::on()));
            v.push(check(entry("Toggle Count-In Enabled"), Opt::Precount.on(&store)));
            v.push(check(entry("Toggle Pre/Post-Roll"), l.roll != 0));
            v.push(sub("Pre/Post-Roll Length", roll_items(s)));
            v.push(check(entry("MIDI Merge"), Opt::Blend.on(&store)));
            v.push(check(entry("MIDI Keyboard Mode"), s.toggles.contains(&"typing")));
            v.push(check(entry("Auto-Scroll"), crate::autoscroll::on()));
            v.extend(list(&["", "Align Grid", "Align Bar"]));
            v
        }
        "Navigation" => list(&[
            "Set Selection Start", "Set Selection Stop", "", "Move Up", "Move Down", "Extend Up", "Extend Down", "",
            "Move To Previous Bar", "Move To Next Bar", "Extend To Previous Bar", "Extend To Next Bar", "",
            "Move To Previous Clip Edge", "Move To Next Clip Edge", "Extend To Previous Clip Edge", "Extend To Next Clip Edge", "",
            "Move To Previous Transient", "Move To Next Transient", "Extend To Previous Transient", "Extend To Next Transient", "",
            "Create Marker", "Move To Previous Marker", "Move To Next Marker", "Extend To Previous Marker", "Extend To Next Marker", "",
            "Extend To Session Start", "Extend To Session End", "Extend Scroll To Left Selection", "Extend Scroll To Right Selection",
        ]),
        "View" => {
            let mut v = list(&["Toggle Timeline/Mixer", "Show Timeline", "Show Mixer", "Show Clip Editor", "Show/Hide Browser", "Show Instrument Rack", ""]);
            v.push(check(entry("Workflow Bar"), !l.closed));
            v.push(sub("Workflow", [Flow::Rec, Flow::Midi, Flow::Edit, Flow::Mix].map(|f| check(hit(f.name(), LHit::Flow(f)), !l.closed && l.flow == f)).to_vec()));
            v.push(sub("Mixer Rows", Row::ALL.iter().map(|&r| check(hit(r.name(), LHit::Row(r)), l.rows[r as usize])).collect()));
            v.push(check(entry("Compact Channels"), l.small));
            v.push(PItem::sep());
            v.push(sub("Track Heights", height_items(s)));
            v.push(sub("Lane Views", list(&["Navigate Selected Lane Views Left", "Navigate Selected Lane Views Right", "Toggle Selected Lane Views", "Toggle All Lane Views"])));
            v.push(sub("Audio Zoom", list(&["Zoom In Audio", "Zoom Out Audio", "Reset Audio Zoom"])));
            v.extend(list(&["Zoom In", "Zoom Out", "Frame Selection", "Frame Entire Session", "Scroll To Selection Start", "Scroll To Selection Stop", ""]));
            v.push(check(entry("Toggle Snap To Grid"), crate::playlist::grid_snap(s) != crate::playlist::Snap::None));
            v.push(check(entry("Toggle Relative Grid Snap"), l.relative));
            v.extend(list(&["Increase Grid", "Decrease Grid", ""]));
            v.push(check(entry("Clip List"), l.clips));
            v
        }
        "Windows" => list(&["New Window", "Next Window", "Previous Window", "Next Tab", "Previous Tab", "", "Show/Hide Floating Windows", "Close", "", "Toggle Full Screen", "Manage Extensions"]),
        _ => vec![
            entry("Show Keyboard Shortcuts..."),
            studio(menus::HELP_MENU, "Help index"),
            studio(menus::HELP_MENU, "What's new"),
            PItem::sep(),
            studio(menus::HELP_MENU, "Report a bug"),
            studio(menus::HELP_MENU, "Diagnostics"),
            studio(menus::HELP_MENU, "ONIRIQUE Studio website"),
        ],
    }
}

fn theme_settings() -> usize {
    (0..).map_while(|i| menus::item_at(menus::OPTIONS_MENU, i)).position(|it| it.label == "Theme settings").unwrap_or(usize::MAX)
}

/// VIEWS: the parts around the workspace.
pub fn view_items(s: &State) -> Vec<PItem> {
    let side = |label: &'static str, p: Side| check(act(label, Action::Lune(LHit::Side(p))).own(), !s.lune.away[p as usize]);
    vec![
        PItem::head("CHOOSE VIEWS").own(),
        check(act("Browser", Action::ToggleWin(Win::Browser)).own(), s.show_browser),
        side("Focus Channel", Side::Focus),
        side("Info", Side::Info),
        side("Monitor", Side::Monitor),
        PItem::sep(),
        check(act("Instrument Rack", Action::ToggleWin(Win::ChannelRack)).own(), s.shown(Win::ChannelRack)),
        act("Plug-ins", Action::PickerOpen).own(),
        act("Audio Editor", Action::Util(crate::app::Util::AudioEditor)).own(),
        act("Projects and sounds", Action::ProjectPicker),
    ]
}

/// What a key that opens a list lists.
pub fn list_items(s: &State, list: List) -> Vec<PItem> {
    let hit = |label: &'static str, h: LHit| act(label, Action::Lune(h)).own();
    let l = &s.lune;
    match list {
        List::Nudge => nudge_items(s),
        List::Lane(t) => lane_items(s, t),
        List::Heights => height_items(s),
        List::Roll => roll_items(s),
        List::Console => console_items(crate::lune_tracks::strips(s, true)),
        List::Cues => {
            let mut v = vec![PItem::head("CUE OUTPUTS").own()];
            v.extend(s.session.project.mixer.iter().filter(|m| m.lune.cue).map(|m| PItem::sub(mx::name(&s.session, m.index), crate::lune_tracks::cue_items(s, m.index))));
            v.push(PItem::new("New Cue Output", Cmd::Lune(TCmd::NewCue)).own());
            v
        }
        List::Room => vec![
            PItem::head("CONTROL ROOM").own(),
            check(hit("Dim", LHit::Dim), l.dim),
            check(hit("Mono", LHit::Mono), l.mono),
            check(hit("Mute", LHit::Mute), l.mute),
            PItem::sep(),
            check(act("Reference", Action::Reference).own(), crate::reference_ui::button(s).0),
            studio(menus::TOOLS_MENU, crate::reference_ui::CHOOSE),
        ],
    }
}

/// NUDGE's list: its value, then what moves by it.
pub fn nudge_items(s: &State) -> Vec<PItem> {
    let mut v: Vec<PItem> = crate::lune_edit::NUDGES.iter().enumerate().map(|(i, n)| PItem::new(n.0, Cmd::Lune(TCmd::Nudge(i))).mark(Mark::Radio(s.lune.nudge == i)).own()).collect();
    v.extend(list(&["", "Increment Nudge Value", "Decrement Nudge Value", "", "Nudge Left", "Nudge Right", "Nudge Left 2X", "Nudge Right 2X", "Nudge Left 1 Bar", "Nudge Right 1 Bar", "Nudge To Prev Clip", "Nudge To Next Clip", "", "Shift Nudge Left", "Shift Nudge Right", "Nudge Content Left", "Nudge Content Right", "Nudge Content Left 2X", "Nudge Content Right 2X"]));
    v
}

/// What track `t` shows: VIEW in its header.
pub fn lane_items(s: &State, t: u16) -> Vec<PItem> {
    Lane::ALL.map(|l| PItem::new(l.name(), Cmd::Lune(TCmd::Lane(t, l))).mark(Mark::Radio(s.lune.lane(t) == l)).own()).to_vec()
}

/// The sign at the left of TRACKS: every track as tall.
pub fn height_items(s: &State) -> Vec<PItem> {
    let now = s.playlist.row_h;
    let mut v: Vec<PItem> = [("Mini", 40u16), ("Small", 64), ("Medium", 88), ("Large", 112), ("Extra Large", 160)]
        .map(|(l, h)| PItem::new(l, Cmd::Lune(TCmd::Heights(h))).mark(Mark::Radio(s.lune.heights.is_empty() && now == f32::from(h))).own())
        .to_vec();
    v.extend(list(&["", "Increase Selected Track Heights", "Decrease Selected Track Heights", "Increase All Track Heights", "Decrease All Track Heights"]));
    v
}

pub fn roll_items(s: &State) -> Vec<PItem> {
    let name = |n: u8| match n {
        0 => "Off".to_string(),
        1 => "1 bar".into(),
        n => format!("{n} bars"),
    };
    ROLLS.map(|n| PItem::new(name(n), Cmd::Lune(TCmd::Roll(n))).mark(Mark::Radio(n == s.lune.roll))).to_vec()
}

/// ASSIGN CONSOLE: one on all of `strips`.
pub fn console_items(strips: Vec<u16>) -> Vec<PItem> {
    std::iter::once(&"Off").chain(crate::lune::analog_names(true)).enumerate().map(|(k, name)| PItem::new(*name, Cmd::Lune(TCmd::Console(strips.clone(), k as u8))).own()).collect()
}

/// NEW TRACKS: its kind, or several at once.
pub fn new_track_items(s: &State) -> Vec<PItem> {
    let t = crate::playlist::track_after_used(s);
    let audio = |n: u8| Cmd::Lune(TCmd::NewAudio(n));
    let mut v = vec![PItem::head("NEW TRACKS").own(), PItem::new("Audio", audio(1)).own()];
    v.push(sub("Instrument", crate::plugin_menu::track_generators(s, t)));
    v.push(PItem::new("Bus", Cmd::LuneKey(lune_keys::place("Create Bus"))).key(lune_keys::of("Create Bus")).own());
    v.push(PItem::sep());
    v.extend([(2, "2 Audio"), (4, "4 Audio"), (8, "8 Audio"), (16, "16 Audio")].map(|(n, l)| PItem::new(l, audio(n)).own()));
    v
}

/// The saved tracks: a new mixer track from one, with its effects.
pub fn preset_items(s: &State) -> Vec<PItem> {
    let n = mx::inserts(&s.session);
    let mut v = vec![PItem::head("NEW TRACK FROM PRESET").own()];
    let saved = crate::mixer_state::list();
    if saved.is_empty() {
        v.push(PItem::new("(no saved states)", Cmd::Nothing).off());
    }
    v.extend(saved.into_iter().map(|(name, p)| PItem::new(name, Cmd::Mixer(MCmd::InsertState(n, p)))));
    v
}

pub fn recent_items() -> Vec<PItem> {
    let all = crate::recent::list();
    if all.is_empty() {
        return vec![PItem::new("(nothing yet)", Cmd::Nothing).off()];
    }
    std::iter::once(PItem::head("RECENT SESSIONS").own()).chain(all.iter().enumerate().map(|(i, p)| PItem::new(crate::recent::label(p), Cmd::OpenRecent(i)))).collect()
}

pub fn import_items(s: &State) -> Vec<PItem> {
    vec![
        PItem::head("IMPORT").own(),
        PItem::new("Audio file...", Cmd::Lune(TCmd::ImportAudio)),
        PItem::new("MIDI file...", Cmd::MidiImport(false)),
        PItem::new(crate::aaf_ui::LABEL, Cmd::AafImport),
        PItem::new(crate::fst_ui::LABEL, Cmd::Mixer(MCmd::OpenFst(s.selected_mixer))),
    ]
}

/// STRIP SILENCE: the level under which a passage goes.
pub fn silence_items() -> Vec<PItem> {
    std::iter::once(PItem::head("STRIP SILENCE").own()).chain(FLOORS.iter().map(|&db| PItem::new(format!("Under {db} dB"), Cmd::Lune(TCmd::Strip(db))))).collect()
}

/// BOUNCE SETTINGS: what becomes of the tracks a bounce is made of.
pub fn bounce_items(s: &State) -> Vec<PItem> {
    let mut v = vec![PItem::head("BOUNCE").own()];
    v.extend(list(&["Bounce", "Bounce Range", "Bounce The Whole Mix There"]));
    v.push(PItem::head("BOUNCE TRACKS SOURCE").own());
    v.extend(Source::ALL.map(|b| PItem::new(b.name(), Cmd::Lune(TCmd::Source(b))).mark(Mark::Radio(s.lune.source == b)).own()));
    v
}

/// The menu of track `t`'s header, LUNA's; what only Studio's has is under ONIRIQUE.
pub fn track_items(s: &State, t: u16, more: Vec<PItem>) -> Vec<PItem> {
    let name = crate::edit::playlist::track_name(&s.session, t);
    let mut v = vec![PItem::head(format!("TRACK \"{name}\"")).own()];
    v.extend(list(&["Duplicate", "Duplicate Without Content"]));
    let on = crate::edit::playlist::track_on(&s.session, t);
    v.push(PItem::new(if on { "Deactivate" } else { "Activate" }, Cmd::TrackMute(t)).own());
    v.push(PItem::new("Rename...", Cmd::TrackRename(t)).own());
    v.push(entry("Delete Selected Tracks"));
    v.push(PItem::head("RENDER").own());
    v.push(sub("Freeze", crate::lune_tracks::freeze_items(s, t).split_off(1)));
    v.extend(list(&["Bounce", "Bounce Settings", "Export Clips"]));
    v.push(PItem::head("VERSIONS").own());
    v.extend(crate::lune_tracks::version_subs(s, t));
    v.push(PItem::head("VIEWS").own());
    v.push(sub("Timeline View", lane_items(s, t)));
    v.push(sub("Track Heights", height_items(s)));
    v.push(PItem::head("GROUPS").own());
    v.extend(list(&["New Track Group", "Create Folder from Selection"]));
    v.push(PItem::head("PRESETS").own());
    v.extend(list(&["Save Track As Preset", "New Track From Preset"]));
    if !more.is_empty() {
        v.push(PItem::head("ONIRIQUE").own());
        v.push(PItem::sub("More", more));
    }
    v
}

impl App {
    /// The menu `i` of the caption row under its title; away when it was open.
    pub fn lune_menu(&mut self, i: usize) {
        let Some(r) = self.hits.iter().find(|h| h.action == Action::Lune(LHit::Menu(i))).map(|h| h.rect) else { return };
        let items = items(self, i);
        self.state.lune.menu = Some(i);
        self.state.playlist.popup = Some(Popup { x: r.x, y: r.bottom(), items, sub: None, scroll: [0; 2] });
        self.invalidate();
    }

    /// With a menu of the caption row open, the title under the mouse opens its own.
    pub fn lune_menu_glide(&mut self) {
        let (x, y) = self.mouse;
        let title = |h: &crate::app::Hit| if let Action::Lune(LHit::Menu(i)) = h.action { Some((i, h.rect)) } else { None };
        // The menu open is a title's: it hangs under it.
        let Some(at) = self.state.playlist.popup.as_ref().map(|p| (p.x, p.y)) else { return };
        let Some(now) = self.hits.iter().filter_map(title).find(|(_, r)| (r.x, r.bottom()) == at) else { return };
        let over = self.hits.iter().filter_map(title).find(|(_, r)| r.contains(x, y));
        if let Some((i, _)) = over.filter(|o| o.0 != now.0) {
            self.lune_menu(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entry the menus are written with is there (`entry` panics for a name the table has not), and every one of
    /// LUNA's commands can be found in a menu or in a list a menu opens.
    #[test]
    fn every_menu_opens() {
        let app = App::new(None);
        for i in 0..TITLES.len() {
            assert!(items(&app, i).len() > 2, "{}", TITLES[i]);
        }
        fn names(v: &[PItem], out: &mut Vec<String>) {
            for it in v {
                out.push(it.label.to_string());
                names(&it.children, out);
            }
        }
        let mut all = Vec::new();
        (0..TITLES.len()).for_each(|i| names(&items(&app, i), &mut all));
        names(&track_items(&app.state, 0, Vec::new()), &mut all);
        names(&bounce_items(&app.state), &mut all);
        assert!(lune_keys::missing(&all).is_empty(), "in no menu: {:?}", lune_keys::missing(&all));
    }
}
