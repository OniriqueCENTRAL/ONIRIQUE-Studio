// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The interface Lune (`crate::lune`, `views::lune`): the switch on the Theme page and back, what its controls do to
//! the project, and that a partial repaint draws what a whole one does.

use crate::app::{Action, App, Win, THEME_DIR};
use crate::lune::{Flow, LHit, Modifier, Row, Side, LUNE, STUDIO, TOOLS};
use crate::mixer::{self as mx, MHit};
use crate::views::settings::{SAct, THEME};
use os_ui::{Canvas, Rect};

/// The test project with channels 0 and 1 (mixer tracks 1 and 2) on its first two playlist tracks, and two markers.
fn song() -> os_model::Project {
    use os_model::{Arrangement, Clip, ClipSource, TimeMarker};
    let mut p = crate::projects::test_project();
    let clip = |at: u32, track: u16| Clip::new(at, 1536, track, ClipSource::Channel(track));
    let mark = |position: u32, name: &str| TimeMarker { position, kind: 0, name: name.into(), numerator: 4, denominator: 4, scale: 0, root: 0, flag: 0, scale_index: 0, id: Default::default() };
    let markers = vec![mark(0, "Intro"), mark(1536, "Verse")];
    p.arrangements = vec![Arrangement { clips: vec![clip(0, 0), clip(1536, 1)], markers, ..Arrangement::default() }];
    p
}

