// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The interface Lune: the same projects, windows and commands, laid out as a tape-and-console studio. This file holds
//! its state, the switch between the interfaces (Settings ▸ Theme) and what its own controls do; `views::lune` draws it.

use crate::app::{Action, App, Drag, State, Win};
use crate::mixer::{self as mx, MCmd, MHit};
use crate::playlist::{self as pl, Cmd, PItem, Popup};
use crate::meters;
use crate::settings_file as settings;
use os_model::{ChannelKind, ClipSource};
use std::path::PathBuf;

/// The Theme page's three interfaces, in the buttons' order.
pub const STUDIO: &str = "Studio";
pub const LUNE: &str = "Lune";
pub const TOOLS: &str = "Outils";

const KEY: &str = "interface";
const VIEW: &str = "lune_view";
const BROWSER: &str = "lune_browser";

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
    Eq,
    Inserts,
    Sends,
    Output,
    Fader,
}

/// What a click on an insert does instead of opening it, while its key is lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Power,
    Remove,
}

impl Row {
    pub const ALL: [Row; 7] = [Row::Inputs, Row::Utility, Row::Eq, Row::Inserts, Row::Sends, Row::Output, Row::Fader];

    pub fn name(self) -> &'static str {
        ["INPUTS", "UTILITY", "EQ", "INSERTS", "SENDS", "OUTPUT", "FADER"][self as usize]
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
    pub copying: bool,
    /// The view before the zoom on the selection: bar width, scroll.
    pub zoomed: Option<(f32, f32, f32)>,
    /// The nudge's step, a place in `lune_edit::NUDGES`.
    pub nudge: usize,
    /// How much taller than they are the waveforms are drawn.
    pub waves: f32,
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
            last_loop: None,
            range: None,
            tracks: (0, 0),
            copied: None,
            pressed: None,
            copying: false,
            zoomed: None,
            nudge: 2,
            waves: 1.0,
            heard: Default::default(),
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
            typing: !on,
            browser: !on || browser_kept(),
            browser_w: crate::browser::load_width(on),
            browser_tab: 0,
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

impl Lune {
    /// As the last session left it.
    pub fn load() -> Lune {
        let mut l = Lune { on: kept(), ..Lune::default() };
        // "flow rows small clips", e.g. "3 111011 0 1".
        let kept = settings::get(VIEW).unwrap_or_default();
        let mut parts = kept.split(' ');
        if let Some(f) = parts.next().and_then(|p| p.parse::<usize>().ok()).and_then(|i| Flow::ALL.get(i)) {
            l.flow = *f;
        }
        for (r, c) in l.rows.iter_mut().zip(parts.next().unwrap_or_default().chars()) {
            *r = c == '1';
        }
        l.small = parts.next() == Some("1");
        l.clips = parts.next() == Some("1");
        l
    }

    fn keep(&self) {
        let rows: String = self.rows.iter().map(|&r| if r { '1' } else { '0' }).collect();
        settings::write(VIEW, &format!("{} {rows} {} {}", self.flow as usize, u8::from(self.small), u8::from(self.clips)));
    }

    /// The gain the loudspeakers get.
    pub fn gain(&self) -> f32 {
        if self.mute || self.level <= LEVEL_MIN { 0.0 } else { 10f32.powf((self.level - if self.dim { DIM_DB } else { 0.0 }) / 20.0) }
    }

    fn listen(&self) {
        os_session::device::set_listen(self.gain(), self.mono);
    }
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
    Nudge,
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
        let dy = crate::views::work_y(s) - top;
        if dy != 0.0 {
            crate::app::lift_windows(s, dy);
        }
        next.apply(s);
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
                self.state.lune.flow = f;
                self.state.lune.keep();
                None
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
                if let Some((row, _)) = s.playlist.solo {
                    pl::toggle_solo(s, row);
                }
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
                    (MHit::SlotName(k), Some(does)) if mx::slot_name(&self.state.session, n, k).is_some() => match does {
                        Modifier::Power => mx::hit(self, MHit::SlotLed(k)),
                        Modifier::Remove => mx::run(self, MCmd::SlotDelete(k)),
                    },
                    _ => mx::hit(self, m),
                }
            }
            LHit::Listen(n) => {
                let now = mx::track(&self.state.session, n).map_or(os_model::MONITOR_OFF, |m| m.monitor);
                let next = match now {
                    os_model::MONITOR_OFF => os_model::MONITOR_ARMED,
                    os_model::MONITOR_ARMED => os_model::MONITOR_ON,
                    _ => os_model::MONITOR_OFF,
                };
                mx::run(self, MCmd::Monitor(n, next))
            }
            LHit::Solo(n) => mx::run(self, if right || self.alt { MCmd::AltSolo(n) } else { MCmd::Solo(n) }),
            LHit::RowSolo(row) => {
                pl::toggle_solo(&mut self.state, row);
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
                let items = destinations(&self.state, n, matches!(h, LHit::OutTo(_)));
                self.state.playlist.popup = Some(Popup { x: at.0, y: at.1 + 10.0, items, sub: None, scroll: [0; 2] });
                None
            }
            LHit::Nudge => {
                self.state.lune.nudge = (self.state.lune.nudge + 1) % crate::lune_edit::NUDGES.len();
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
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_comes_back() {
        let l = Lune { flow: Flow::Mix, rows: [true, false, true, true, false, true, false], clips: true, ..Lune::default() };
        l.keep();
        assert_eq!(Lune::load(), l);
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
