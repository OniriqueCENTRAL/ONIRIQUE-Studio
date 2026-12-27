// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Assembling a performance from the takes of a loop recording (`crate::loop_takes`): the takes lie on tracks grouped
//! under the first one's; over a stretch, one of them is heard and the others are muted. The pieces of a take that come
//! back together are one clip again, and each join has a short crossfade.

use os_model::{crossfade, Clip};

use crate::edit::playlist::{arr_mut, clip_rate, clips, slice, track_info};
use crate::session::Session;

/// A join's crossfade, ms.
const FADE_MS: f64 = 12.0;

/// The tracks of the takes track `t` is one of (first, last); none when it has no others.
pub fn group(s: &Session, t: u16) -> Option<(u16, u16)> {
    let mut lead = t;
    while lead > 0 && track_info(s, lead).is_some_and(|x| x.grouped) {
        lead -= 1;
    }
    let last = crate::loop_takes::group_end(s, lead);
    (last > lead).then_some((lead, last))
}

/// Where `p`'s sound is at tick `t`, ms; a reversed one has none here.
fn sound_at(s: &Session, p: &Clip, t: u32) -> Option<f64> {
    let (rate, reversed) = clip_rate(s, p);
    (!reversed).then(|| crate::edit::playlist::window(s, p).0 + rate * (f64::from(t) - f64::from(p.position)))
}

/// Whether `q` goes on where `p` stops playing the same sound, `p`'s end possibly a crossfade past `q`'s start.
fn follows(s: &Session, p: &Clip, q: &Clip, over: u32) -> bool {
    p.source == q.source
        && p.gain() == q.gain()
        && p.props == q.props
        && p.position < q.position
        && (q.position..=q.position + over).contains(&p.end())
        && sound_at(s, p, q.position).zip(sound_at(s, q, q.position)).is_some_and(|(a, b)| (a - b).abs() < 1.0)
}

/// Over ticks `t0..t1`, the take on track `take` is heard and the others of its group are muted. False when the track
/// has no takes, or nothing there to hear.
pub fn choose(s: &mut Session, take: u16, t0: u32, t1: u32) -> bool {
    let Some((first, last)) = group(s, take) else { return false };
    let audio = |s: &Session, c: &Clip| crossfade::is_audio(&s.project.channels, c) && (first..=last).contains(&c.track);
    if !clips(s).iter().any(|c| c.track == take && audio(s, c) && c.position < t1 && c.end() > t0) {
        return false;
    }
    let tick_ms = 60_000.0 / (s.project.tick_tempo(s.tempo().max(1.0)) * f64::from(s.project.ppq.max(1)));
    let over = (FADE_MS / tick_ms).round().max(1.0) as u32;
    // The joins made before come undone: each piece ends where the next starts.
    for t in first..=last {
        for (i, j) in joins(s, t, over) {
            let q = clips(s)[j].position;
            let (rate, _) = clip_rate(s, &clips(s)[i]);
            let all = &mut arr_mut(s).clips;
            let past = all[i].end() - q;
            all[i].length -= past;
            if let Some(w) = &mut all[i].window {
                w.1 -= rate * f64::from(past);
            }
            all[i].set_fade_out(None);
            all[j].set_fade_in(None);
        }
    }
    for t in [t0, t1] {
        slice(s, t, first, last);
    }
    for i in 0..clips(s).len() {
        let c = clips(s)[i];
        if audio(s, &c) && c.position >= t0 && c.end() <= t1 {
            arr_mut(s).clips[i].muted = c.track != take;
        }
    }
    for t in first..=last {
        // One after the other, the same sound, both heard or both muted: one clip.
        while let Some((i, j)) = joins(s, t, 0).into_iter().find(|&(i, j)| clips(s)[i].muted == clips(s)[j].muted) {
            let (p, q) = (clips(s)[i], clips(s)[j]);
            let (a, b) = (crate::edit::playlist::window(s, &p).0, crate::edit::playlist::window(s, &q).1);
            let all = &mut arr_mut(s).clips;
            all[i].length = q.end() - p.position;
            all[i].window = Some((a, b));
            all[i].set_fade_out(q.fade_out());
            all.remove(j);
        }
        for (i, j) in joins(s, t, 0) {
            let q = clips(s)[j];
            let (rate, _) = clip_rate(s, &clips(s)[i]);
            let all = &mut arr_mut(s).clips;
            let over = over.min(q.length);
            let fade = Some(((f64::from(over) * tick_ms) as f32, 0.0));
            if q.muted {
                // The take goes on under the next one's start.
                all[i].length += over;
                if let Some(w) = &mut all[i].window {
                    w.1 += rate * f64::from(over);
                }
                all[i].set_fade_out(fade);
            } else {
                all[j].set_fade_in(fade);
            }
        }
    }
    s.dirty = true;
    true
}

/// Track `t`'s clips that go on from one another (indices).
fn joins(s: &Session, t: u16, over: u32) -> Vec<(usize, usize)> {
    let mut on: Vec<usize> = (0..clips(s).len()).filter(|&i| clips(s)[i].track == t && crossfade::is_audio(&s.project.channels, &clips(s)[i])).collect();
    on.sort_by_key(|&i| clips(s)[i].position);
    on.windows(2).map(|w| (w[0], w[1])).filter(|&(i, j)| follows(s, &clips(s)[i], &clips(s)[j], over)).collect()
}
