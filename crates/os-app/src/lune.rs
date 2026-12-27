// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The interface Lune: the same projects, windows and commands, laid out as a tape-and-console studio. This file holds
//! its state, the switch between the interfaces (Settings ▸ Theme) and what its own controls do; `views::lune` draws it.

use crate::app::{Action, App, Drag, State, Win};
use crate::mixer::{self as mx, MCmd, MHit};
use crate::lune_tracks::TCmd;
use crate::playlist::{self as pl, Cmd, Mark, PItem, Popup};
use crate::meters;
use crate::settings_file as settings;
use os_model::{ChannelKind, ClipSource};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The Theme page's three interfaces, in the buttons' order.
pub const STUDIO: &str = "Studio";
pub const LUNE: &str = "Lune";
pub const TOOLS: &str = "Outils";

const KEY: &str = "interface";
const VIEW: &str = "lune_view";
const BROWSER: &str = "lune_browser";
/// The loudspeakers' correction: its file, and whether it is heard.
const CORRECTION: [&str; 2] = ["lune_correction", "lune_correction_phones"];
const CORRECTION_ON: &str = "lune_correction_on";

/// The track height each interface opens with.
pub const ROW_H: f32 = 112.0;

/// The track height a project kept at `h` opens with: the usual default is Lune's own when it is `on`.
pub fn row_h(on: bool, h: f32) -> f32 {
    if on && h == pl::ROW_H { ROW_H } else { h }
}

/// What the bar under the transport shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flow {
    #[default]
    Edit,
    Midi,
    Rec,
    Mix,
}

impl Flow {
    pub const ALL: [Flow; 4] = [Flow::Edit, Flow::Midi, Flow::Rec, Flow::Mix];

    pub fn name(self) -> &'static str {
        ["EDIT", "MIDI", "REC", "MIX"][self as usize]
    }
}

/// The console's rows, top to bottom (the name is always there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Inputs,
    Utility,
    Tape,
    Console,
    Inserts,
    Sends,
    Cues,
    Output,
    Fader,
}

/// What a click on an insert does instead of opening it, while its key is lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Power,
    Remove,
    /// A click copies the effect, the next ones paste it.
    Copy,
}

/// The lists the bars' and the headers' keys open (`crate::lune_menus::list_items`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Nudge,
    /// What a track shows.
    Lane(u16),
    Heights,
    Roll,
    Cues,
    Room,
    Console,
}

/// The parts around the workspace that VIEWS shows or hides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Focus,
    Info,
    Monitor,
}

/// What the loudspeakers' correction is for: each its own file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ears {
    Main,
    Phones,
}

impl Row {
    pub const ALL: [Row; 9] = [Row::Inputs, Row::Utility, Row::Tape, Row::Console, Row::Inserts, Row::Sends, Row::Cues, Row::Output, Row::Fader];

    pub fn name(self) -> &'static str {
        ["INPUTS", "UTILITY", "TAPE", "CONSOLE", "INSERTS", "SENDS", "CUES", "OUTPUT", "FADER"][self as usize]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lune {
    pub on: bool,
    pub flow: Flow,
    /// The console rows shown (`Row::ALL` order).
    pub rows: [bool; Row::ALL.len()],
    pub small: bool,
    /// The clip sources' column left of the track headers.
    pub clips: bool,
    /// Spill: the console shows this bus, what feeds it and the master only.
    pub spill: Option<u16>,
    pub modifier: Option<Modifier>,
    /// The listening level in dB, its half-mono, dim and mute: of the loudspeakers only, never of a recording or an
    /// export (`os_session::device::set_listen`). Not kept: a start is never silent.
    pub level: f32,
    pub mono: bool,
    pub dim: bool,
    pub mute: bool,
    /// The loudspeakers' correction, heard or not, and its file's name.
    pub correction: [Option<(os_dsp::correction::Curve, String)>; 2],
    pub correct: Option<Ears>,
    /// The parts of the window put away (`Side`).
    pub away: [bool; 3],
    /// A solo puts the others out (X-OR), instead of joining them (LATCH); what it keeps: mixer tracks by id, rows.
    pub xor: bool,
    pub solos: (Vec<u32>, Vec<u16>),
    /// The effect `Modifier::Copy` took: its track and slot.
    pub took: Option<(u16, u8)>,
    /// The next press in the timeline frames what to zoom on.
    pub zooming: bool,
    /// The computer's keyboard as notes: its octave and its velocity.
    pub octave: i32,
    pub velocity: u8,
    /// The bars played before and after what is recorded (0: neither), as `os_session::record::Rec::roll`.
    pub roll: u8,
    /// What the song is heard without, to compare (`os_engine::engine::BYPASS_TAPE`...). Not kept either.
    pub bypass: u8,
    /// The loop the ⟳ key brings back.
    pub last_loop: Option<(u32, u32)>,
    /// The timeline's selection (`crate::lune_edit`): a stretch of time (none: the song position), and the tracks
    /// selected with the current one, first to last.
    pub range: Option<(u32, u32)>,
    pub tracks: (u16, u16),
    /// What was cut or copied, and the stretch it lay on.
    pub copied: Option<(crate::lune_edit::Span, Vec<os_model::Clip>)>,
    /// The last press on the timeline, to tell a double click.
    pub pressed: Option<(std::time::Instant, f32, f32)>,
    /// Alt+drag of a clip's name moves a copy: Alt does not take it off the grid too.
    /// Where the tracks whose header is dragged would go: before this one (`crate::lune_mouse`).
    pub drop: Option<u16>,
    /// The tracks put out of sight in the browser's list of them.
    pub hidden: std::collections::BTreeSet<u16>,
    /// The view before the zoom on the selection: bar width, scroll.
    pub zoomed: Option<(f32, f32, f32)>,
    /// The nudge's step, a place in `lune_edit::NUDGES`.
    pub nudge: usize,
    /// How much taller than they are the waveforms are drawn.
    pub waves: f32,
    /// The workflow bar is away.
    pub closed: bool,
    /// A stop leaves the song where it is; without it, it goes back to where it started.
    pub stop_here: bool,
    /// A dragged clip keeps its distance to the grid; without it, it lands on the grid.
    pub relative: bool,
    /// What a bounce does with the tracks it is made of; those still to do, and their stretch (none: all of it).
    pub source: Source,
    pub bounces: (Vec<u16>, Option<(u32, u32)>),
    /// The menu of the caption row opened last.
    pub menu: Option<usize>,
    /// The plugin windows put away together, to come back together.
    pub floating: Vec<Win>,
    /// The tracks with a height of their own, and those that show another view than their clips.
    pub heights: BTreeMap<u16, f32>,
    pub lanes: BTreeMap<u16, Lane>,
    /// What the playlist tracks in view play through, worked out by each paint of the arranger.
    pub heard: std::cell::RefCell<Vec<(u16, Heard)>>,
}

impl Default for Lune {
    fn default() -> Lune {
        Lune {
            on: false,
            flow: Flow::Edit,
            rows: [true; Row::ALL.len()],
            small: false,
            clips: false,
            spill: None,
            modifier: None,
            level: 0.0,
            mono: false,
            dim: false,
            mute: false,
            correction: [None, None],
            correct: None,
            away: [false; 3],
            xor: false,
            solos: Default::default(),
            took: None,
            zooming: false,
            octave: 0,
            velocity: 80,
            roll: 0,
            bypass: 0,
            last_loop: None,
            range: None,
            tracks: (0, 0),
            copied: None,
            pressed: None,
            drop: None,
            hidden: Default::default(),
            zoomed: None,
            nudge: 2,
            waves: 1.0,
            closed: false,
            stop_here: false,
            relative: false,
            source: Source::Archive,
            bounces: Default::default(),
            menu: None,
            floating: Vec::new(),
            heights: BTreeMap::new(),
            lanes: BTreeMap::new(),
            heard: Default::default(),
        }
    }
}

/// What a bounce does with the tracks it is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// They stay, muted.
    Archive,
    Delete,
    Keep,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Archive, Source::Delete, Source::Keep];

    pub fn name(self) -> &'static str {
        ["Archive", "Delete", "Keep"][self as usize]
    }
}

