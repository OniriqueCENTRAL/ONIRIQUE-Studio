// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! FILE ▸ Export FL Studio project...: a copy of the project as an .flp FL Studio opens. The project keeps its own
//! file. What FL has no place for is left out of the copy, or put in FL's terms where there are some, and said.

use std::path::{Path, PathBuf};

use os_model::{LuneStrip, Project};

use crate::app::App;
use crate::dialog::{spans, Kind, Then};
use crate::plugins::{EDISON_FILE_NAME, TESLA, fl_from_recreation_state, FL_RECREATIONS, LINKED_EFFECTS};
use crate::project_plugins::{wrapped_channel, wrapped_slot};

pub const LABEL: &str = "Export FL Studio project...";
/// The effect slots a mixer track has in FL Studio.
const FL_SLOTS: usize = 10;

/// Asks where, in the project's folder, under a name no file there has: the .flp it came from is not the default.
pub fn dialog(app: &mut App) {
    use crate::filedlg::{FileDlg, Mode};
    let path = app.state.session.path.clone();
    let dir = path.as_deref().and_then(Path::parent);
    let stem = path.as_deref().and_then(Path::file_stem).map_or_else(|| "Untitled".to_string(), |s| s.to_string_lossy().into_owned());
    let free = |n: &String| !dir.is_some_and(|d| d.join(n).exists());
    let name = std::iter::once(format!("{stem}.flp")).chain((2..).map(|k| format!("{stem} ({k}).flp"))).find(free).expect("endless");
    let dlg = FileDlg::new(Mode::Save, "Export FL Studio project", "FL Studio project", Then::ExportFlp).filter("FL Studio project", &["flp"]).start(dir).name(&name);
    app.file_dialog(dlg);
}

pub fn export(app: &mut App, file: PathBuf) {
    let file = if crate::project_files::is_flp(&file) { file } else { PathBuf::from(format!("{}.flp", file.display())) };
    match write(app, &file) {
        None => app.state.message = Some("Export FL Studio project: wait for the project to load or the export to end".into()),
        Some(Err(e)) => app.state.message = Some(format!("Export FL Studio project failed: {e}")),
        Some(Ok(lost)) => {
            app.state.message = Some(format!("Exported {}", file.display()));
            if !lost.is_empty() {
                let name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                app.tell(Kind::Info, "Export FL Studio project", spans(&["", &name, &format!(" is written. FL Studio has no place for: {}.", lost.join("; "))]));
            }
        }
    }
    app.invalidate();
}

/// Writes the copy; what is not in it, for the user. None while a project loads or an export renders.
pub fn write(app: &mut App, file: &Path) -> Option<Result<Vec<String>, String>> {
    let mut lost = Vec::new();
    if os_session::clip_reverse::used(&app.state.session.project) {
        lost.push("the pitch, pan and reverse of single audio clips".to_string());
    }
    let out = app.save_copy_with(file.to_path_buf(), &mut |p| lost.extend(for_fl(p)))?;
    Some(out.map(|()| lost))
}

