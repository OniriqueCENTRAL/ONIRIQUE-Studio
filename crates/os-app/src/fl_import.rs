// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Settings > Import: what the user had in FL Studio, brought into the program. FL's own files and settings are only
//! read. The newest FL in the registry says where its user data is, its extra search folders and its recent projects;
//! taken from them: the templates, the mixer track presets (as mixer track states), the themes, the browser's folders,
//! the recent projects and the project a new project starts from. A second import adds what is new and changes nothing
//! else.

use std::path::{Path, PathBuf};

use crate::app::App;

/// The page's button.
pub const IMPORT: &str = "Import from FL Studio";
/// The Templates category the user's own templates go to; FL's installed ones keep their categories.
const MINE: &str = "FL Studio";

/// What was found in FL Studio.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// "FL Studio 26": the settings read, and its user data folder.
    pub version: String,
    pub data: PathBuf,
    /// Category, name, file.
    pub templates: Vec<(String, String, PathBuf)>,
    pub mixer: Vec<PathBuf>,
    pub themes: Vec<PathBuf>,
    /// Folder and the name given to it ("" when none).
    pub folders: Vec<(PathBuf, String)>,
    /// Folders on a drive that is not there now.
    pub away: usize,
    pub recent: Vec<PathBuf>,
    /// The template FL starts with.
    pub start: Option<PathBuf>,
}

/// A value of FL's settings (`HKEY_CURRENT_USER\Software\Image-Line\...`).
#[cfg(windows)]
fn value(key: &str, name: &str) -> Option<String> {
    crate::file_assoc::user_value(&format!(r"Software\Image-Line\{key}"), name).filter(|v| !v.is_empty())
}
#[cfg(not(windows))]
fn value(_key: &str, _name: &str) -> Option<String> {
    None
}

/// The values "0", "1"... of a key.
fn numbered(key: &str) -> Vec<String> {
    (0..200).map_while(|n| value(key, &n.to_string())).collect()
}

/// Every file below `dir` with extension `ext`, to `depth` folders down, by path.
fn files(dir: &Path, ext: &str, depth: usize) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if p.is_dir() {
            // A template's own Backup folder holds older saves of it.
            if depth > 0 && !p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Backup")) {
                v.extend(files(&p, ext, depth - 1));
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
            v.push(p);
        }
    }
    v.sort();
    v
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// An extra search folder as FL keeps it: `"E:\Drums\",Name`, the quotes and the name optional.
fn folder(text: &str) -> Option<(PathBuf, String)> {
    let (path, name) = match text.strip_prefix('"').and_then(|t| t.split_once('"')) {
        Some((p, rest)) => (p, rest.trim_start_matches(',')),
        None => text.rsplit_once(',').unwrap_or((text, "")),
    };
    let path = path.trim().trim_end_matches(['\\', '/']);
    let path = if path.ends_with(':') { format!("{path}\\") } else { path.to_string() };
    (!path.is_empty()).then(|| (PathBuf::from(path), name.trim().trim_matches('"').to_string()))
}

/// FL Studio's plugin database: what its own search for plugins found (`plugin_db::add_known_to_fl`).
pub fn plugin_database() -> Option<PathBuf> {
    value(r"Shared\Paths", "Shared data").map(|d| PathBuf::from(d).join(r"FL Studio\Presets\Plugin database\Installed")).filter(|d| d.is_dir())
}

/// FL Studio's folder in the user's documents: where its projects and recordings are, `%FLStudioUserData%` in a project.
pub fn user_folder() -> Option<PathBuf> {
    let set = value(r"Shared\Paths", "Shared data").map(PathBuf::from);
    let usual = || std::env::var_os("USERPROFILE").map(|d| PathBuf::from(d).join(r"Documents\Image-Line"));
    set.or_else(usual).map(|d| d.join("FL Studio")).filter(|d| d.is_dir())
}