/// What a track of the timeline shows (VIEW in its header): its clips, or the automation of one of its mixer track's
/// controls over them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lane {
    #[default]
    Clips,
    Volume,
    Pan,
    Width,
}

impl Lane {
    pub const ALL: [Lane; 4] = [Lane::Clips, Lane::Volume, Lane::Pan, Lane::Width];

    pub fn name(self) -> &'static str {
        ["CLIPS", "VOLUME", "PAN", "WIDTH"][self as usize]
    }

    /// The control of mixer track `n` it is the automation of.
    pub fn control(self, n: u16) -> Option<Action> {
        use crate::knobs::KnobId;
        match self {
            Lane::Clips => None,
            Lane::Volume => Some(Action::Fader(n)),
            Lane::Pan => Some(Action::Knob(KnobId::MixPan(n))),
            Lane::Width => Some(Action::Knob(KnobId::MixSep(n))),
        }
    }
}

/// Whether the next start opens in Lune.
pub fn kept() -> bool {
    settings::get(KEY).as_deref() == Some(LUNE)
}

// Each interface has its own themes, kept in its own file and folder: one's never colours the other.

/// Whether the `.flstheme` `text` is a theme of Lune's.
pub fn is_lune(text: &str) -> bool {
    os_theme::FlTheme::parse(text).square
}

/// The file with the theme in use in Lune (`on`) or in Studio.
pub fn theme_file(on: bool) -> Option<PathBuf> {
    Some(crate::user_dir::theme_dir()?.join(if on { "lune.flstheme" } else { "current.flstheme" }))
}

/// The theme Lune starts with.
pub fn default_theme() -> String {
    os_theme::presets::PRESETS.iter().find(|p| p.0 == LUNE).expect("Lune's theme").1.to_string()
}

/// The theme kept for Lune.
pub fn theme() -> String {
    let kept = theme_file(true).and_then(|f| std::fs::read_to_string(f).ok());
    kept.filter(|t| is_lune(t)).unwrap_or_else(default_theme)
}

/// Version 0.2.0 kept one theme for both interfaces, and the look of the one left aside in `interface-<name>.txt` (the
/// skin on its first line, then the theme): each gets its own back, once.
pub fn split_themes() {
    let Some(d) = crate::user_dir::theme_dir() else { return };
    let aside = |name: &str| d.join(format!("interface-{name}.txt"));
    let read = |f: PathBuf| std::fs::read_to_string(f).ok().and_then(|t| t.split_once('\n').map(|(d, t)| (d.trim().to_string(), t.to_string())));
    let (studio, lune) = (read(aside("studio")), read(aside("lune")));
    if studio.is_none() && lune.is_none() {
        return;
    }
    let current = d.join("current.flstheme");
    let now = std::fs::read_to_string(&current).ok();
    if let Some(t) = [now, lune.map(|l| l.1)].into_iter().flatten().find(|t| is_lune(t)) {
        let _ = std::fs::write(d.join("lune.flstheme"), t);
    }
    if let Some((skin, text)) = studio.filter(|_| kept()) {
        let _ = std::fs::write(d.join("design.txt"), skin);
        let _ = if text.trim().is_empty() { std::fs::remove_file(&current) } else { std::fs::write(&current, text) };
    }
    if let (Some(from), Some(to)) = (crate::theme_library::user_dir(false), crate::theme_library::user_dir(true)) {
        for (name, _) in crate::theme_library::user_themes(false).iter().filter(|(_, t)| is_lune(t)) {
            let _ = std::fs::create_dir_all(&to);
            let _ = std::fs::rename(from.join(format!("{name}.flstheme")), to.join(format!("{name}.flstheme")));
        }
    }
    for name in ["studio", "lune"] {
        let _ = std::fs::remove_file(aside(name));
    }
}

/// Whether Lune opens with its browser: as it was left, away at first.
pub fn browser_kept() -> bool {
    settings::get(BROWSER).as_deref() == Some("1")
}

/// The windows whose place is each interface's own.
const PLACED: [Win; 4] = [Win::Playlist, Win::Mixer, Win::PianoRoll, Win::ChannelRack];

/// What each interface keeps for itself while the other is in use: its windows, the tracks' height, its browser.
#[derive(Clone)]
pub struct Place {
    wins: [crate::app::WinState; 3],
    /// Those of `PLACED` shown, bottom to top.
    z: Vec<Win>,
    row_h: f32,
    /// The arranger's tool, and whether the computer's keyboard plays notes: Lune's letters are commands.
    tool: pl::PlTool,
    piano: crate::piano::Tool,
    typing: bool,
    browser: bool,
    browser_w: f32,
    browser_tab: usize,
    browser_scroll: f32,
    browser_search: String,
}

impl Place {
    fn of(s: &State) -> Place {
        Place {
            wins: s.wins,
            z: s.z.iter().copied().filter(|w| PLACED.contains(w)).collect(),
            row_h: s.playlist.row_h,
            tool: s.playlist.tool,
            piano: s.piano.tool,
            typing: s.toggles.contains(&"typing"),
            browser: s.show_browser,
            browser_w: s.browser_w,
            browser_tab: s.browser_tab,
            browser_scroll: s.browser_scroll,
            browser_search: s.browser_search.clone(),
        }
    }

    /// The one interface `on` (Lune) opens with; `row_h`: the track height the other had.
    fn first(on: bool, row_h: f32) -> Place {
        let (from, to) = if on { (pl::ROW_H, ROW_H) } else { (ROW_H, pl::ROW_H) };
        Place {
            wins: crate::arrange::default_wins(),
            z: first_windows(on),
            row_h: if row_h == from { to } else { row_h },
            tool: first_tool(on),
            piano: first_piano(on),
            typing: !on,
            browser: !on || browser_kept(),
            browser_w: crate::browser::load_width(on),
            browser_tab: first_tab(on),
            browser_scroll: 0.0,
            browser_search: String::new(),
        }
    }