/// Puts `p`, about to be written, in FL's terms: frozen tracks play their own clips, the tracks' other versions go, the
/// effects FL has too are FL's. Returns what is lost.
fn for_fl(p: &mut Project) -> Vec<String> {
    let mut lost = Vec::new();
    if p.mixer.iter().any(|m| m.lune.tape != 0 || m.lune.sum != 0) {
        lost.push("Lune's tape and console".into());
    }
    crate::edit::versions::without(p);
    let ours = |n: &str| LINKED_EFFECTS.contains(&n);
    for m in &mut p.mixer {
        m.lune = LuneStrip::default();
        let place = if m.index == 0 { "master".into() } else { m.name.clone().unwrap_or_else(|| format!("Insert {}", m.index)) };
        for (k, slot) in m.slots.iter_mut().enumerate() {
            let Some(s) = slot else { continue };
            if let Some(r) = wrapped_slot(s).filter(|r| ours(&r.name)) {
                let fl = match FL_RECREATIONS.iter().find(|f| f.1 == r.name) {
                    Some(f) => fl_from_recreation_state(f.1, &r.state).map(|st| (f.0, st)),
                    None if r.name == TESLA => tesla::edison_from_plugin_state(&r.state).map(|st| (EDISON_FILE_NAME, st)),
                    None => None,
                };
                match fl {
                    Some((name, state)) => (s.name, s.state) = (name.into(), state),
                    None => lost.push(format!("{} ({place}, slot {})", r.name, k + 1)),
                }
            } else if let Some((r, st)) = wrapped_slot(s).and_then(|r| os_host::ara::State::parse(&r.state).map(|st| (r, st))) {
                lost.push(format!("what was edited through ARA in {} ({place}, slot {})", r.name, k + 1));
                s.state = os_flp::wrapper::encode(Some(&s.state), &os_model::PluginRef { state: st.plugin, ..r });
            } else if s.name == crate::container::CONTAINER {
                lost.push(format!("the container of {place}, slot {}", k + 1));
            }
            if k >= FL_SLOTS {
                lost.push(format!("slot {} of {place}", k + 1));
            }
        }
    }
    for ch in &p.channels {
        let name = ch.plugin.as_deref().unwrap_or_default();
        if name.starts_with("Braise ") || wrapped_channel(ch).is_some_and(|r| r.name.starts_with("Braise ")) {
            lost.push(format!("the instrument of {}", ch.name.as_deref().unwrap_or(name)));
        }
    }
    lost
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frozen track goes out with its own clips and none of its versions, a Braise effect as FL's.
    #[test]
    fn a_project_goes_out_in_fls_terms() {
        use os_model::{Clip, ClipSource, MixerTrack};
        let mut a = App::new(None);
        let ses = &mut a.state.session;
        let own = Clip::new(0, 384, 2, ClipSource::Pattern(1));
        crate::edit::playlist::arr_mut(ses).clips.push(own);
        crate::edit::versions::change(ses, 2, crate::edit::versions::Op::New, "Frozen 1: Version 1").unwrap();
        crate::edit::playlist::arr_mut(ses).clips.push(Clip::new(0, 768, 2, ClipSource::Pattern(2)));
        let mut p = Project::clone(&ses.project);
        let mut m = MixerTrack::new(1);
        (m.lune.tape, m.lune.frozen) = (1, LuneStrip::ALL);
        let effect = |name: &str| {
            let d = crate::plugins::builtin_effects().into_iter().find(|a| a.desc.name == name).unwrap().desc;
            let state = crate::plugins::recreation_state_from_fl(name, &[]).unwrap_or_default();
            os_model::SlotPlugin { id: os_model::Id::NONE, name: os_flp::wrapper::WRAPPER.into(), state: os_flp::wrapper::encode(None, &crate::project_plugins::plugin_ref(&d, state)) }
        };
        m.slots[0] = Some(effect("Braise Limiter"));
        m.slots[1] = Some(effect("Braise Stereo Shaper"));
        let tuner = |state| os_model::PluginRef { format: "vst3".into(), id: "0".repeat(32), name: "Tuner".into(), vendor: String::new(), path: "C:\\Tuner.vst3".into(), state };
        let ara = os_host::ara::State { archives: vec![os_host::ara::Archive { kind: "k".into(), bytes: vec![1] }], plugin: vec![7, 8] };
        m.slots[2] = Some(os_model::SlotPlugin { state: os_flp::wrapper::encode(None, &tuner(ara.to_bytes())), ..effect("Braise Limiter") });
        p.mixer = vec![MixerTrack::new(0), m];
        let lost = for_fl(&mut p);
        assert_eq!(p.arrangements.len(), 1);
        let clips = &p.arrangements[0].clips;
        assert_eq!((clips.len(), clips[0].source, clips[0].length, clips[0].track), (1, own.source, 384, 2));
        assert!(p.arrangements[0].tracks[2].versions == os_model::Versions::default());
        assert_eq!(p.mixer[1].slots[0].as_ref().unwrap().name, "Fruity Limiter");
        assert!(p.mixer[1].lune == LuneStrip::default());
        assert_eq!(wrapped_slot(p.mixer[1].slots[2].as_ref().unwrap()), Some(tuner(vec![7, 8])));
        assert_eq!(lost, ["Lune's tape and console", "Braise Stereo Shaper (Insert 1, slot 2)", "what was edited through ARA in Tuner (Insert 1, slot 3)"]);
    }

    /// The .flp files of the folder ONIRIQUE_PROJETS, opened, saved as .onir, opened again and exported: what FL would read is
    /// what it wrote.
    #[test]
    #[ignore = "real projects"]
    fn real_projects_come_back() {
        let dir = PathBuf::from(std::env::var("ONIRIQUE_PROJETS").expect("ONIRIQUE_PROJETS: a folder of .flp files"));
        let out = PathBuf::from(std::env::var("ONIRIQUE_SORTIE").expect("ONIRIQUE_SORTIE: where the copies go"));
        let read = |p: &Path| os_flp::project::load(&os_flp::FlpFile::parse(&std::fs::read(p).unwrap()).unwrap()).unwrap();
        for f in std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| crate::project_files::is_flp(p)) {
            let stem = f.file_stem().unwrap().to_string_lossy().into_owned();
            let (own, back) = (out.join(format!("{stem}.onir")), out.join(format!("{stem}.flp")));
            crate::equiv::open_app(&f).save_to(own.clone());
            let lost = write(&mut crate::equiv::open_app(&own), &back).unwrap().unwrap();
            let diff = crate::equiv::differences(&read(&f), &read(&back), false);
            println!("{stem}: {} differences; lost {lost:?}", diff.len());
            for d in diff.iter().take(60) {
                println!("  {}", d.chars().take(300).collect::<String>());
            }
        }
    }
}