/// FL's three snap settings, from the newest FL used here: the global one by its place in the menu, the editors' by FL's
/// own numbers (its `midi.py`: -2 Main, 0 Line, 1 Cell, 3 (none) to 14 Bar, 16 Events, 17 Markers).
pub fn snaps() -> Option<crate::snap::Saved> {
    use crate::{playlist::Snap, snap::EditorSnap};
    let of = |v: u32, name: &str| value(&format!(r"FL Studio {v}\{name}"), "Snap").and_then(|t| t.parse::<i32>().ok());
    let v = (20..60).rev().find(|&v| of(v, "General").is_some())?;
    let editor = |name: &str| match of(v, name) {
        Some(16) => EditorSnap::Events,
        Some(17) => EditorSnap::Markers,
        Some(n @ (0 | 1)) => EditorSnap::Grid(Snap::MENU[n as usize]),
        Some(n @ 3..=14) => EditorSnap::Grid(Snap::MENU[n as usize - 1]),
        _ => EditorSnap::Main,
    };
    let mut out = crate::snap::Saved { piano: editor(r"Windows\PRForm"), playlist: editor(r"Windows\PLForm"), ..Default::default() };
    if let Some(&sn) = of(v, "General").and_then(|n| Snap::MENU.get(usize::try_from(n).ok()?)) {
        out.global.set(sn);
    }
    Some(out)
}

/// FL Studio's folder of the user's own presets, else its factory ones.
pub fn presets() -> Option<PathBuf> {
    let path = |name: &str| value(r"Shared\Paths", name).map(PathBuf::from);
    let own = path("Shared data").map(|d| d.join(r"FL Studio\Presets\Mixer presets"));
    own.into_iter().chain(path("Install path").map(|d| d.join(r"Data\Patches"))).find(|d| d.is_dir())
}

/// Reads what FL Studio holds; `None` when it was never used here.
pub fn look() -> Option<Found> {
    let version = (20..60).rev().map(|n| format!("FL Studio {n}")).find(|v| value(&format!(r"{v}\MRU"), "0").is_some() || value(&format!(r"{v}\Search paths"), "0").is_some())?;
    let install = PathBuf::from(value(r"Shared\Paths", "Install path").unwrap_or_default());
    let data = PathBuf::from(value(r"Shared\Paths", "Shared data").unwrap_or_default()).join("FL Studio");
    let mut f = Found { version: version.clone(), data: data.clone(), ..Found::default() };
    f.templates.extend(files(&data.join(r"Projects\Templates"), "flp", 2).into_iter().map(|p| (MINE.to_string(), stem(&p), p)));
    let factory = install.join(r"Data\Templates");
    f.templates.extend(files(&factory, "flp", 3).into_iter().filter_map(|p| {
        let category = p.strip_prefix(&factory).ok()?.components().next()?.as_os_str().to_string_lossy().into_owned();
        Some((category, stem(&p), p))
    }));
    f.mixer = files(&data.join(r"Presets\Mixer presets"), "fst", 4);
    f.themes = files(&data.join(r"Settings\Themes"), "flstheme", 3);
    if data.is_dir() {
        f.folders.push((data, "FL Studio".into()));
    }
    for d in numbered(&format!(r"{version}\Search paths")).iter().filter_map(|t| folder(t)) {
        if d.0.is_dir() { f.folders.push(d) } else { f.away += 1 }
    }
    f.recent = numbered(&format!(r"{version}\MRU")).into_iter().map(PathBuf::from).filter(|p| p.is_file()).collect();
    f.start = value(&format!(r"{version}\General"), "Template").map(|t| PathBuf::from(t.replace("%FLStudioFactoryData%", &install.to_string_lossy()).replace("%FLStudioUserData%", &f.data.to_string_lossy())));
    Some(f)
}