    fn apply(self, s: &mut State) {
        s.wins = self.wins;
        // A window on its own (Options ▸ Detached) stays where it is; the others' order above them stays too.
        let free = |s: &State, w: Win| PLACED.contains(&w) && !s.is_detached(w);
        let mut z: Vec<Win> = self.z.into_iter().filter(|&w| free(s, w)).collect();
        z.extend(s.z.iter().copied().filter(|&w| !free(s, w)));
        (s.z, s.no_focus) = (z, false);
        s.playlist.row_h = self.row_h;
        s.playlist.tool = self.tool;
        s.piano.tool = self.piano;
        s.toggles.retain(|t| *t != "typing");
        if self.typing {
            s.toggles.push("typing");
        }
        (s.show_browser, s.browser_tucked, s.browser_w) = (self.browser, false, self.browser_w);
        (s.browser_tab, s.browser_scroll) = (self.browser_tab, self.browser_scroll);
        (s.browser_search, s.browser_search_focus) = (self.browser_search, false);
    }
}

/// The windows an interface opens with: Lune on its timeline alone.
pub fn first_windows(on: bool) -> Vec<Win> {
    if on { vec![Win::Playlist] } else { vec![Win::Playlist, Win::ChannelRack] }
}

/// The arranger's tool an interface opens with: Lune's one pointer does it all (`crate::lune_edit`).
pub fn first_tool(on: bool) -> pl::PlTool {
    if on { pl::PlTool::Select } else { pl::PlTool::default() }
}

/// The piano roll's: the pointer, with Ctrl or a double click to add notes.
pub fn first_piano(on: bool) -> crate::piano::Tool {
    if on { crate::piano::Tool::Select } else { crate::piano::Tool::default() }
}

/// The browser's tab an interface opens with.
pub fn first_tab(on: bool) -> usize {
    if on { crate::views::browser::TRACK_TAB } else { 0 }
}

impl Lune {
    /// As the last session left it.
    pub fn load() -> Lune {
        let mut l = Lune { on: kept(), ..Lune::default() };
        // "flow rows small clips roll closed stop relative source away xor", e.g. "3 111111011 0 1 2 0 1 0 0 000 0".
        let kept = settings::get(VIEW).unwrap_or_default();
        let old = kept.split(' ').count() < 9;
        let mut parts = kept.split(' ');
        if let Some(f) = parts.next().and_then(|p| p.parse::<usize>().ok()).and_then(|i| Flow::ALL.get(i)) {
            l.flow = *f;
        }
        let mut rows = parts.next().unwrap_or_default().to_string();
        // Before 0.5.0 the rows were INPUTS UTILITY (SUMMING TAPE) EQ INSERTS SENDS OUTPUT FADER.
        let at = |i: usize| rows.as_bytes().get(i).map_or('1', |&b| b as char);
        if old && rows.len() == 7 {
            rows = [at(0), at(1), '1', at(2), at(3), at(4), '1', at(5), at(6)].iter().collect();
        } else if old && rows.len() == 9 {
            rows = [at(0), at(1), at(3), if at(2) == '1' { '1' } else { at(4) }, at(5), at(6), '1', at(7), at(8)].iter().collect();
        }
        for (r, c) in l.rows.iter_mut().zip(rows.chars()) {
            *r = c == '1';
        }
        l.small = parts.next() == Some("1");
        l.clips = parts.next() == Some("1");
        l.roll = parts.next().and_then(|r| r.parse().ok()).filter(|r| ROLLS.contains(r)).unwrap_or(0);
        l.closed = parts.next() == Some("1");
        l.stop_here = parts.next() == Some("1");
        l.relative = parts.next() == Some("1");
        l.source = parts.next().and_then(|p| p.parse::<usize>().ok()).and_then(|i| Source::ALL.get(i)).copied().unwrap_or(Source::Archive);
        for (a, c) in l.away.iter_mut().zip(parts.next().unwrap_or_default().chars()) {
            *a = c == '1';
        }
        l.xor = parts.next() == Some("1");
        l.correction = CORRECTION.map(|k| settings::get(k).filter(|f| !f.is_empty()).and_then(|f| curve(std::path::Path::new(&f)).ok()));
        l.correct = match settings::get(CORRECTION_ON).as_deref() {
            Some("0") => None,
            Some("2") => Some(Ears::Phones),
            _ => l.correction[0].as_ref().map(|_| Ears::Main),
        };
        l
    }

    pub fn keep(&self) {
        let rows: String = self.rows.iter().map(|&r| if r { '1' } else { '0' }).collect();
        let on = [self.closed, self.stop_here, self.relative].map(u8::from);
        let away: String = self.away.iter().map(|&a| if a { '1' } else { '0' }).collect();
        settings::write(
            VIEW,
            &format!("{} {rows} {} {} {} {} {} {} {} {away} {}", self.flow as usize, u8::from(self.small), u8::from(self.clips), self.roll, on[0], on[1], on[2], self.source as usize, u8::from(self.xor)),
        );
    }

    /// What track `t` shows.
    pub fn lane(&self, t: u16) -> Lane {
        self.lanes.get(&t).copied().unwrap_or_default()
    }

    pub fn set_lane(&mut self, t: u16, l: Lane) {
        if l == Lane::Clips { self.lanes.remove(&t) } else { self.lanes.insert(t, l) };
    }

    /// The view `by` places on from the first of `rows`' one.
    pub fn next_lane(&self, rows: &[u16], by: i32) -> Lane {
        let now = rows.first().map_or(Lane::Clips, |&t| self.lane(t)) as i32;
        Lane::ALL[(now + by).rem_euclid(Lane::ALL.len() as i32) as usize]
    }

    /// The volume of `rows`, or their clips again.
    pub fn other_lane(&self, rows: &[u16]) -> Lane {
        if rows.iter().any(|&t| self.lane(t) != Lane::Clips) { Lane::Clips } else { Lane::Volume }
    }

    /// `n` tracks came in at `at` (-1: that one went): the heights and views of those below stay theirs.
    pub fn rows_moved(&mut self, at: u16, n: i32) {
        self.remap(|t| if t < at { Some(t) } else if n < 0 && t == at { None } else { u16::try_from(i32::from(t) + n).ok() });
    }

    /// Track `t` is now `to(t)`: what is kept by track goes along.
    pub fn remap(&mut self, to: impl Fn(u16) -> Option<u16>) {
        self.hidden = std::mem::take(&mut self.hidden).into_iter().filter_map(&to).collect();
        self.heights = std::mem::take(&mut self.heights).into_iter().filter_map(|(t, h)| Some((to(t)?, h))).collect();
        self.lanes = std::mem::take(&mut self.lanes).into_iter().filter_map(|(t, l)| Some((to(t)?, l))).collect();
        self.bounces.0 = std::mem::take(&mut self.bounces.0).into_iter().filter_map(&to).collect();
    }