/// The test project in a window of `w` by `h`, in Lune; the user's folder is a temporary one.
fn app(name: &str, w: u32, h: u32) -> (App, Canvas, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("onirique-lune-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    THEME_DIR.with(|d| *d.borrow_mut() = Some(dir.clone()));
    let mut a = App::new(None);
    a.state.session.project = crate::locked::Locked::new(song());
    let mut c = Canvas::new(w, h, 1.0).unwrap();
    a.set_interface(LUNE);
    still(&mut a, &mut c);
    (a, c, dir)
}

fn end(dir: &std::path::Path) {
    THEME_DIR.with(|d| *d.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(dir);
}

fn still(a: &mut App, c: &mut Canvas) {
    a.paint(c, None);
}

fn at(a: &App, act: &Action) -> Rect {
    a.hits.iter().rev().find(|h| &h.action == act).map(|h| h.rect).unwrap_or_else(|| panic!("no hit for {act:?}"))
}

fn click(a: &mut App, c: &mut Canvas, act: &Action) {
    let r = at(a, act);
    a.mouse_move(r.cx(), r.cy());
    a.mouse_down();
    a.mouse_up();
    still(a, c);
}

#[test]
fn the_theme_page_switches_the_interface_and_back() {
    let (mut a, mut c, dir) = app("switch", 1600, 900);
    a.set_interface(STUDIO);
    a.open_settings(THEME);
    a.settings_act(SAct::Preset(4));
    still(&mut a, &mut c);
    let button = |n: &'static str| Action::Settings(SAct::Button(n));
    let (x, y) = (at(&a, &button(STUDIO)), at(&a, &button(LUNE)));
    assert!(x.x < y.x && y.x < at(&a, &button(TOOLS)).x && x.y == y.y, "Studio, Lune, Outils in a row");
    let (look, design, project) = (a.theme.colors.clone(), a.design(), a.state.session.project.clone());

    click(&mut a, &mut c, &button(TOOLS));
    assert!(!a.state.lune.on, "not made yet: nothing changes");
    click(&mut a, &mut c, &button(LUNE));
    assert!(a.state.lune.on && a.theme.colors != look);
    assert_eq!(a.state.playlist.row_h, crate::lune::ROW_H);
    let next = App::new(None).state;
    assert!(next.lune.on && next.playlist.row_h == crate::lune::ROW_H, "the next start opens in it");
    let kept = |a: &mut App| {
        crate::playlist::store_view(&mut a.state);
        crate::playlist::load_view(&mut a.state);
        a.state.playlist.row_h
    };
    assert_eq!(kept(&mut a), crate::lune::ROW_H);
    a.state.playlist.row_h = 60.0;
    assert_eq!(kept(&mut a), 60.0, "a height set by hand stays");
    a.state.playlist.row_h = crate::lune::ROW_H;
    a.state.session.project = crate::locked::Locked::new(project.clone());
    a.open_settings(THEME);
    still(&mut a, &mut c);
    click(&mut a, &mut c, &button(STUDIO));
    assert!(!a.state.lune.on && a.theme.colors == look && a.design() == design, "the look it was left with");
    assert_eq!(a.state.playlist.row_h, crate::playlist::ROW_H);
    assert!(*a.state.session.project == project, "the project is the same in both");
    end(&dir);
}

/// Studio and Lune are apart: neither lists, loads or keeps the other's themes, and each has its own browser and windows.
#[test]
fn each_interface_keeps_its_own_settings() {
    let (mut a, mut c, dir) = app("apart", 1600, 900);
    let file = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
    let names = |a: &App| a.state.settings.themes.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    a.open_settings(THEME);
    assert_eq!(names(&a), ["Lune", "Nouvelle lune", "Clair de lune", "Lune bleue", "Lune rousse"]);
    still(&mut a, &mut c);
    let offered = |a: &App, act: SAct| a.hits.iter().any(|h| h.action == Action::Settings(act.clone()));
    assert!(offered(&a, SAct::Preset(4)) && !offered(&a, SAct::Skin(0)), "no skins in Lune");
    a.settings_act(SAct::Preset(3));
    let blue = a.theme.colors.clone();
    assert!(file("lune.flstheme").contains("OniriqueSquare=1") && file("current.flstheme").is_empty());

    // A theme of FL's is turned down in Lune, one of Lune's in Studio.
    let fl = dir.join("Night.flstheme");
    std::fs::write(&fl, "Hue=-18\nSaturation=6\nLightness=-57\nSelected=-4546441\n").unwrap();
    a.load_theme_file(&fl);
    assert_eq!(a.theme.colors, blue);
    assert!(a.state.message.as_deref().unwrap().contains("Studio"));
    a.settings_act(SAct::Button(crate::views::settings::SAVE_PRESET));
    a.name_ok();
    assert!(dir.join("themes-lune/Lune bleue custom.flstheme").exists());
    a.settings_act(SAct::Button("Reset"));
    assert_eq!(a.state.settings.preset, 0, "Lune's own theme");

    // Lune starts without the browser; each has it as it was left.
    assert!(!a.state.show_browser);
    a.act(Action::ToggleWin(Win::Browser));
    a.state.browser_w = 320.0;
    a.state.raise(Win::Mixer);
    a.set_interface(STUDIO);
    assert!(a.state.show_browser && a.state.browser_w == crate::views::BROWSER_W);
    assert!(a.state.shown(Win::ChannelRack) && !a.state.shown(Win::Mixer));
    assert!(!names(&a).iter().any(|n| n.contains("une")), "{:?}", names(&a));
    a.theme_undo(false);
    assert_eq!(a.theme.colors, os_theme::Palette::default(), "Lune's steps are not Studio's");
    a.load_theme_file(&dir.join("lune.flstheme"));
    assert_eq!(a.theme.colors, os_theme::Palette::default());
    a.load_theme_file(&fl);
    let night = a.theme.colors.clone();
    a.act(Action::ToggleWin(Win::Browser));
    a.set_interface(LUNE);
    assert!(a.state.show_browser && a.state.browser_w == 320.0 && a.state.docked() == Some(Win::Mixer));
    assert!(App::new(None).state.show_browser, "Lune's browser, left open, opens at the next start");
    a.set_interface(STUDIO);
    assert!(!a.state.show_browser && a.theme.colors == night && file("current.flstheme").contains("Hue=-18"));
    end(&dir);
}

/// The browser in Lune: its tabs, its rows and its search answer, and it repaints in parts as in whole.
#[test]
fn lunes_browser_answers() {
    let (mut a, mut c, dir) = app("browser", 1600, 900);
    click(&mut a, &mut c, &Action::ToggleWin(Win::Browser));
    for (_, tab, _) in crate::views::browser::LUNE_TABS {
        click(&mut a, &mut c, &Action::BrowserTab(tab));
        let whole = c.pixmap.clone();
        a.paint(&mut c, Some(Rect::new(40.0, 200.0, 90.0, 300.0)));
        assert!(whole.data() == c.pixmap.data(), "tab {tab}");
    }
    click(&mut a, &mut c, &Action::BrowserTab(2));
    let n = crate::views::browser::rows(&a.state).len();
    let i = crate::views::browser::rows(&a.state).iter().position(|r| r.open == Some(false)).expect("a folder");
    click(&mut a, &mut c, &Action::BrowserRow(i));
    assert!(crate::views::browser::rows(&a.state).len() > n, "it opened");
    let list = at(&a, &Action::BrowserList);
    assert_eq!((list.bottom(), a.state.screen.1), (900.0 - crate::views::lune::STATUS_H - 6.0, 900.0), "{list:?}");
    click(&mut a, &mut c, &Action::BrowserSearch);
    assert!(a.state.browser_search_focus);
    end(&dir);
}

/// The two files 0.2.0 left: the theme laid over Lune goes, each interface has its own again.
#[test]
fn themes_kept_by_0_2_0_are_split() {
    let dir = std::env::temp_dir().join(format!("onirique-lune-split-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("themes")).unwrap();
    THEME_DIR.with(|d| *d.borrow_mut() = Some(dir.clone()));
    let put = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
    let lune = crate::lune::default_theme();
    crate::settings_file::write("interface", LUNE);
    put("current.flstheme", "Hue=40\n");
    put("interface-studio.txt", "Citrus\nHue=-18\n");
    put("interface-lune.txt", &format!("Lemon\n{lune}"));
    put("themes/Mienne.flstheme", &lune);
    let a = App::new(None);
    assert_eq!(a.state.fl_text.as_deref(), Some(lune.as_str()));
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).ok();
    assert_eq!((read("current.flstheme").as_deref(), read("design.txt").as_deref()), (Some("Hue=-18\n"), Some("Citrus")));
    assert!(read("interface-studio.txt").is_none() && read("themes/Mienne.flstheme").is_none() && read("themes-lune/Mienne.flstheme").is_some());
    end(&dir);
}

/// Every view at the smallest, a usual and a large window: nothing reaches outside, and a repaint of any part draws
/// what a whole one does.
#[test]
fn partial_repaints_match_whole_ones() {
    for (w, h) in [(1024, 600), (1440, 810), (1920, 1080)] {
        let (mut a, mut c, dir) = app("partial", w, h);
        for win in [Win::Playlist, Win::Mixer] {
            a.state.raise(win);
            for flow in Flow::ALL {
                a.lune_act(LHit::Flow(flow), false);
                still(&mut a, &mut c);
                let whole = c.pixmap.clone();
                let (w, h) = (w as f32, h as f32);
                for k in 0..6 {
                    let x = w * k as f32 / 6.0 + 3.0;
                    a.paint(&mut c, Some(Rect::new(x, 0.0, w / 9.0, h)));
                    a.paint(&mut c, Some(Rect::new(0.0, h * k as f32 / 6.0 + 1.0, w, h / 11.0)));
                }
                let off = whole.data().iter().zip(c.pixmap.data()).position(|(a, b)| a != b);
                assert_eq!(off.map(|i| (i / 4 % w as usize, i / 4 / w as usize)), None, "{win:?} {flow:?} at {w} x {h}");
            }
        }
        end(&dir);
    }
}

/// Every control of Lune in sight answers a left and a right click without harm, whatever was open.
#[test]
fn every_control_answers() {
    let (mut a, mut c, dir) = app("answers", 1440, 900);
    for win in [Win::Playlist, Win::Mixer] {
        a.state.raise(win);
        still(&mut a, &mut c);
        let mut all: Vec<LHit> = Vec::new();
        for h in &a.hits {
            if let Action::Lune(l) = &h.action {
                if !all.contains(l) {
                    all.push(l.clone());
                }
            }
        }
        assert!(all.len() > 20, "{win:?}: {}", all.len());
        for l in all {
            for right in [false, true] {
                a.lune_act(l.clone(), right);
                a.mouse_up();
                still(&mut a, &mut c);
                a.state.playlist.popup = None;
                a.state.settings.open = false;
            }
        }
    }
    end(&dir);
}

/// The same fader lies down in a track's header and stands in the console: right and up are louder, and the cap stays
/// under the mouse.
#[test]
fn faders_follow_the_mouse_both_ways() {
    let (mut a, mut c, dir) = app("faders", 1600, 900);
    let find = |a: &App, lying: bool| {
        a.hits.iter().find(|h| matches!(h.action, Action::Fader(n) if n != 0) && (h.rect.w > h.rect.h) == lying).map(|h| (h.action.clone(), h.rect)).expect("a fader")
    };
    let mut drag = |a: &mut App, lying: bool, by: f32| {
        let (act, r) = find(a, lying);
        let Action::Fader(n) = act else { unreachable!() };
        crate::control_ui::settle_ids(&mut a.state);
        let v0 = mx::volume(&a.state.session, n);
        a.mouse_move(r.cx(), r.cy());
        a.mouse_down();
        let (dx, dy) = if lying { (by, 0.0) } else { (0.0, -by) };
        for k in 1..=4 {
            a.mouse_move(r.cx() + dx * k as f32 / 4.0, r.cy() + dy * k as f32 / 4.0);
            a.paint(&mut c, None);
        }
        a.mouse_up();
        let travel = if lying { r.w - crate::views::lune::SLIDER_ENDS } else { r.h - crate::views::lune::FADER_ENDS };
        (mx::volume(&a.state.session, n) - v0, f64::from(by / travel))
    };
    for (lying, win) in [(true, Win::Playlist), (false, Win::Mixer)] {
        a.state.raise(win);
        still(&mut a, &mut Canvas::new(1600, 900, 1.0).unwrap());
        for by in [-12.0, 8.0] {
            let (got, want) = drag(&mut a, lying, by);
            assert!((got - want).abs() < 0.01, "lying {lying}, {by} px: {got} for {want}");
        }
    }
    end(&dir);
}

/// A click on another track's empty insert adds the effect to that track; spill keeps a bus, what feeds it and the
/// main strip; the loop key gives back the loop it took.
#[test]
fn the_console_acts_on_the_strip_clicked() {
    let (mut a, mut c, dir) = app("console", 1600, 900);
    a.state.raise(Win::Mixer);
    mx::select(&mut a.state, 1, false);
    still(&mut a, &mut c);
    let slot = |h: &crate::app::Hit| matches!(h.action, Action::Lune(LHit::On(3, MHit::SlotName(_))));
    let act = a.hits.iter().find(|h| slot(h)).map(|h| h.action.clone()).expect("track 3's inserts");
    click(&mut a, &mut c, &act);
    assert_eq!(a.state.selected_mixer, 3);

    a.state.playlist.range = Some((96, 480));
    a.lune_act(LHit::Loop, false);
    assert_eq!(a.state.playlist.range, None);
    a.lune_act(LHit::Loop, false);
    assert_eq!(a.state.playlist.range, Some((96, 480)));

    // With POWER lit a click on an effect turns it off, with REMOVE it takes it away.
    let slot = |a: &App| mx::track(&a.state.session, 3).unwrap().slots.iter().position(|s| s.is_some()).map(|k| k as u8);
    if let Some(k) = slot(&a) {
        let on = |a: &App| mx::track(&a.state.session, 3).unwrap().slot_on[usize::from(k)];
        let was = on(&a);
        a.lune_act(LHit::Modify(Modifier::Power), false);
        a.lune_act(LHit::On(3, MHit::SlotName(k)), false);
        assert!(on(&a) != was);
        a.lune_act(LHit::Modify(Modifier::Remove), false);
        a.lune_act(LHit::On(3, MHit::SlotName(k)), false);
        assert_eq!(mx::slot_name(&a.state.session, 3, k), None);
        a.lune_act(LHit::Modify(Modifier::Remove), false);
        assert_eq!(a.state.lune.modifier, None);
    }

    // The song in little: a press in its middle puts the position in the song's middle.
    a.lune_act(LHit::Flow(Flow::Mix), false);
    a.state.lune.closed = false;
    still(&mut a, &mut c);
    let r = at(&a, &Action::Lune(LHit::Song));
    let range = crate::song_pos_ui::range(&a.state).expect("a song");
    click(&mut a, &mut c, &Action::Lune(LHit::Song));
    let off = a.state.session.song_pos as f32 - range as f32 / 2.0;
    assert!(off.abs() <= 1.5 * range as f32 / r.w, "{off} of {range}");

    a.lune_act(LHit::Row(Row::Console), false);
    assert!(!a.state.lune.rows[Row::Console as usize]);
    end(&dir);
}

/// Presses `key` with "Ctrl+Shift+" ... before it, as typed on an American keyboard.
fn press(a: &mut App, keys: &str) {
    use crate::keys::{Key, NamedKey};
    let mut parts: Vec<&str> = keys.split('+').collect();
    let k = parts.pop().unwrap();
    a.shift = parts.contains(&"Shift");
    let key = match k {
        "Del" => Key::Named(NamedKey::Delete),
        "Enter" => Key::Named(NamedKey::Enter),
        "Esc" => Key::Named(NamedKey::Escape),
        "Space" => Key::Named(NamedKey::Space),
        "Tab" => Key::Named(NamedKey::Tab),
        "Up" => Key::Named(NamedKey::ArrowUp),
        "Down" => Key::Named(NamedKey::ArrowDown),
        "F1" => Key::Named(NamedKey::F1),
        k => Key::Character(k.into()),
    };
    a.key(&key, parts.contains(&"Ctrl"), parts.contains(&"Alt"));
    a.shift = false;
}

/// The clips as (start, length, track), in time order.
fn layout(a: &App) -> Vec<(u32, u32, u16)> {
    let mut v: Vec<_> = crate::playlist::clips(&a.state.session).iter().map(|c| (c.position, c.length, c.track)).collect();
    v.sort_unstable();
    v
}

/// Where tick `t` of track `row` is on the screen, `dy` below its top.
fn spot(a: &App, t: u32, row: u16, dy: f32) -> (f32, f32) {
    let g = crate::playlist::PGeom::new(&a.state, a.pl_grid().unwrap());
    (g.x_of(t as f32), g.y_of(row) + dy)
}

fn drag(a: &mut App, c: &mut Canvas, from: (f32, f32), to: (f32, f32)) {
    a.mouse_move(from.0, from.1);
    a.mouse_down();
    a.mouse_move((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    a.mouse_move(to.0, to.1);
    a.mouse_up();
    still(a, c);
}

#[test]
fn the_one_pointer_selects_time_and_moves_clips() {
    let (mut a, mut c, dir) = app("pointer", 1600, 900);
    // Below a clip's name: time, on the tracks the mouse goes over.
    let (from, to) = (spot(&a, 384, 0, 50.0), spot(&a, 1152, 1, 50.0));
    drag(&mut a, &mut c, from, to);
    assert_eq!((a.state.lune.range, a.state.lune.tracks), (Some((384, 1152)), (0, 1)));
    assert_eq!(layout(&a), [(0, 1536, 0), (1536, 1536, 1)], "no clip moved");
    assert_eq!(a.state.session.song_pos, 384, "it plays from there");
    // A click: the place, nothing lit.
    let p = spot(&a, 768, 0, 50.0);
    drag(&mut a, &mut c, p, p);
    assert_eq!((a.state.lune.range, a.state.session.song_pos), (None, 768));
    // Its name: the clip, and the light goes with it.
    let (from, to) = (spot(&a, 700, 0, 6.0), spot(&a, 700 + 1536, 0, 6.0));
    drag(&mut a, &mut c, from, to);
    assert_eq!(layout(&a), [(1536, 1536, 0), (1536, 1536, 1)]);
    assert_eq!(a.state.lune.range, Some((1536, 3072)));
    // Alt: a copy, still on the grid.
    a.alt = true;
    let (from, to) = (spot(&a, 1700, 0, 6.0), spot(&a, 1700 - 1536, 0, 6.0));
    drag(&mut a, &mut c, from, to);
    a.alt = false;
    assert_eq!(layout(&a), [(0, 1536, 0), (1536, 1536, 0), (1536, 1536, 1)]);
    // Its edge: a trim.
    let (from, to) = (spot(&a, 3070, 1, 50.0), spot(&a, 2304, 1, 50.0));
    drag(&mut a, &mut c, from, to);
    assert_eq!(layout(&a), [(0, 1536, 0), (1536, 768, 1), (1536, 1536, 0)]);
    end(&dir);
}

#[test]
fn an_edit_takes_what_is_lit() {
    let (mut a, _c, dir) = app("edits", 1600, 900);
    let light = |a: &mut App, r: (u32, u32), t: (u16, u16)| {
        a.state.playlist.sel.clear();
        (a.state.playlist.track, a.state.lune.tracks, a.state.lune.range) = (t.0, t, Some(r));
    };
    let start = layout(&a);
    light(&mut a, (384, 768), (0, 0));
    press(&mut a, "Ctrl+c");
    assert_eq!(layout(&a), start, "a copy cuts nothing");
    press(&mut a, "x");
    assert_eq!(layout(&a), [(0, 384, 0), (768, 768, 0), (1536, 1536, 1)]);
    // One step back.
    press(&mut a, "Ctrl+z");
    assert_eq!(layout(&a), start);
    light(&mut a, (384, 768), (0, 0));
    press(&mut a, "Shift+Del");
    assert_eq!(layout(&a), [(0, 384, 0), (384, 768, 0), (1536, 1536, 1)], "what follows on the track closes the gap");
    // The pieces are not one clip: 384 ticks are missing between them.
    light(&mut a, (0, 1152), (0, 0));
    press(&mut a, "Ctrl+h");
    assert_eq!(layout(&a).len(), 3);
    press(&mut a, "Ctrl+z");
    assert_eq!(layout(&a), start);
    // Split and heal.
    light(&mut a, (384, 768), (0, 1));
    press(&mut a, "b");
    assert_eq!(layout(&a), [(0, 384, 0), (384, 384, 0), (768, 768, 0), (1536, 1536, 1)]);
    press(&mut a, "Ctrl+h");
    assert_eq!(layout(&a), start);
    // Duplicate after itself, over what is there.
    light(&mut a, (0, 384), (0, 0));
    press(&mut a, "Ctrl+d");
    assert_eq!(layout(&a), [(0, 384, 0), (384, 384, 0), (768, 768, 0), (1536, 1536, 1)]);
    assert_eq!(a.state.lune.range, Some((384, 768)), "the copy is lit");
    // Trims.
    light(&mut a, (1920, 2304), (1, 1));
    press(&mut a, "Ctrl+t");
    assert!(layout(&a).contains(&(1920, 384, 1)));
    // Nudges: 1/4 at first.
    press(&mut a, ".");
    assert!(layout(&a).contains(&(1920 + 96 * 4 / 4, 384, 1)), "{:?}", layout(&a));
    press(&mut a, "Esc");
    assert_eq!(a.state.lune.range, None);
    press(&mut a, "x");
    assert!(layout(&a).iter().any(|c| c.2 == 1), "nothing lit: nothing goes");
    end(&dir);
}

#[test]
fn each_interface_has_its_own_keys() {
    let (mut a, mut c, dir) = app("keys", 1600, 900);
    let typing = |a: &App| a.typing_on();
    assert!(!typing(&a) && a.state.playlist.tool == crate::playlist::PlTool::Select, "Lune's letters are commands");
    // K is the metronome, B splits; Studio's Ctrl+M mutes in Lune.
    let click = crate::metronome::on();
    press(&mut a, "k");
    assert_ne!(crate::metronome::on(), click);
    press(&mut a, "k");
    a.state.lune.range = Some((0, 1536));
    press(&mut a, "Ctrl+m");
    assert!(crate::metronome::on() == click && crate::playlist::clips(&a.state.session)[0].muted);
    // The console, and back.
    press(&mut a, "Ctrl+=");
    still(&mut a, &mut c);
    assert_eq!(a.state.docked(), Some(Win::Mixer));
    press(&mut a, "Ctrl+F1");
    assert_eq!(a.state.docked(), Some(Win::Playlist));
    // The menus write them.
    let key = |a: &App, label: &str| {
        let it = crate::views::menus::MENUS.iter().flat_map(|m| m.cols).flat_map(|(_, i)| i.iter()).find(|i| i.label == label).unwrap();
        crate::views::menus::shortcut_now(&a.state, it)
    };
    assert_eq!((key(&a, "Mixer"), key(&a, "Save new version")), ("Ctrl+F2", "Ctrl+Shift+S"));
    // The list of them all, whole on the screen.
    crate::lune_keys::show(&mut a);
    still(&mut a, &mut c);
    let popup = a.state.playlist.popup.clone().unwrap();
    assert!(popup.items.iter().any(|i| i.label == "Heal Separation" && i.key == "Ctrl+H"));
    a.state.playlist.popup = None;
    // Studio keeps FL's, with its typing keyboard and its tool.
    a.set_interface(STUDIO);
    assert!(typing(&a) && a.state.playlist.tool == crate::playlist::PlTool::Draw);
    assert_eq!((key(&a, "Mixer"), key(&a, "Save new version")), ("F9", "Ctrl+N"));
    press(&mut a, "Ctrl+m");
    assert_ne!(crate::metronome::on(), click);
    press(&mut a, "Ctrl+m");
    a.set_interface(LUNE);
    assert!(!typing(&a));
    end(&dir);
}

/// Lune's solos join each other (LATCH) or put the others out (X-OR), and Alt or CLEAR ends them all.
#[test]
fn solos_join_or_replace_each_other() {
    let (mut a, mut c, dir) = app("solos", 1600, 900);
    let rows = |a: &App| (0..2).map(|t| crate::playlist::track_on(&a.state.session, t)).collect::<Vec<_>>();
    let strips = |a: &App| [1, 2, 3].map(|n| mx::track(&a.state.session, n).unwrap().enabled);
    let (was_rows, was) = (rows(&a), strips(&a));
    a.lune_act(LHit::RowSolo(0), false);
    assert_eq!(rows(&a), [true, false]);
    a.lune_act(LHit::RowSolo(1), false);
    assert_eq!((rows(&a), &a.state.lune.solos.1[..]), (vec![true, true], &[0, 1][..]));
    a.lune_act(LHit::RowSolo(0), false);
    assert_eq!(rows(&a), [false, true]);
    a.lune_act(LHit::Solo(1), false);
    a.lune_act(LHit::Solo(2), false);
    assert_eq!(strips(&a), [true, true, false]);
    a.lune_act(LHit::Xor(true), false);
    a.lune_act(LHit::Solo(3), false);
    assert_eq!((strips(&a), a.state.lune.solos.0.len()), ([false, false, true], 1));
    a.lune_act(LHit::AllSolo, false);
    assert_eq!((rows(&a), strips(&a)), (was_rows, was));
    assert!(a.state.mixer.solo.is_none() && a.state.playlist.solo.is_none());
    // The other way: Alt on a lit one.
    a.lune_act(LHit::Solo(1), false);
    a.alt = true;
    assert!(a.lune_press(&Action::Lune(LHit::Solo(2))));
    a.alt = false;
    assert_eq!(strips(&a), was);
    still(&mut a, &mut c);
    end(&dir);
}

/// The TRACKS tab: its lamp takes a track out of the timeline, a click goes to one; the views put the strips away.
#[test]
fn tracks_and_views_hide_and_come_back() {
    use crate::views::browser::{self as view, Item};
    let (mut a, mut c, dir) = app("hide", 1600, 900);
    click(&mut a, &mut c, &Action::ToggleWin(Win::Browser));
    assert_eq!(a.state.browser_tab, view::TRACK_TAB);
    let list = view::rows(&a.state);
    assert!(list.iter().any(|r| r.item == Item::Track(0)) && list.iter().any(|r| r.item == Item::Track(1)));
    let y = |a: &App, t: u16| spot(a, 0, t, 0.0).1;
    let (y0, y1) = (y(&a, 0), y(&a, 1));
    click(&mut a, &mut c, &Action::Lune(LHit::Show(0)));
    assert!(y(&a, 1) == y0 && !a.hits.iter().any(|h| h.action == Action::PlHeader(0)));
    click(&mut a, &mut c, &Action::Lune(LHit::Show(0)));
    assert_eq!(y(&a, 1), y1);
    let i = list.iter().position(|r| r.item == Item::Track(1)).unwrap();
    click(&mut a, &mut c, &Action::BrowserRow(i));
    assert_eq!((a.state.playlist.track, a.state.lune.tracks), (1, (1, 1)));

    let grid = a.pl_grid().unwrap();
    for (side, k) in [(Side::Monitor, 0), (Side::Info, 1), (Side::Focus, 2)] {
        a.lune_act(LHit::Side(side), false);
        still(&mut a, &mut c);
        let m = crate::views::lune::margins(&a.state);
        assert_eq!([m.1, m.2, m.0][k], 0.0, "{side:?}");
    }
    let wide = a.pl_grid().unwrap();
    assert!(wide.w > grid.w + 150.0 && wide.h > grid.h + 20.0, "{grid:?} {wide:?}");
    // The bar away gives its height, and a workflow's sign brings it back.
    click(&mut a, &mut c, &Action::Lune(LHit::CloseBar));
    assert!(a.pl_grid().unwrap().y < wide.y);
    click(&mut a, &mut c, &Action::Lune(LHit::Flow(Flow::Mix)));
    assert!(a.pl_grid().unwrap().y == wide.y && a.state.lune.flow == Flow::Mix);
    // Kept for the next start.
    let l = crate::lune::Lune::load();
    assert!(l.away == [true; 3] && !l.closed && l.flow == Flow::Mix);
    end(&dir);
}

/// The rows a version before 0.5.0 kept: SUMMING or EQ shown is CONSOLE shown.
#[test]
fn the_consoles_old_rows_are_read() {
    let (_a, _c, dir) = app("rows", 1200, 800);
    let read = |view: &str| {
        crate::settings_file::write("lune_view", view);
        crate::lune::Lune::load().rows.map(u8::from)
    };
    assert_eq!(read("3 0100000 0 0 0"), [0, 1, 1, 0, 0, 0, 1, 0, 0]);
    assert_eq!(read("3 101000011 0 1 2 0 1"), [1, 0, 0, 1, 0, 0, 1, 1, 1]);
    assert_eq!(read("3 101000011 0 1 2 0 1 0 0 000 0"), [1, 0, 1, 0, 0, 0, 0, 1, 1]);
    end(&dir);
}

/// The program opened in Lune is as when one comes to it: on the song, with its pointers.
#[test]
fn lune_opens_on_the_song() {
    let (_a, _c, dir) = app("opens", 1200, 800);
    let mut a = App::new(None);
    let s = &a.state;
    assert!(s.lune.on && s.song_mode() && s.piano.tool == crate::piano::Tool::Select && !a.unsaved());
    a.state.set_song_mode(false);
    a.empty_project();
    assert!(a.state.song_mode() && !a.unsaved());
    end(&dir);
}

/// The time rolls with no clip and past the last one, as in LUNA, but not past the end of a loop; Studio's song ends.
#[test]
fn the_time_rolls_on() {
    let (mut a, _c, dir) = app("rolls", 1200, 800);
    let on = || os_session::transport::run_on_flag().load(std::sync::atomic::Ordering::Relaxed);
    a.start_playback();
    assert!(on());
    a.record_tick();
    assert!(on());
    a.state.playlist.range = Some((0, 384));
    a.record_tick();
    assert!(!on(), "a loop");
    a.act(Action::Stop);
    a.state.playlist.range = None;
    a.empty_project();
    a.start_playback();
    assert!(a.state.session.transport.playing() && on());
    a.act(Action::Stop);
    a.set_interface(STUDIO);
    a.record_tick();
    a.state.set_song_mode(true);
    a.start_playback();
    assert!(!a.state.session.transport.playing() && !on());
    end(&dir);
}

/// COPY: a click takes an effect, the next ones put it where they are, in one undo step each.
#[test]
fn copy_puts_an_effect_elsewhere() {
    let (mut a, _c, dir) = app("copy", 1600, 900);
    a.state.session.plugins.effects = crate::plugins::builtin_effects();
    let name = a.state.session.plugins.effects[0].desc.name.clone();
    let (n, k) = (1, 0);
    let made = os_model::SlotPlugin { id: os_model::Id::NONE, name: name.clone(), state: vec![1, 2, 3] };
    a.state.session.project.get_mut().mixer.iter_mut().find(|m| m.index == n).unwrap().slots[0] = Some(made);
    a.lune_act(LHit::Modify(Modifier::Copy), false);
    a.lune_act(LHit::On(n, MHit::SlotName(k)), false);
    assert_eq!(a.state.lune.took, Some((n, k)));
    for to in [n + 1, n + 2] {
        a.lune_act(LHit::On(to, MHit::SlotName(4)), false);
        assert_eq!(mx::slot_name(&a.state.session, to, 4).as_deref(), Some(name.as_str()), "{:?}", a.state.message);
    }
    a.lune_act(LHit::Modify(Modifier::Copy), false);
    assert_eq!((a.state.lune.modifier, a.state.lune.took), (None, None));
    end(&dir);
}

/// LUNA's typing keyboard: A is a C, Z and X turn the octave, C and V the velocity.
#[test]
fn the_typing_keyboard_is_lunas() {
    use crate::keys::KeyCode;
    let (mut a, _c, dir) = app("typing", 1600, 900);
    a.toggle_typing();
    assert!(a.typing_on());
    let mut key = |a: &mut App, code: KeyCode| {
        a.typing_key(code, true, false, false);
        let k = a.state.piano.typed.last().map(|k| k.1);
        a.typing_key(code, false, false, false);
        k
    };
    let c5 = key(&mut a, KeyCode::KeyA).expect("a note");
    assert_eq!((c5, key(&mut a, KeyCode::KeyW), key(&mut a, KeyCode::KeyK)), (60, Some(61), Some(72)));
    key(&mut a, KeyCode::KeyX);
    assert_eq!((a.state.lune.octave, key(&mut a, KeyCode::KeyA)), (1, Some(72)));
    key(&mut a, KeyCode::KeyC);
    key(&mut a, KeyCode::KeyC);
    key(&mut a, KeyCode::KeyV);
    assert_eq!(a.state.lune.velocity, 70);
    end(&dir);
}

/// The menus of the caption row open under their titles, and the mouse goes from one to the next.
#[test]
fn the_menus_glide() {
    let (mut a, mut c, dir) = app("glide", 1600, 900);
    let title = |i: usize| Action::Lune(LHit::Menu(i));
    click(&mut a, &mut c, &title(1));
    let first = a.state.playlist.popup.as_ref().expect("a menu").items[0].label.to_string();
    let r = at(&a, &title(3));
    a.mouse_move(r.cx(), r.cy());
    let p = a.state.playlist.popup.as_ref().expect("the next one");
    assert!(p.x == r.x && p.items[0].label != first);
    still(&mut a, &mut c);
    a.mouse_down();
    a.mouse_up();
    assert!(a.state.playlist.popup.is_none(), "a click on its title closes it");
    end(&dir);
}

/// Consolidate, delete tracks, folders and the per-track heights, each one undo step.
#[test]
fn tracks_are_joined_deleted_and_foldered() {
    let (mut a, mut c, dir) = app("tracks", 1600, 900);
    let start = layout(&a);
    let (h, y) = (a.state.playlist.row_h, spot(&a, 0, 1, 0.0).1);
    // The foot of the first header: that track alone.
    let r = at(&a, &Action::Lune(LHit::Foot(0)));
    drag(&mut a, &mut c, (r.cx(), r.cy()), (r.cx(), r.cy() + 40.0));
    assert_eq!((a.state.playlist.row_h, spot(&a, 0, 1, 0.0).1), (h, y + 40.0));
    crate::lune_edit::go_to_track(&mut a, 0);
    crate::lune_tracks::run(&mut a, crate::lune_tracks::TCmd::Folder);
    assert_eq!(layout(&a), [(0, 1536, 1), (1536, 1536, 2)], "{:?}", a.state.message);
    assert_eq!(spot(&a, 0, 2, 0.0).1, y + 40.0 + h, "the height goes with its track");
    press(&mut a, "Ctrl+z");
    assert_eq!(layout(&a), start);
    crate::lune_edit::go_to_track(&mut a, 0);
    press(&mut a, "Ctrl+Shift+Del");
    assert_eq!(layout(&a), [(1536, 1536, 0)], "{:?}", a.state.message);
    press(&mut a, "Ctrl+z");
    assert_eq!(layout(&a), start);
    end(&dir);
}
