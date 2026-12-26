// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The interface Lune (`crate::lune`, `views::lune`): the switch on the Theme page and back, what its controls do to
//! the project, and that a partial repaint draws what a whole one does.

use crate::app::{Action, App, Win, THEME_DIR};
use crate::lune::{Flow, LHit, Modifier, Row, LUNE, STUDIO, TOOLS};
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
    let r = at(&a, &Action::Lune(LHit::Song));
    let range = crate::song_pos_ui::range(&a.state).expect("a song");
    click(&mut a, &mut c, &Action::Lune(LHit::Song));
    let off = a.state.session.song_pos as f32 - range as f32 / 2.0;
    assert!(off.abs() <= 1.5 * range as f32 / r.w, "{off} of {range}");

    a.lune_act(LHit::Row(Row::Eq), false);
    assert!(!a.state.lune.rows[Row::Eq as usize]);
    end(&dir);
}