    /// The gain the loudspeakers get.
    pub fn gain(&self) -> f32 {
        if self.mute || self.level <= LEVEL_MIN { 0.0 } else { 10f32.powf((self.level - if self.dim { DIM_DB } else { 0.0 }) / 20.0) }
    }

    /// Each tick: the output pair the monitor's controls act on is the master's, and the correction is heard.
    pub fn follow(&self, p: &os_model::Project) {
        os_session::device::set_listen_pair(p.mixer.first().and_then(|m| usize::try_from(m.audio_out).ok()).unwrap_or(0));
        os_session::device::set_correction(self.correct.filter(|_| self.on).and_then(|e| self.correction[e as usize].as_ref()).map(|c| c.0));
    }

    fn listen(&self) {
        os_session::device::set_listen(self.gain(), self.mono);
        os_engine::engine::set_bypass(self.bypass);
    }
}

/// The choices of `Lune::roll`.
pub const ROLLS: [u8; 4] = [0, 1, 2, 4];

/// What is in solo once `these` were pressed, `now` being: they join it, or leave it when all were in it; with `xor`
/// they alone.
fn latched<T: Copy + PartialEq>(now: &[T], these: &[T], xor: bool) -> Vec<T> {
    let off = these.iter().all(|t| now.contains(t));
    let others = now.iter().copied().filter(|t| !these.contains(t) && !xor);
    others.chain(these.iter().copied().filter(|_| !off)).collect()
}

/// The correction in `file`, and its name.
fn curve(file: &std::path::Path) -> Result<(os_dsp::correction::Curve, String), String> {
    let name = file.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let text = std::fs::read(file).map_err(|e| format!("Correction: {e}"))?;
    os_dsp::correction::Curve::parse(&String::from_utf8_lossy(&text)).map(|c| (c, name.clone())).map_err(|e| format!("{name}: {e}"))
}

/// The song position a recording starts from with the pre-roll, and `Rec::roll`: around the selection, else from the
/// song position on. Not while a selection loops: its passes are takes.
pub fn roll(s: &State) -> Option<(u32, (u32, u32, u32))> {
    let l = &s.lune;
    if !l.on || l.roll == 0 || !s.session.rec.armed || !s.session.song_mode() || s.playlist.range.is_some() {
        return None;
    }
    let p = &s.session.project;
    let n = u32::from(l.roll) * p.beat_ticks() * u32::from(p.bar().0.max(1));
    let (a, b) = l.range.unwrap_or((s.session.song_pos, u32::MAX));
    Some((a.saturating_sub(n), (a, b, b.saturating_add(n))))
}

/// The monitor knob's range, silent at its bottom, and what DIM takes off.
pub const LEVEL_MIN: f32 = -60.0;
const DIM_DB: f32 = 20.0;

/// Lune's own controls; the others are the ones of the Studio interface, drawn elsewhere.
#[derive(Debug, Clone, PartialEq)]
pub enum LHit {
    Flow(Flow),
    /// The timeline, the console or the piano roll in front.
    View(Win),
    /// The audio device's settings.
    Audio,
    ToStart,
    ToEnd,
    Loop,
    /// GLOBAL: disarm all, solos off, mutes off.
    AllArm,
    AllSolo,
    AllMute,
    AllListen,
    /// The overload lamp: the output meter's holds go.
    AllHolds,
    /// The metronome's menu.
    Click,
    /// The song in little: the position goes where it is pressed.
    Song,
    /// The timeline closer (true) or farther.
    Zoom(bool),
    /// The console scrolls to track `.0`, which becomes the current one.
    Goto(u16),
    /// Track `.0`'s volume automation: its menu.
    Auto(u16),
    Clips,
    Row(Row),
    /// Every row of the console open (true) or folded, the fader left as it is.
    Rows(bool),
    Modify(Modifier),
    Small,
    /// A control of the console on track `.0`: selects it, then does what the control does on the current track.
    On(u16, MHit),
    /// A track's input monitoring: off, when armed, on.
    Listen(u16),
    Solo(u16),
    /// A playlist track's solo.
    RowSolo(u16),
    Spill(u16),
    /// Mixer track `.0` in focus.
    Focus(u16),
    /// The send of `.0` to `.1`: its menu.
    Send(u16, u16),
    /// The "+" of a track's sends, and its output.
    SendTo(u16),
    OutTo(u16),
    Level,
    Mono,
    Dim,
    Mute,
    /// How far the nudge keys go: the next step.
    /// The snap; right-click: relative or to the grid.
    Snap,
    /// X-OR (true) or LATCH.
    Xor(bool),
    /// VIEWS, and one of its parts shown or put away.
    Views,
    Side(Side),
    /// A key that opens a list.
    Opens(List),
    /// A track of the arranger out of the timeline, or back.
    Show(u16),
    /// The next press in the timeline zooms on what it frames.
    ZoomBox,
    /// The computer's keyboard as notes.
    Octave(i32),
    Velocity(i32),
    /// Track `.0`'s console (`.1`) or tape machine: its menu.
    Analog(u16, bool),
    /// A part of every track (`os_engine::engine::BYPASS_TAPE`...) out of what is heard, or back.
    Bypass(u8),
    /// The loudspeakers' correction: on or off (right-click: its file).
    Correct(Ears),
    /// The versions of a playlist track, and its freeze: their menu.
    Version(u16),
    /// A playlist track frozen, or live again (right-click: how far).
    Freeze(u16),
    /// A menu of the caption row (`crate::lune_menus::TITLES`).
    Menu(usize),
    /// A track's colour, at the left of its header.
    Tint(u16),
    /// The foot of a track's header: its height.
    Foot(u16),
    /// What the key at this place of the table does (`crate::lune_keys`).
    Key(usize),
    /// The workflow bar away (its ×), or back.
    CloseBar,
}

/// Where a playlist track's clips are heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Nowhere,
    On(u16),
    Several,
}

