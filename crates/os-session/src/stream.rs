// Copyright (C) 2026 ItsAlphaNeon
// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Settings > Stream: ONIRIQUE STREAM on the whole program. One instance of the installed plugin hears what goes to the
//! sound card (playback, live notes, previews: `device`'s mix) and sends it on to the device chosen in its window; the
//! sound card's own sound is never changed. It belongs to the program, not to a project: it is not in the master's
//! slots, no project saves it, opening one leaves it alone, and its settings are kept with the program's.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use os_engine::SharedEffect;

use crate::plugins::Hosted;
use crate::prefs;
use crate::session::Session;

/// The plugin's name, as the plugin manager lists it.
pub const NAME: &str = "ONIRIQUE STREAM";
/// Its key in `Plugins::hosted`: past every container member's.
pub const KEY: usize = usize::MAX;
/// The settings file's key for its state (hexadecimal).
const STATE: &str = "stream_state";
/// Frames handed to it at once at most.
const BLOCK: usize = 512;

static FX: Mutex<Option<SharedEffect>> = Mutex::new(None);
static RATE: AtomicU32 = AtomicU32::new(48000);

/// The copy of the sound it works on, made before the device starts (nothing is allocated in the callback).
pub struct Copy([[f32; BLOCK]; 2]);

impl Default for Copy {
    fn default() -> Copy {
        Copy([[0.0; BLOCK]; 2])
    }
}

/// The device's callback: the first output pair of `sum` (interleaved, `width` channels) handed to the plugin, on a
/// copy. Never waits: a block that comes while the plugin is busy elsewhere is not sent.
pub fn push(copy: &mut Copy, sum: &[f32], width: usize) {
    let Ok(fx) = FX.try_lock() else { return };
    let Some(Ok(mut fx)) = fx.as_ref().map(|f| f.try_lock()) else { return };
    let [l, r] = &mut copy.0;
    for part in sum.chunks(width * BLOCK) {
        let n = part.len() / width;
        for (i, f) in part.chunks_exact(width).enumerate() {
            (l[i], r[i]) = (f[0], f[1]);
        }
        fx.process_fx(RATE.load(Ordering::Relaxed), &mut l[..n], &mut r[..n]);
    }
}

/// Hands the plugin to the callback, or takes it back (it is destroyed by its owner, never by the audio thread).
pub fn set(fx: Option<SharedEffect>) {
    let old = std::mem::replace(&mut *FX.lock().unwrap_or_else(|e| e.into_inner()), fx);
    drop(old);
}

/// Whether it hears the program now.
pub fn active(ses: &Session) -> bool {
    ses.plugins.hosted.get(&KEY).is_some_and(|h| !h.stopped())
}

/// Whether the plugin is installed (found by the plugin scan).
pub fn installed(ses: &Session) -> bool {
    ses.plugins.effect_index(NAME).is_some()
}

/// The UI tick: hosts the plugin while Settings > Stream is on, takes it out when it is not, and keeps its settings as
/// its window changes them. Returns what the status bar says.
pub fn tick(ses: &mut Session) -> Option<String> {
    let on = ses.settings.check(&prefs::STREAM);
    let hosted = ses.plugins.hosted.contains_key(&KEY);
    RATE.store(ses.plugins.rate(), Ordering::Relaxed);
    if hosted && (!on || ses.plugins.editors_open.contains(&KEY)) {
        keep_state(ses);
    }
    if hosted && !on {
        set(None);
        ses.plugins.drop_key(KEY);
    } else if on && !hosted {
        // Not found yet: the scan lists it later, or it is not installed (the settings page says so).
        let index = ses.plugins.effect_index(NAME)?;
        let state = ses.settings.text(STATE).and_then(|t| from_hex(&t));
        match ses.plugins.instantiate_effect(index, state.as_deref()) {
            Ok((plugin, _)) => {
                set(Some(plugin.clone()));
                RATE.store(ses.plugins.rate(), Ordering::Relaxed);
                ses.plugins.hosted.insert(KEY, Hosted::new(plugin));
            }
            Err(e) => {
                ses.settings.set_check(&prefs::STREAM, false);
                return Some(format!("{NAME}: {e}"));
            }
        }
    }
    None
}

/// Keeps the plugin's settings when they changed.
fn keep_state(ses: &Session) {
    let Some(state) = ses.plugins.state(KEY) else { return };
    let text = state.iter().map(|b| format!("{b:02x}")).collect::<String>();
    if ses.settings.text(STATE).as_deref() != Some(&text) {
        ses.settings.set_text(STATE, &text);
    }
}

fn from_hex(t: &str) -> Option<Vec<u8>> {
    t.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    struct Heard(Vec<(u32, f32, f32)>);
    impl os_engine::HostedEffect for Heard {
        fn process_fx(&mut self, rate: u32, l: &mut [f32], r: &mut [f32]) {
            self.0.extend(l.iter().zip(r.iter()).map(|(l, r)| (rate, *l, *r)));
            l.fill(9.0);
        }
    }

    /// The first pair of every frame reaches the plugin, whatever the block's length; the sound itself stays as it is.
    #[test]
    fn it_hears_the_sound_card_and_changes_nothing() {
        let heard = Arc::new(Mutex::new(Heard(Vec::new())));
        set(Some(heard.clone()));
        let sum: Vec<f32> = (0..4 * 1300).map(|i| i as f32).collect();
        let before = sum.clone();
        push(&mut Copy::default(), &sum, 4);
        set(None);
        push(&mut Copy::default(), &sum, 4);
        assert_eq!(sum, before);
        let got = std::mem::take(&mut heard.lock().unwrap().0);
        assert!(got.len() >= 1300, "other tests' devices may play too");
        let ours = |i: usize| (got[0].0, (4 * i) as f32, (4 * i + 1) as f32);
        assert!((0..1300).all(|i| got.contains(&ours(i))));
        assert_eq!(Arc::strong_count(&heard), 1, "given back");
    }

    #[test]
    fn its_state_as_text() {
        assert_eq!(from_hex("00ff7a"), Some(vec![0, 255, 0x7a]));
        assert_eq!(from_hex("zz"), None);
    }
}
