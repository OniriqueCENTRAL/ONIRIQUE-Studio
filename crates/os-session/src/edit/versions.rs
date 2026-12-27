// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The versions of a playlist track (`os_model::Versions`): one is on the track, the others wait as tracks of another
//! arrangement, [`STORE`]. What keeps every arrangement's clips in order (a channel deleted, a pattern moved) keeps
//! theirs too, and FL Studio opens them as an arrangement.

#![allow(deprecated)] // writes the project directly, inside a command

use super::playlist::{arr_mut, regroup_copies};
use os_model::{Clip, Id, Project};
use serde::{Deserialize, Serialize};

/// How the shown version of a frozen track is named: the render of its mixer track, which even an instrument track takes.
pub const FROZEN: &str = "Frozen ";

/// The arrangement that holds the versions not shown.
pub const STORE: &str = "Track versions";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// An empty version, shown.
    New,
    /// The shown version again, under the new name, shown.
    Copy,
    /// The version of that name is shown.
    Show,
    /// The shown version takes that name.
    Rename,
    /// The version of that name goes, with its clips; not the shown one.
    Delete,
}

/// `op` on the versions of track `t` (0-based) of the shown arrangement.
pub fn change(s: &mut crate::session::Session, t: u16, op: Op, name: &str) -> Result<(), String> {
    arr_mut(s);
    let name = name.trim();
    let p = s.project.get_mut();
    let here = p.arrangement_index();
    let number = p.arrangements[here].number;
    let mut v = p.arrangements[here].tracks[usize::from(t)].versions.clone();
    if v.now.is_empty() {
        v.now = "Version 1".into();
    }
    let place = v.kept.iter().position(|k| k.0 == name);
    if name.is_empty() {
        return Err("a version needs a name".into());
    }
    match op {
        Op::New | Op::Copy | Op::Rename if name == v.now || place.is_some() => return Err(format!("the track has a \"{name}\" already")),
        Op::Show if name == v.now => return Ok(()),
        Op::Delete if name == v.now => return Err("show another version first".into()),
        Op::Show | Op::Delete if place.is_none() => return Err(format!("the track has no version \"{name}\"")),
        _ => {}
    }
    if let (Op::Show | Op::Delete, Some((_, a, _))) = (op, place.map(|k| &v.kept[k])) {
        if *a == number || !p.arrangements.iter().any(|x| x.number == *a) {
            return Err(format!("\"{name}\" was in an arrangement that is gone"));
        }
    }
    let first = match (op, place) {
        (Op::New | Op::Copy, _) => {
            let (a, row) = free_row(p, number)?;
            let mut clips = take(p, number, t);
            let first = p.arrangements[here].clips.len();
            if op == Op::Copy {
                let copies = clips.iter().map(|c| Clip { id: Id::NONE, ..*c }).collect();
                put(p, number, t, copies);
            }
            clips.iter_mut().for_each(|c| c.set_id(0));
            put(p, a, row, clips);
            label(p, here, t, a, row, &v.now);
            v.kept.push((std::mem::replace(&mut v.now, name.into()), a, row));
            first
        }
        (Op::Show, Some(k)) => {
            let (_, a, row) = v.kept[k];
            let (out, back) = (take(p, number, t), take(p, a, row));
            let first = p.arrangements[here].clips.len();
            put(p, number, t, back);
            put(p, a, row, out);
            label(p, here, t, a, row, &v.now);
            v.kept[k].0 = std::mem::replace(&mut v.now, name.into());
            first
        }
        (Op::Delete, Some(k)) => {
            let (_, a, row) = v.kept.remove(k);
            take(p, a, row);
            usize::MAX
        }
        _ => {
            v.now = name.into();
            usize::MAX
        }
    };
    p.arrangements[here].tracks[usize::from(t)].versions = v;
    regroup_copies(s, first);
    s.control.settle(s.project.get_mut());
    s.touched.clips = true;
    s.touched.views.push(crate::session::View::ClipsCleared);
    s.dirty = true;
    Ok(())
}

/// `p` for a program that knows no versions: each frozen track plays its own clips again, the versions not shown go.
pub fn without(p: &mut Project) {
    for i in 0..p.arrangements.len() {
        let number = p.arrangements[i].number;
        for t in 0..p.arrangements[i].tracks.len() as u16 {
            let v = std::mem::take(&mut p.arrangements[i].tracks[usize::from(t)].versions);
            let own = v.now.strip_prefix(FROZEN).and_then(|n| n.split_once(": "));
            let Some(k) = own.and_then(|(_, own)| v.kept.iter().find(|k| k.0 == own)) else { continue };
            take(p, number, t);
            let back = take(p, k.1, k.2);
            put(p, number, t, back);
        }
    }
    p.arrangements.retain(|a| a.name.as_deref() != Some(STORE));
    if !p.arrangements.iter().any(|a| Some(a.number) == p.current_arrangement) {
        p.current_arrangement = p.arrangements.first().map(|a| a.number);
    }
}

/// The clips of track `t` of arrangement `number`, off it.
fn take(p: &mut Project, number: u16, t: u16) -> Vec<Clip> {
    let Some(a) = p.arrangements.iter_mut().find(|a| a.number == number) else { return Vec::new() };
    let (out, left) = std::mem::take(&mut a.clips).into_iter().partition(|c| c.track == t);
    a.clips = left;
    out
}

fn put(p: &mut Project, number: u16, t: u16, clips: Vec<Clip>) {
    let Some(a) = p.arrangements.iter_mut().find(|a| a.number == number) else { return };
    a.clips.extend(clips.into_iter().map(|mut c| {
        c.track = t;
        c.set_id(0);
        c
    }));
}

/// The store's track `row` says whose version it is, for whoever opens that arrangement.
fn label(p: &mut Project, here: usize, t: u16, number: u16, row: u16, version: &str) {
    let track = p.arrangements[here].tracks[usize::from(t)].name.clone().unwrap_or_else(|| format!("Track {}", t + 1));
    if let Some(r) = p.arrangements.iter_mut().find(|a| a.number == number).and_then(|a| a.tracks.get_mut(usize::from(row))) {
        r.name = Some(format!("{track}: {version}"));
    }
}

/// A track of the store no version is on and no clip lies on, as (arrangement, track). `shown`: the arrangement whose
/// track asks, which cannot be the store.
fn free_row(p: &mut Project, shown: u16) -> Result<(u16, u16), String> {
    let store = |p: &Project| p.arrangements.iter().position(|a| a.name.as_deref() == Some(STORE));
    let i = store(p).unwrap_or_else(|| {
        let number = p.arrangements.iter().map(|a| a.number + 1).max().unwrap_or(0);
        p.current_arrangement.get_or_insert(shown);
        p.arrangements.push(os_model::Arrangement { number, name: Some(STORE.into()), id: Id::NONE, ..os_flp::project::default_arrangement() });
        p.arrangements.len() - 1
    });
    let a = &p.arrangements[i];
    if a.number == shown {
        return Err("these are the other tracks' versions: go back to your arrangement first".into());
    }
    let mut taken: Vec<u16> = a.clips.iter().map(|c| c.track).collect();
    taken.extend(p.arrangements.iter().flat_map(|x| &x.tracks).flat_map(|t| &t.versions.kept).filter(|k| k.1 == a.number).map(|k| k.2));
    let row = (0..a.tracks.len() as u16).find(|r| !taken.contains(r)).ok_or("no room for one more version")?;
    Ok((a.number, row))
}