/// The mixer track each of the playlist tracks `rows` plays through: its link's when it has one, else that of all its
/// clips' channels when they share one.
pub fn heard(s: &State, rows: &[u16]) -> Vec<Heard> {
    let p = &s.session.project;
    let channel = |c: u16| p.channel(c).filter(|c| c.kind != ChannelKind::Automation).map(|c| c.mixer_track);
    let mut out: Vec<(u16, Heard, bool)> = rows
        .iter()
        .map(|&row| {
            let l = crate::track_links::link(&s.session, row);
            let m = l.mixer.or_else(|| l.channel.and_then(channel));
            (row, m.map_or(Heard::Nowhere, Heard::On), m.is_some())
        })
        .collect();
    let mut seen: Vec<(u16, ClipSource)> = Vec::new();
    for c in pl::clips(&s.session) {
        let Some(e) = out.iter_mut().find(|e| e.0 == c.track && !e.2 && e.1 != Heard::Several) else { continue };
        if seen.contains(&(c.track, c.source)) {
            continue;
        }
        seen.push((c.track, c.source));
        let mut add = |m: u16| {
            e.1 = match e.1 {
                Heard::Nowhere => Heard::On(m),
                Heard::On(o) if o == m => e.1,
                _ => Heard::Several,
            };
            e.1 == Heard::Several
        };
        match c.source {
            ClipSource::Channel(ch) => {
                if let Some(m) = channel(ch) {
                    add(m);
                }
            }
            ClipSource::Pattern(n) => {
                let mut last = None;
                for note in p.pattern(n).into_iter().flat_map(|p| &p.notes) {
                    if last != Some(note.channel) {
                        last = Some(note.channel);
                        if channel(note.channel).is_some_and(&mut add) {
                            break;
                        }
                    }
                }
            }
        }
    }
    out.into_iter().map(|e| e.1).collect()
}

/// The name of the interface in use.
pub fn name(s: &State) -> &'static str {
    if s.lune.on { LUNE } else { STUDIO }
}

impl App {
    /// Settings ▸ Theme: the interface `name`, with its own theme, windows and browser as it was left. The project and
    /// the sound stay.
    pub fn set_interface(&mut self, name: &str) -> String {
        if name == TOOLS {
            return format!("{TOOLS}: coming in a later version");
        }
        let on = name == LUNE;
        if self.state.lune.on == on {
            return format!("Interface: {name}");
        }
        if self.state.bar.editing {
            self.toolbar_edit(false);
        }
        self.typing_release_all();
        let s = &mut self.state;
        let left = Place::of(s);
        let next = s.away.take().unwrap_or_else(|| Place::first(on, left.row_h));
        s.away = Some(left);
        let top = crate::views::work_y(s);
        settings::write(KEY, name);
        s.lune = Lune { on, ..Lune::load() };
        s.lune.listen();
        crate::snap::apply(s, crate::snap::load(on));
        let dy = crate::views::work_y(s) - top;
        if dy != 0.0 {
            crate::app::lift_windows(s, dy);
        }
        next.apply(s);
        if on && !s.session.transport.playing() {
            s.set_song_mode(true);
        }
        self.theme_of_interface();
        self.invalidate();
        format!("Interface: {name}")
    }

    /// Shows or hides the browser; Lune's stays as it was left for the next start.
    pub fn toggle_browser(&mut self) {
        let s = &mut self.state;
        s.show_browser = !s.show_browser;
        if s.lune.on {
            settings::write(BROWSER, if s.show_browser { "1" } else { "0" });
        }
    }