impl App {
    /// The page's button: brings in what `look` finds, and says what is new.
    pub fn fl_import(&mut self) {
        let Some(f) = look() else {
            self.state.message = Some("FL Studio was not found on this computer".into());
            return;
        };
        let mut said = Vec::new();
        let mut errors = 0;
        let mut say = |n: usize, what: &str| {
            if n > 0 {
                said.push(format!("{n} {what}{}", if n == 1 { "" } else { "s" }));
            }
        };

        let mut new = 0;
        for (category, name, from) in &f.templates {
            let Some(root) = crate::templates::root() else { break };
            let dir = root.join(category).join(name);
            if crate::templates::file_in(&root, category, name).is_file() {
                continue;
            }
            // Its samples are named by their full paths: the project alone is enough.
            match std::fs::create_dir_all(&dir).and_then(|()| std::fs::copy(from, dir.join(format!("{name}.flp")))) {
                Ok(_) => new += 1,
                Err(_) => errors += 1,
            }
        }
        say(new, "template");
        if crate::templates::name() == crate::templates::EMPTY
            && let Some((category, name, _)) = f.start.as_ref().and_then(|s| f.templates.iter().find(|t| t.2 == *s))
        {
            self.set_template(&format!("{category}/{name}"));
        }

        let mut new = 0;
        let had: Vec<String> = crate::mixer_state::list().into_iter().map(|(n, _)| n.to_lowercase()).collect();
        for p in f.mixer.iter().filter(|p| !had.contains(&stem(p).to_lowercase())) {
            let track = std::fs::read(p).ok().and_then(|b| os_flp::project::mixer_preset(&b));
            match track.map(|t| crate::mixer_state::save(&crate::mixer_state::TrackState::of(&t), &stem(p))) {
                Some(Ok(_)) => new += 1,
                _ => errors += 1,
            }
        }
        say(new, "mixer preset");

        let mut new = 0;
        if let Some(dir) = crate::theme_library::user_dir(false).filter(|d| std::fs::create_dir_all(d).is_ok()) {
            for p in &f.themes {
                // The theme in use, as FL keeps it.
                let name = if stem(p) == "__current" { "FL Studio".to_string() } else { stem(p) };
                let to = dir.join(format!("{name}.flstheme"));
                if to.exists() {
                    continue;
                }
                let text = std::fs::read(p).map(|b| crate::wallpaper::absolute_names(&String::from_utf8_lossy(&b), p.parent().unwrap_or(p)));
                match text.and_then(|t| std::fs::write(&to, t)) {
                    Ok(()) => new += 1,
                    Err(_) => errors += 1,
                }
            }
            self.theme_list();
        }
        say(new, "theme");

        let s = &mut self.state;
        let mut new = 0;
        for (path, name) in f.folders {
            if s.browser_folders.contains(&path) {
                continue;
            }
            if !name.is_empty() {
                s.browser_names.insert(path.clone(), name);
            }
            s.browser_folders.push(path);
            new += 1;
        }
        if new > 0 {
            crate::browser::save_folders(s);
        }
        say(new, "browser folder");

        let mut recent = crate::recent::list();
        let had = recent.len();
        for p in f.recent {
            if recent.len() < crate::recent::KEEP && !recent.contains(&p) {
                recent.push(p);
            }
        }
        if recent.len() > had {
            crate::recent::restore(&recent);
        }
        say(recent.len() - had, "recent project");

        if let Some(snaps) = snaps().filter(|_| !self.state.lune.on) {
            let new = crate::snap::apply(&mut self.state, snaps);
            crate::snap::save(&self.state);
            say(new, "snap setting");
        }

        let mut text = if said.is_empty() { format!("Everything from {} is here already", f.version) } else { format!("Imported from {}: {}", f.version, said.join(", ")) };
        if errors > 0 {
            text += &format!(" ({errors} could not be read)");
        }
        self.state.message = Some(text.clone());
        self.state.settings.fl_import = Some(text);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_search_folder_as_fl_keeps_it() {
        assert_eq!(folder("\"E:\\DRUM, KIT\\\","), Some((r"E:\DRUM, KIT".into(), String::new())));
        assert_eq!(folder("\"C:\\a\\\",\"Kits\""), Some((r"C:\a".into(), "Kits".into())));
        assert_eq!(folder(r"D:\Téléchargements\,"), Some((r"D:\Téléchargements".into(), String::new())));
        assert_eq!(folder("\"E:\\\","), Some((r"E:\".into(), String::new())));
        assert_eq!(folder(""), None);
    }

    /// Everything comes over once; a second import adds nothing.
    #[test]
    fn it_brings_what_fl_had() {
        let root = std::env::temp_dir().join(format!("onirique-fl-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |p: &str, b: &[u8]| {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        };
        write(r"Docs\FL Studio\Projects\Templates\REC\REC.flp", b"flp");
        write(r"Docs\FL Studio\Projects\Templates\REC\Backup\REC (old).flp", b"flp");
        write(r"Docs\FL Studio\Settings\Themes\Night\night.flstheme", b"Hue=0\r\nBackPicFilename=bg.png\r\n");
        write(r"FL\Data\Templates\Minimal\Basic\Basic.flp", b"flp");
        write(r"Songs\one.flp", b"flp");
        std::fs::create_dir_all(root.join("Kits")).unwrap();
        let text = |p: &str| root.join(p).to_string_lossy().into_owned();
        let put = |key: &str, name: &str, data: &str| crate::file_assoc::put_user_value(&format!(r"Software\Image-Line\{key}"), name, data);
        put(r"Shared\Paths", "Install path", &text("FL"));
        put(r"Shared\Paths", "Shared data", &text("Docs"));
        put(r"FL Studio 26\MRU", "0", &text(r"Songs\one.flp"));
        put(r"FL Studio 26\MRU", "1", &text(r"Songs\gone.flp"));
        put(r"FL Studio 26\Search paths", "0", &format!("\"{}\\\",Kits!", text("Kits")));
        put(r"FL Studio 26\Search paths", "1", &format!("\"{}\\\",", text("Unplugged")));
        put(r"FL Studio 26\General", "Template", r"%FLStudioFactoryData%\Data\Templates\Minimal\Basic\Basic.flp");

        crate::templates::TEST_DIR.with(|d| *d.borrow_mut() = Some(root.join("Ours")));
        crate::user_dir::THEME_DIR.with(|d| *d.borrow_mut() = Some(root.join("User")));
        let found = look().unwrap();
        assert_eq!((found.templates.len(), found.themes.len(), found.folders.len(), found.away, found.recent.len()), (2, 1, 2, 1, 1));
        let mut a = App::new(None);
        // The page finds it when its tab is clicked, not only when the window opens on it.
        a.open_settings(crate::views::settings::MIDI);
        a.settings_act(crate::views::settings::SAct::Tab(crate::views::settings::IMPORT));
        assert!(a.state.settings.fl_found.is_some());
        a.fl_import();
        assert_eq!(a.state.message.as_deref(), Some("Imported from FL Studio 26: 2 templates, 1 theme, 2 browser folders, 1 recent project"));
        assert_eq!(crate::templates::name(), "Basic", "what FL starts with");
        assert!(root.join(r"Ours\FL Studio\REC\REC.flp").is_file());
        assert_eq!(a.state.browser_names.get(&root.join("Kits")).map(String::as_str), Some("Kits!"));
        let theme = std::fs::read_to_string(root.join(r"User\themes\night.flstheme")).unwrap();
        assert!(theme.contains(&text(r"Docs\FL Studio\Settings\Themes\Night\bg.png")), "{theme}");
        a.fl_import();
        assert_eq!(a.state.message.as_deref(), Some("Everything from FL Studio 26 is here already"));
        // The magnet's settings, as this FL has them: Main (none), the playlist's Bar, the piano roll's Main.
        put(r"FL Studio 26\General", "Snap", "2");
        put(r"FL Studio 26\Windows\PLForm", "Snap", "14");
        put(r"FL Studio 26\Windows\PRForm", "Snap", "-2");
        a.fl_import();
        assert_eq!(a.state.message.as_deref(), Some("Imported from FL Studio 26: 2 snap settings"));
        use crate::{playlist::Snap, snap::EditorSnap};
        assert_eq!((a.state.global_snap.now, a.state.playlist.snap, a.state.piano.snap), (Snap::None, EditorSnap::Grid(Snap::Bar), EditorSnap::Main));
        let _ = std::fs::remove_dir_all(&root);
    }
}
