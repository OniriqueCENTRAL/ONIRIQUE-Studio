// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! FL Studio's presets (`.fst`): of a mixer track with its effects, of a plugin, of a channel. Each is read as the same
//! part of an .flp is, so what opens in a project opens here.

use std::path::Path;

use os_flp::{project, wrapper};
use os_model::{Channel, ChannelKind, Id, MixerTrack, SlotPlugin};

pub const EXT: &str = "fst";

pub enum Fst {
    Track(Box<MixerTrack>),
    Effect(SlotPlugin),
    Channel(Box<Channel>),
}

pub fn is_fst(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

pub fn read(path: &Path) -> Result<Fst, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if let Some(m) = project::mixer_preset(&bytes) {
        return Ok(Fst::Track(Box::new(m)));
    }
    if let Some((name, state, instrument)) = project::plugin_preset(&bytes) {
        if !instrument {
            return Ok(Fst::Effect(SlotPlugin { id: Id::NONE, name, state }));
        }
        let mut p = os_model::Project::default();
        crate::projects::add_plugin_channel(&mut p, &name);
        let mut ch = p.channels.remove(0);
        (ch.kind, ch.plugin, ch.plugin_state) = (ChannelKind::Plugin, Some(name), Some(state));
        ch.name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        return Ok(Fst::Channel(Box::new(ch)));
    }
    let file = os_flp::FlpFile::parse(&bytes).map_err(|e| e.to_string())?;
    let p = project::load(&file).map_err(|e| e.to_string())?;
    p.channels.into_iter().next().map(|c| Fst::Channel(Box::new(c))).ok_or_else(|| "ONIRIQUE Studio does not read this kind of preset".into())
}

/// The state a plugin preset holds, for the plugin `d` already open.
pub fn state_for(path: &Path, d: &os_host::Descriptor) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let (name, state, _) = project::plugin_preset(&bytes).ok_or("this is not a plugin's preset: drop it on a mixer track")?;
    let other = || format!("this preset is not for {}", d.name);
    if name == wrapper::WRAPPER {
        let r = wrapper::decode(&state).ok_or("this preset can't be read")?;
        let uid = format!("{}:{}", r.format.to_ascii_lowercase(), r.id);
        return if crate::plugins::same_uid(&crate::plugins::canonical_uid(&uid), &d.uid()) { Ok(r.state) } else { Err(other()) };
    }
    if d.uid() == format!("native:{name}") {
        return Ok(state);
    }
    crate::container::recreated(&name, &state).filter(|r| r.0 == d.name).and_then(|r| r.1).ok_or_else(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every preset of an FL Studio folder (ONIRIQUE_FST) is one of the three kinds.
    #[test]
    #[ignore = "an FL Studio folder"]
    fn fls_presets_are_read() {
        let mut dirs = vec![std::path::PathBuf::from(std::env::var("ONIRIQUE_FST").expect("ONIRIQUE_FST: a folder of .fst files"))];
        let (mut n, mut bad) = ([0; 3], Vec::new());
        while let Some(d) = dirs.pop() {
            for p in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
                if p.is_dir() {
                    dirs.push(p);
                } else if is_fst(&p) {
                    match read(&p) {
                        Ok(Fst::Track(m)) => {
                            n[0] += 1;
                            println!("{}: {:?}", p.display(), m.slots.iter().flatten().map(|s| crate::project_plugins::wrapped_slot(s).map_or(s.name.clone(), |r| r.name)).collect::<Vec<_>>());
                        }
                        Ok(Fst::Effect(_)) => n[1] += 1,
                        Ok(Fst::Channel(c)) => {
                            n[2] += 1;
                            if c.plugin.is_none() && c.sample_path.is_none() {
                                bad.push(format!("{}: {:?}", p.display(), c.kind));
                            }
                        }
                        Err(e) => bad.push(format!("{}: {e}", p.display())),
                    }
                }
            }
        }
        println!("tracks, effects, channels: {n:?}; not read: {}", bad.len());
        bad.iter().take(20).for_each(|b| println!("  {b}"));
    }
}