    /// A press (or a right click) on one of Lune's own controls.
    pub fn lune_act(&mut self, h: LHit, right: bool) {
        let at = self.mouse;
        let said = match h {
            LHit::Flow(f) => {
                let l = &mut self.state.lune;
                // The lit one's sign, again: its bar goes away.
                l.closed = l.flow == f && !l.closed;
                l.flow = f;
                l.keep();
                None
            }
            LHit::CloseBar => {
                self.state.lune.closed = !self.state.lune.closed;
                self.state.lune.keep();
                None
            }
            LHit::Tint(t) => {
                self.lune_tint(t);
                None
            }
            LHit::Foot(t) => {
                if let Some(g) = self.pl_grid() {
                    let h0 = pl::PGeom::new(&self.state, g).rows.height(t);
                    self.drag = Some(Drag::LuneHeight { t, y0: at.1, h0 });
                }
                None
            }
            LHit::Menu(i) => {
                self.lune_menu(i);
                None
            }
            LHit::Key(i) => {
                crate::lune_keys::run(self, i);
                return;
            }
            LHit::View(w) => {
                if w == Win::PianoRoll || !self.state.in_front(w) {
                    self.act(Action::ToggleWin(w));
                }
                None
            }
            LHit::Audio => {
                self.open_settings(crate::views::settings::AUDIO);
                None
            }
            LHit::Focus(n) => {
                mx::select(&mut self.state, n, false);
                if right {
                    self.state.raise(Win::Mixer);
                    self.mixer_scroll_to(n);
                }
                None
            }
            LHit::Send(n, dst) => {
                mx::select(&mut self.state, n, false);
                let items = crate::views::lune::send_items(&self.state, dst);
                self.state.playlist.popup = Some(Popup { x: at.0, y: at.1 + 10.0, items, sub: None, scroll: [0; 2] });
                None
            }
            LHit::ToStart | LHit::ToEnd => {
                self.lune_jump(h == LHit::ToEnd);
                None
            }
            LHit::Loop => {
                self.lune_loop();
                None
            }
            LHit::AllArm => {
                let armed: Vec<u16> = self.state.session.project.mixer.iter().filter(|m| m.armed).map(|m| m.index).collect();
                if armed.is_empty() { self.arm_tracks(&[self.state.selected_mixer], true) } else { self.arm_tracks(&armed, false) }
            }
            LHit::AllSolo => {
                let s = &mut self.state;
                mx::unsolo(s);
                pl::solo_rows(s, &[]);
                s.lune.solos = Default::default();
                Some("Solos off".into())
            }
            LHit::AllMute => {
                mx::unmute_all(&mut self.state);
                Some("Every mixer track is on".into())
            }
            LHit::AllListen => {
                for n in 0..=mx::inserts(&self.state.session) {
                    if mx::track(&self.state.session, n).is_some_and(|m| m.monitor == os_model::MONITOR_ON) {
                        mx::run(self, MCmd::Monitor(n, os_model::MONITOR_ARMED));
                    }
                }
                Some("Input monitoring: when armed, on every track".into())
            }
            LHit::AllHolds => {
                for h in &mut self.state.monitor.hold {
                    *h = (meters::SILENT, None);
                }
                None
            }
            LHit::Click => {
                self.metronome_menu(at.0, at.1 + 10.0);
                let rolls = crate::lune_menus::roll_items(&self.state);
                if let Some(p) = &mut self.state.playlist.popup {
                    p.items.push(PItem::head("Pre-roll and post-roll of a recording"));
                    p.items.extend(rolls);
                }
                None
            }
            LHit::Song => {
                self.drag = Some(Drag::LuneSong);
                self.lune_song();
                None
            }
            LHit::Zoom(more) => pl::run(self, if more { Cmd::ZoomIn } else { Cmd::ZoomOut }),
            LHit::Goto(n) => {
                mx::select(&mut self.state, n, false);
                self.mixer_scroll_to(n);
                None
            }
            LHit::Auto(n) => {
                mx::select(&mut self.state, n, false);
                let auto = self.automation_target(&Action::Fader(n));
                self.state.playlist.popup = Some(pl::knob_menu(&self.state, auto, Some(crate::typein::Target::Fader(n)), at.0, at.1 + 10.0));
                None
            }
            LHit::Clips => {
                self.state.lune.clips = !self.state.lune.clips;
                self.state.lune.keep();
                None
            }
            LHit::Row(r) => {
                let l = &mut self.state.lune;
                if self.ctrl && r != Row::Fader {
                    // Only that one over the fader.
                    l.rows[..Row::Fader as usize].fill(false);
                }
                l.rows[r as usize] = !l.rows[r as usize];
                l.keep();
                None
            }
            LHit::Rows(open) => {
                let l = &mut self.state.lune;
                l.rows[..Row::Fader as usize].fill(open);
                l.keep();
                None
            }
            LHit::Modify(m) => {
                let l = &mut self.state.lune;
                l.modifier = (l.modifier != Some(m)).then_some(m);
                l.took = None;
                None
            }
            LHit::Small => {
                self.state.lune.small = !self.state.lune.small;
                self.state.lune.keep();
                None
            }
            LHit::On(n, m) => {
                mx::select(&mut self.state, n, false);
                if right {
                    // A slot's right click is its menu here: a strip has no room for the arrow that opens it.
                    mx::right(self, if let MHit::SlotName(k) = m { MHit::SlotArrow(k) } else { m });
                    return self.invalidate();
                }
                match (m, self.state.lune.modifier) {
                    (MHit::SlotName(k), Some(Modifier::Copy)) => match self.state.lune.took {
                        Some(from) => mx::slot_drag::copy_slot(self, from, vec![(n, k)]),
                        None if mx::slot_name(&self.state.session, n, k).is_some() => {
                            self.state.lune.took = Some((n, k));
                            Some("Copied: click the places it goes to".into())
                        }
                        None => None,
                    },
                    (MHit::SlotName(k), Some(does)) if mx::slot_name(&self.state.session, n, k).is_some() => match does {
                        Modifier::Power => mx::hit(self, MHit::SlotLed(k)),
                        Modifier::Remove => mx::run(self, MCmd::SlotDelete(k)),
                        Modifier::Copy => None,
                    },
                    _ => mx::hit(self, m),
                }
            }
            LHit::Listen(n) => {
                self.lune_listen(n, &[n]);
                None
            }
            LHit::Freeze(t) => {
                self.state.playlist.track = t;
                if right {
                    let items = crate::lune_tracks::freeze_items(&self.state, t);
                    crate::lune_tracks::popup(self, items);
                    None
                } else {
                    crate::lune_tracks::run(self, TCmd::Freeze(t, crate::lune_tracks::ALL))
                }
            }
            LHit::Version(t) => {
                self.state.playlist.track = t;
                let items = crate::lune_tracks::version_items(&self.state, t);
                crate::lune_tracks::popup(self, items);
                None
            }
            LHit::Solo(n) => {
                let mates = crate::lune_tracks::mates(&self.state, n);
                self.lune_solo(&if mates.is_empty() { vec![n] } else { mates }, right);
                None
            }
            LHit::RowSolo(row) => {
                self.lune_solo_rows(&[row]);
                None
            }
            LHit::Xor(on) => {
                self.state.lune.xor = on;
                self.state.lune.keep();
                None
            }
            LHit::Views => {
                let items = crate::lune_menus::view_items(&self.state);
                self.state.playlist.popup = Some(Popup { x: at.0, y: at.1 + 10.0, items, sub: None, scroll: [0; 2] });
                None
            }
            LHit::Side(p) => {
                let l = &mut self.state.lune;
                l.away[p as usize] = !l.away[p as usize];
                l.keep();
                None
            }
            LHit::Opens(list) => {
                let items = crate::lune_menus::list_items(&self.state, list);
                self.state.playlist.popup = Some(Popup { x: at.0, y: at.1 + 10.0, items, sub: None, scroll: [0; 2] });
                None
            }
            LHit::Snap if right => {
                self.state.lune.relative = !self.state.lune.relative;
                self.state.lune.keep();
                Some(if self.state.lune.relative { "Relative grid snap: a moved clip keeps its distance to the grid" } else { "Snap to grid: a moved clip lands on the grid" }.into())
            }
            LHit::Snap => Some(crate::snap::toggle(&mut self.state)),
            LHit::Show(t) => {
                let h = &mut self.state.lune.hidden;
                if !h.remove(&t) {
                    h.insert(t);
                }
                None
            }
            LHit::ZoomBox => {
                self.state.lune.zooming = !self.state.lune.zooming;
                None
            }
            LHit::Octave(by) => {
                self.state.lune.octave = (self.state.lune.octave + by).clamp(-4, 5);
                None
            }
            LHit::Velocity(by) => {
                self.state.lune.velocity = (i32::from(self.state.lune.velocity) + by).clamp(10, 127) as u8;
                None
            }
            LHit::Spill(n) => {
                let l = &mut self.state.lune;
                l.spill = (l.spill != Some(n)).then_some(n);
                self.state.mixer_scroll = 0.0;
                None
            }
            LHit::SendTo(n) | LHit::OutTo(n) => {
                mx::select(&mut self.state, n, false);
                let cue = h == LHit::OutTo(n) && mx::track(&self.state.session, n).is_some_and(|m| m.lune.cue);
                let items = if cue { crate::lune_tracks::cue_items(&self.state, n) } else { destinations(&self.state, n, h == LHit::OutTo(n)) };
                self.state.playlist.popup = Some(Popup { x: at.0, y: at.1 + 10.0, items, sub: None, scroll: [0; 2] });
                None
            }
            LHit::Analog(n, sum) => {
                mx::select(&mut self.state, n, false);
                let items = analog_items(&self.state, n, sum);
                self.state.playlist.popup = Some(Popup { x: at.0, y: at.1 + 10.0, items, sub: None, scroll: [0; 2] });
                None
            }
            LHit::Bypass(part) => {
                let l = &mut self.state.lune;
                l.bypass = if l.bypass & part == part { l.bypass & !part } else { l.bypass | part };
                l.listen();
                None
            }
            LHit::Level if right || self.alt => {
                self.lune_level(0.0);
                None
            }
            LHit::Level => {
                self.drag = Some(Drag::LuneLevel { y0: at.1, v0: self.state.lune.level });
                None
            }
            LHit::Correct(e) if right || self.state.lune.correction[e as usize].is_none() => {
                if !right {
                    self.lune_correction_file(e);
                } else {
                    let l = &self.state.lune;
                    let c = |t| Cmd::Lune(t);
                    let mut items = vec![PItem::head(if e == Ears::Main { "Correction of the loudspeakers" } else { "Correction of the headphones" })];
                    if let Some((_, name)) = &l.correction[e as usize] {
                        items.push(PItem::new(name.clone(), c(TCmd::Correct(e))).mark(Mark::Check(l.correct == Some(e))));
                        items.push(PItem::new("None", c(TCmd::NoCorrection(e))));
                    }
                    items.push(PItem::new("Choose a file...", c(TCmd::CorrectionFile(e))));
                    crate::lune_tracks::popup(self, items);
                }
                None
            }
            LHit::Correct(e) => crate::lune_tracks::run(self, TCmd::Correct(e)),
            LHit::Mono | LHit::Dim | LHit::Mute => {
                let l = &mut self.state.lune;
                let v = match h {
                    LHit::Mono => &mut l.mono,
                    LHit::Dim => &mut l.dim,
                    _ => &mut l.mute,
                };
                *v = !*v;
                l.listen();
                None
            }
        };
        if said.is_some() {
            self.state.message = said;
        }
        self.invalidate();
    }

    /// The input monitoring of `all`, the step after track `n`'s: when armed, always, never.
    pub fn lune_listen(&mut self, n: u16, all: &[u16]) {
        let now = mx::track(&self.state.session, n).map_or(os_model::MONITOR_OFF, |m| m.monitor);
        let next = match now {
            os_model::MONITOR_OFF => os_model::MONITOR_ARMED,
            os_model::MONITOR_ARMED => os_model::MONITOR_ON,
            _ => os_model::MONITOR_OFF,
        };
        for &n in all {
            self.state.message = mx::run(self, MCmd::Monitor(n, next));
        }
    }

    /// The console `by` strips along.
    pub fn lune_scroll(&mut self, by: f32) {
        let w = crate::views::lune::strip_w(&self.state);
        self.scroll_set(crate::app::Scroll::MixerX, self.state.mixer_scroll + by * w);
    }

    /// The browser's next tab (`by` 1) or the one before.
    pub fn lune_tab(&mut self, by: i32) {
        let n = crate::views::browser::LUNE_TABS.len() as i32;
        let now = crate::views::browser::LUNE_TABS.iter().position(|t| t.1 == self.state.browser_tab).unwrap_or(0) as i32;
        if !self.state.show_browser {
            self.toggle_browser();
        }
        self.act(Action::BrowserTab(crate::views::browser::LUNE_TABS[(now + by).rem_euclid(n) as usize].1));
    }

    /// Every plugin window away, or back.
    pub fn lune_floating(&mut self) {
        let open: Vec<Win> = self.state.z.iter().copied().filter(|w| matches!(w, Win::Plugin | Win::Hosted(_))).chain(self.state.session.plugins.hosted.keys().copied().filter(|&k| self.state.editor_host.window_of(k).is_some()).map(Win::Hosted)).collect();
        if open.is_empty() {
            for w in std::mem::take(&mut self.state.lune.floating) {
                if !matches!(w, Win::Hosted(k) if !self.state.session.plugins.hosted.contains_key(&k)) {
                    self.state.raise(w);
                }
            }
        } else {
            self.state.lune.floating = open;
            self.close_windows(crate::app::CloseAll::Plugins);
        }
    }

    /// Solo in Lune: `strips` join the ones in solo, or leave them; with X-OR they alone. `alt`: with what feeds them.
    pub fn lune_solo(&mut self, strips: &[u16], alt: bool) {
        let s = &mut self.state;
        mx::track_ids(s);
        let ids: Vec<u32> = strips.iter().filter_map(|&n| mx::id_of(s, n)).collect();
        let on = latched(if s.mixer.solo.is_some() { &s.lune.solos.0 } else { &[] }, &ids, s.lune.xor);
        let now: Vec<u16> = s.session.project.mixer.iter().filter(|m| on.contains(&m.id.0)).map(|m| m.index).collect();
        if now.is_empty() {
            mx::unsolo(s);
        } else {
            mx::solo_set(s, &now, alt, false);
        }
        s.lune.solos.0 = on;
        self.invalidate();
    }

    /// The same for the arranger's tracks.
    pub fn lune_solo_rows(&mut self, rows: &[u16]) {
        let s = &mut self.state;
        let on = latched(if s.playlist.solo.is_some() { &s.lune.solos.1 } else { &[] }, rows, s.lune.xor);
        pl::solo_rows(s, &on);
        s.lune.solos.1 = on;
        self.invalidate();
    }

    pub fn lune_correction_file(&mut self, e: Ears) {
        let title = if e == Ears::Main { "Correction of the loudspeakers" } else { "Correction of the headphones" };
        let dlg = crate::filedlg::FileDlg::new(crate::filedlg::Mode::Open, title, "correction", crate::dialog::Then::Correction(e)).filter("Equalizer APO filters", &["txt"]);
        self.file_dialog(dlg);
    }

    /// The file chosen for the loudspeakers' correction, heard at once.
    pub fn lune_correction(&mut self, e: Ears, file: Option<std::path::PathBuf>) {
        let Some(file) = file else { return };
        self.state.message = Some(match curve(&file) {
            Ok(c) => {
                let said = format!("Correction: {}", c.1);
                settings::write(CORRECTION[e as usize], &file.to_string_lossy());
                self.state.lune.correction[e as usize] = Some(c);
                self.lune_correct(Some(e));
                said
            }
            Err(e) => e,
        });
    }

    pub fn lune_correct(&mut self, on: Option<Ears>) {
        self.state.lune.correct = on;
        settings::write(CORRECTION_ON, on.map_or("0", |e| if e == Ears::Main { "1" } else { "2" }));
        self.invalidate();
    }

    pub fn lune_no_correction(&mut self, e: Ears) {
        settings::write(CORRECTION[e as usize], "");
        self.state.lune.correction[e as usize] = None;
        if self.state.lune.correct == Some(e) {
            self.lune_correct(None);
        }
        self.invalidate();
    }

    /// The listening level, `db`.
    pub fn lune_level(&mut self, db: f32) {
        let l = &mut self.state.lune;
        l.level = db.clamp(LEVEL_MIN, 0.0);
        l.listen();
        self.hint = std::borrow::Cow::Owned(format!("Listening level: {}", level_text(l.level)));
        self.invalidate();
    }

    /// The song position under the mouse, on the song in little.
    pub fn lune_song(&mut self) {
        let Some(r) = self.hits.iter().rev().find(|h| h.action == Action::Lune(LHit::Song)).map(|h| h.rect) else { return };
        if let Some(range) = crate::song_pos_ui::range(&self.state) {
            let k = ((self.mouse.0 - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
            self.set_song_pos((f64::from(range) * f64::from(k)) as u32, false);
        }
    }

    /// ⏮ ⏭: the previous or next time marker, else the song's start or end.
    fn lune_jump(&mut self, on: bool) {
        let now = self.state.session.song_pos.max(self.state.session.transport.tick().max(0.0) as u32);
        let marks = crate::edit::playlist::markers(&self.state.session).iter().map(|m| m.position);
        let end = pl::clips(&self.state.session).iter().map(os_model::Clip::end).max().unwrap_or(0);
        let to = if on { marks.filter(|&t| t > now).min().unwrap_or(end) } else { marks.filter(|&t| t < now).max().unwrap_or(0) };
        self.state.set_song_mode(true);
        self.set_song_pos(to, true);
    }

    /// ⟳: the arranger's loop (its time selection) off, or back on; the first time, four bars from the song position.
    fn lune_loop(&mut self) {
        let s = &mut self.state;
        if s.playlist.range.is_some() {
            s.lune.last_loop = s.playlist.range.take();
        } else {
            let bar = s.session.project.bar_ticks().max(1);
            let from = s.session.song_pos / bar * bar;
            s.playlist.range = Some(s.lune.last_loop.unwrap_or((from, from + 4 * bar)));
            s.set_song_mode(true);
        }
    }

    /// Something let go over a slot of Lune's console: the track it is on becomes the current one and the slot answers
    /// as the Studio mixer's does.
    pub fn lune_aim(&mut self) {
        let (x, y) = self.mouse;
        let Some(h) = self.hits.iter_mut().rev().find(|h| h.rect.contains(x, y)) else { return };
        if let Action::Lune(LHit::On(n, m @ (MHit::SlotName(_) | MHit::SlotArrow(_)))) = h.action {
            h.action = Action::Mix(m);
            mx::select(&mut self.state, n, false);
        }
    }
}

/// The names a console (`sum`) or a tape machine can have, from kind 1.
pub fn analog_names(sum: bool) -> &'static [&'static str] {
    if sum { &os_dsp::analog::CONSOLES } else { &os_dsp::analog::TAPES }
}

/// The menu of track `n`'s console or tape: each kind, for it or for all of them (a console: all that others go to).
pub fn analog_items(s: &State, n: u16, sum: bool) -> Vec<PItem> {
    let now = mx::track(&s.session, n).map(|m| if sum { m.lune.sum } else { m.lune.tape });
    let kinds = |all: bool| -> Vec<PItem> {
        std::iter::once(&"Off")
            .chain(analog_names(sum))
            .enumerate()
            .map(|(k, name)| {
                let item = PItem::new(*name, Cmd::Mixer(MCmd::Analog { track: (!all).then_some(n), sum, kind: k as u8 }));
                if all { item } else { item.mark(crate::playlist::Mark::Radio(now == Some(k as u8))) }
            })
            .collect()
    };
    let mut items = vec![PItem::head(if sum { "Summing" } else { "Tape" })];
    items.extend(kinds(false));
    items.push(PItem::sep());
    items.push(PItem::sub(if sum { "Every bus" } else { "Every track" }, kinds(true)));
    items
}

/// `level` as the monitor shows it.
pub fn level_text(level: f32) -> String {
    if level <= LEVEL_MIN { "-inf dB".into() } else { format!("{level:.1} dB") }
}

/// The tracks `n` (the current track) can go to, those that already receive first: `only` as its output (its other
/// routes go), else one more send.
fn destinations(s: &State, n: u16, only: bool) -> Vec<PItem> {
    let ses = &s.session;
    let item = |d: u16| PItem::new(mx::name(ses, d), Cmd::Mixer(MCmd::Route { dst: d, only, side: false }));
    let free = |&d: &u16| d != n && !mx::makes_loop(ses, n, d) && (only || mx::send(ses, n, d).is_none());
    let (buses, others): (Vec<u16>, Vec<u16>) = (1..=mx::inserts(ses)).filter(free).partition(|&d| mx::receives(ses, d));
    let mut items = vec![PItem::head(if only { "Output" } else { "Send to" })];
    if n != 0 && free(&0) {
        items.push(item(0));
    }
    items.extend(buses.into_iter().map(item));
    items.push(PItem::sub("Other tracks", others.into_iter().map(item).collect()));
    if !only {
        items.extend([PItem::sep(), PItem::new("New cue mix (headphones)", Cmd::Lune(crate::lune_tracks::TCmd::NewCue))]);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_comes_back() {
        let l = Lune { flow: Flow::Mix, rows: [true, false, true, true, true, true, false, true, false], clips: true, roll: 2, ..Lune::default() };
        l.keep();
        assert_eq!(Lune::load(), l);
    }

    /// The tape's menu, for a track then for all of them; the console's for the buses only; one undo step each, and a
    /// saved project that has them again.
    #[test]
    fn a_tape_and_a_console_from_their_menus() {
        let mut app = App::new(None);
        app.state.session.project.get_mut().mixer = (0..5).map(os_model::MixerTrack::new).collect();
        for n in 1..3 {
            app.state.session.project.get_mut().mixer[n].routes = vec![3];
        }
        app.state.session.project.get_mut().mixer[3].routes = vec![0];
        let pick = |app: &mut App, items: Vec<PItem>, label: &str| {
            let it = items.into_iter().find(|i| i.label == label).unwrap_or_else(|| panic!("{label}"));
            let Cmd::Mixer(c) = it.cmd else { panic!("{label}: no command") };
            mx::run(app, c);
        };
        let kinds = |app: &App| app.state.session.project.mixer.iter().map(|m| (m.lune.tape, m.lune.sum)).collect::<Vec<_>>();
        let items = analog_items(&app.state, 1, false);
        pick(&mut app, items, "15 IPS");
        assert_eq!(kinds(&app), [(0, 0), (2, 0), (0, 0), (0, 0), (0, 0)]);
        let items = analog_items(&app.state, 1, false);
        assert_eq!(items.iter().filter(|i| i.mark == crate::playlist::Mark::Radio(true)).map(|i| &*i.label).collect::<Vec<_>>(), ["15 IPS"]);
        let all = analog_items(&app.state, 1, true).into_iter().find(|i| i.label == "Every bus").unwrap().children;
        pick(&mut app, all, "PUNCH");
        assert_eq!(kinds(&app), [(0, 2), (2, 0), (0, 0), (0, 2), (0, 0)], "the master and the bus");
        app.undo_key(false);
        assert_eq!(kinds(&app), [(0, 0), (2, 0), (0, 0), (0, 0), (0, 0)], "one step");
        let path = std::env::temp_dir().join(format!("onirique-bande-{}.onir", std::process::id()));
        app.save_to(path.clone());
        let mut back = App::new(None);
        back.open(path.clone());
        assert_eq!(back.state.session.project.mixer[1].lune, os_model::LuneStrip { tape: 2, ..os_model::LuneStrip::default() });
        assert!(!back.unsaved());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_monitor_only_ever_turns_down() {
        let mut l = Lune::default();
        assert_eq!(l.gain(), 1.0);
        l.dim = true;
        assert!((l.gain() - 0.1).abs() < 1e-6);
        l.level = LEVEL_MIN;
        assert_eq!(l.gain(), 0.0);
        (l.level, l.dim, l.mute) = (0.0, false, true);
        assert_eq!(l.gain(), 0.0);
    }
}
