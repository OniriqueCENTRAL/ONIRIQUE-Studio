// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The arranger's LEVELER button, over the track headers: a click, then the tracks (a click anywhere on one picks or
//! drops it), then the button again, and a panel shows how far it is. Every take on those tracks is levelled (`os_engine::leveler`), all the takes of a track
//! to one level; the levelled sound goes to new files beside the originals or in the project's Rendered folder, and the
//! clips play those: one undo step, the originals never written. A take that other tracks play too keeps its channel
//! for them.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use os_engine::leveler::{target, Part, Take};
use os_model::ClipSource;

use crate::app::{App, State};
use crate::control::command::{ClipIn, Command};
use crate::playlist::clips;

const NAME: &str = "Leveler";
/// How long the panel says what was done.
const SHOWN: std::time::Duration = std::time::Duration::from_secs(4);

/// One channel's take: where its sound is, what the tracks play of it, and what comes back.
#[derive(Debug, Clone)]
struct Job {
    /// Channel id, and whether clips elsewhere keep it.
    channel: u32,
    shared: bool,
    /// The clips to play the result (ids).
    clips: Vec<u32>,
    track: u16,
    path: PathBuf,
    /// Played parts in ms of the file, with their gain in dB.
    parts: Vec<(f64, f64, f64)>,
    dir: PathBuf,
    /// Its share of the work: the size of its file.
    size: u64,
}

/// The steps of a take: a hundred for its reading, the rest for its levelling.
const STEPS: u64 = 110;

/// A run under way (`App::leveling`).
pub struct Run {
    jobs: Vec<Job>,
    tracks: usize,
    done: mpsc::Receiver<Vec<Outcome>>,
    /// The work done, of every job's `size * STEPS`.
    at: Arc<AtomicU64>,
}

/// A job's file with its largest cut and boost, and the gain of every 10 ms; `None` when there was no voice in it.
type Outcome = Result<Option<(PathBuf, f64, f64, Vec<f32>)>, String>;

/// What the button says, and whether it is lit.
pub fn label(s: &State) -> (String, bool) {
    match &s.playlist.leveler {
        _ if s.playlist.leveling => ("Levelling...".into(), true),
        None => ("LEVELER".into(), false),
        Some(t) if t.is_empty() => ("Pick tracks".into(), true),
        Some(t) => (format!("Level {} track{}", t.len(), if t.len() == 1 { "" } else { "s" }), true),
    }
}

/// The takes on `tracks`, one job per channel (a channel on two of them goes with the first).
fn jobs(s: &State, tracks: &BTreeSet<u16>) -> Vec<Job> {
    let ses = &s.session;
    let shown = clips(ses);
    let mut out = Vec::new();
    for ch in ses.project.channels.iter().filter(|c| c.kind == os_model::ChannelKind::AudioClip) {
        let Some(path) = ch.sample_path.as_deref().filter(|p| !p.is_empty()) else { continue };
        let is_ours = |c: &&os_model::Clip| c.source == ClipSource::Channel(ch.index);
        let ours: Vec<_> = shown.iter().filter(is_ours).filter(|c| tracks.contains(&c.track)).collect();
        let Some(track) = ours.iter().map(|c| c.track).min() else { continue };
        let all: usize = ses.project.arrangements.iter().map(|a| a.clips.iter().filter(is_ours).count()).sum();
        let volume = os_engine::laws::channel_gain(ch.volume).max(1e-6);
        let parts = ours
            .iter()
            .filter(|c| !c.muted)
            .map(|c| {
                let (a, b) = crate::edit::playlist::window(ses, c);
                (a.min(b), a.max(b), 20.0 * (volume * f64::from(c.gain())).log10())
            })
            .collect();
        let path = PathBuf::from(crate::plugins::resolve_sample(&ses.settings, path));
        // A project not saved yet has no folder: beside the take, not in a temp folder that gets emptied.
        let dir = match ses.path {
            Some(_) => crate::playlist::render_dir(s),
            None => path.parent().map(PathBuf::from).unwrap_or_default(),
        };
        out.push(Job { channel: ch.id.0, shared: all > ours.len(), clips: ours.iter().map(|c| c.id.0).collect(), track, size: std::fs::metadata(&path).map_or(0, |m| m.len()), path, parts, dir });
    }
    out
}

/// The takes levelled, each track to its own level, off the window's thread; `at` moves as they are.
fn work(jobs: &[Job], at: &AtomicU64) -> Vec<Outcome> {
    let done = at;
    let read = |j: &Job| -> Result<(Take, Vec<Part>), String> {
        let s = os_engine::sample::load_shared(&j.path).map_err(|e| e.to_string())?;
        let at = |ms: f64| (ms.max(0.0) / 1000.0 * f64::from(s.rate)) as usize;
        let parts = j.parts.iter().map(|&(a, b, gain)| Part { from: at(a), to: at(b), gain }).collect();
        Ok((Take::read(&[&s.left, &s.right], s.rate, &|| { done.fetch_add(j.size, Ordering::Relaxed); }), parts))
    };
    let takes = spread(jobs, read);
    let mut aims = std::collections::BTreeMap::new();
    for j in jobs {
        aims.entry(j.track).or_insert_with(|| target(jobs.iter().zip(&takes).filter(|(o, _)| o.track == j.track).filter_map(|(_, t)| t.as_ref().ok()).map(|(t, p)| (t, &p[..]))));
    }
    // The file names are claimed one by one, before the threads write.
    let files: Vec<Result<PathBuf, String>> = jobs.iter().map(claim).collect();
    let work: Vec<_> = jobs.iter().zip(&takes).zip(&files).collect();
    spread(&work, |((j, take), file)| {
        let result = (|| {
            let ((take, parts), file) = (take.as_ref().map_err(String::clone)?, file.as_ref().map_err(String::clone)?);
            let Some(aim) = aims[&j.track] else { return Ok(None) };
            let s = os_engine::sample::load_shared(&j.path).map_err(|e| e.to_string())?;
            let Some(l) = take.level(&[&s.left, &s.right], parts, aim) else { return Ok(None) };
            let mut w = std::io::BufWriter::new(std::fs::File::create(file).map_err(|e| e.to_string())?);
            let sound: Vec<f32> = l.channels[0].iter().zip(&l.channels[1]).flat_map(|(l, r)| [*l, *r]).collect();
            os_engine::wav::write_f32_stereo(&mut w, s.rate, &sound).and_then(|()| std::io::Write::flush(&mut w)).map_err(|e| e.to_string())?;
            Ok(Some((file.clone(), l.cut, l.boost, l.gains)))
        })();
        // A take without voice, or one that failed, leaves no empty file.
        if let (Ok(None) | Err(_), Ok(file)) = (&result, file) {
            let _ = std::fs::remove_file(file);
        }
        done.fetch_add(j.size * (STEPS - 100), Ordering::Relaxed);
        result
    })
}

/// `f` over `v`, on a few threads.
fn spread<T: Sync, R: Send>(v: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 6);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..n.min(v.len()))
            .map(|_| s.spawn(|| std::iter::from_fn(|| { let i = next.fetch_add(1, Ordering::Relaxed); Some((i, f(v.get(i)?))) }).collect::<Vec<_>>()))
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// "<take> (leveling).wav" in the job's folder, created empty; a take levelled before keeps one mark.
fn claim(j: &Job) -> Result<PathBuf, String> {
    std::fs::create_dir_all(&j.dir).map_err(|e| e.to_string())?;
    let stem = j.path.file_stem().unwrap_or_default().to_string_lossy();
    let stem = stem.split(" (leveling").next().unwrap_or_default();
    for n in 1..10_000 {
        let path = j.dir.join(if n == 1 { format!("{stem} (leveling).wav") } else { format!("{stem} (leveling {n}).wav") });
        match std::fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!("{}: too many levelled files", j.dir.display()))
}

impl App {
    /// The LEVELER button: picks tracks, then levels the ones picked; a right click (or Esc) leaves it, and one more
    /// hides the curves.
    pub fn leveler_press(&mut self, right: bool) {
        if self.state.playlist.leveling {
            return;
        }
        self.leveled = None;
        let picked = self.state.playlist.leveler.take();
        self.state.message = match picked {
            // Out of it first, then the curves of the takes levelled.
            _ if right => {
                if picked.is_none() {
                    self.state.playlist.levelled.clear();
                }
                None
            }
            None => {
                self.state.playlist.leveler = Some(BTreeSet::new());
                Some("Leveler: click the tracks to level, then the button again (Esc leaves it)".into())
            }
            Some(t) if t.is_empty() => Some("Leveler: no track picked, nothing changed".into()),
            Some(t) => Some(self.leveler_start(&t)),
        };
        self.invalidate();
    }

    /// A track clicked while the tracks are picked; false when they are not.
    pub fn leveler_pick(&mut self, track: u16) -> bool {
        let Some(t) = &mut self.state.playlist.leveler else { return false };
        if !t.remove(&track) {
            t.insert(track);
        }
        self.invalidate();
        true
    }

    fn leveler_start(&mut self, tracks: &BTreeSet<u16>) -> String {
        crate::playlist::clip_ids(&mut self.state);
        let jobs = jobs(&self.state, tracks);
        if jobs.is_empty() {
            return "Leveler: no audio clip on those tracks".into();
        }
        let (tx, done) = mpsc::channel();
        let n = jobs.len();
        let at = Arc::new(AtomicU64::new(0));
        let (theirs, count) = (jobs.clone(), at.clone());
        std::thread::spawn(move || tx.send(work(&theirs, &count)));
        self.leveling = Some(Run { jobs, tracks: tracks.len(), done, at });
        self.state.playlist.leveling = true;
        format!("Leveler: levelling {n} take{}...", if n == 1 { "" } else { "s" })
    }

    /// The panel of a run: its title, what it says and how far it is; then for a moment what it did.
    pub fn leveler_panel(&self) -> Option<(&'static str, String, f32)> {
        if let Some((_, said)) = &self.leveled {
            return Some(("LEVELER", said.clone(), 1.0));
        }
        let run = self.leveling.as_ref()?;
        let all = run.jobs.iter().map(|j| j.size).sum::<u64>() * STEPS;
        let p = (run.at.load(Ordering::Relaxed) as f32 / all.max(1) as f32).min(1.0);
        let (n, plural) = (run.jobs.len(), if run.jobs.len() == 1 { "" } else { "s" });
        Some(("LEVELER", format!("Levelling {n} take{plural}   {:.0} %", p * 100.0), p))
    }

    /// Every tick: the panel moves, a run that is done goes on the clips.
    pub fn leveler_tick(&mut self) {
        if self.leveled.as_ref().is_some_and(|(at, _)| at.elapsed() > SHOWN) {
            self.leveled = None;
            self.invalidate();
        }
        let Some(run) = &self.leveling else { return };
        let done = match run.done.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return self.damage_rect(crate::loading_ui::panel_rect(self.state.screen).outset(4.0)),
            r => r.map_err(|_| "it stopped before the end"),
        };
        let run = self.leveling.take().expect("a run");
        self.state.playlist.leveling = false;
        let said = match done {
            Ok(results) => place(&mut self.state, run, results),
            Err(e) => format!("Leveler: {e}"),
        };
        self.leveled = Some((std::time::Instant::now(), said.trim_start_matches("Leveler: ").to_string()));
        self.state.message = Some(said);
        self.invalidate();
    }
}

/// The levelled files on the clips, one undo step.
fn place(s: &mut State, run: Run, results: Vec<Outcome>) -> String {
    let (mut made, mut quiet, mut error) = (Vec::new(), 0, None);
    let (mut cut, mut boost) = (0f64, 0f64);
    for (j, r) in run.jobs.into_iter().zip(results) {
        match r {
            // A channel deleted meanwhile keeps nothing.
            Ok(Some((file, c, b, gains))) if s.session.project.channels.iter().any(|c| c.id.0 == j.channel) => {
                (cut, boost) = (cut.min(c), boost.max(b));
                s.playlist.levelled.insert(file.to_string_lossy().into_owned(), gains.into());
                made.push((j, file));
            }
            Ok(_) => quiet += 1,
            Err(e) => error = Some(format!("{}: {e}", j.path.display())),
        }
    }
    if made.is_empty() {
        return format!("Leveler: {}", error.unwrap_or_else(|| "no voice on those tracks".into()));
    }
    let n = made.len();
    let first = made.iter().filter(|(j, _)| j.shared).map(|(j, _)| Command::CloneChannel { channel: j.channel, at_end: true }).collect();
    let then = move |s: &State, r: &[serde_json::Value]| -> Vec<Command> {
        let mut copies = r.iter().map(|v| v["channel"].as_u64().unwrap_or(0) as u32);
        let mut out = Vec::new();
        let mut moved = std::collections::BTreeMap::new();
        for (j, file) in &made {
            let id = if j.shared { copies.next().unwrap_or(j.channel) } else { j.channel };
            if j.shared {
                moved.extend(j.clips.iter().map(|c| (*c, id)));
            }
            let mut c = Command::set_channel(id);
            if let Command::SetChannel { sample_path, .. } = &mut c {
                *sample_path = Some(file.to_string_lossy().into_owned());
            }
            out.push(c);
        }
        if !moved.is_empty() {
            let p = &s.session.project;
            let list = clips(&s.session)
                .iter()
                .map(|x| {
                    let mut c = ClipIn::of(x, p);
                    if let Some(id) = moved.get(&x.id.0) {
                        (c.pattern, c.channel) = (None, Some(*id));
                    }
                    c
                })
                .collect();
            out.push(Command::SetClips { clips: list });
        }
        out
    };
    if let Err(e) = crate::control_ui::command_then(s, NAME, first, then) {
        return format!("Leveler: {e}");
    }
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut text = format!("Leveler: {} track{}, {n} take{} levelled ({cut:.1} to +{boost:.1} dB)", run.tracks, plural(run.tracks), plural(n));
    if quiet > 0 {
        text += &format!(", {quiet} without voice left as they were");
    }
    if let Some(e) = error {
        text += &format!(". {e}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Action;

    fn tone(amps: &[f64]) -> Vec<f32> {
        let mut v = Vec::new();
        for a in amps {
            for i in 0..8000 {
                let x = if i < 6000 { a * (std::f64::consts::TAU * 200.0 * f64::from(i) / 8000.0).sin() } else { 0.0 };
                v.extend([x as f32; 2]);
            }
        }
        v
    }

    fn wait(a: &mut App) -> String {
        for _ in 0..500 {
            a.leveler_tick();
            if a.leveling.is_none() {
                return a.state.message.clone().unwrap_or_default();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the leveler never ends");
    }

    /// Two tracks picked at the headers: their takes come to one level per track, in new files; a take a third track
    /// plays too keeps its sound there; one undo puts it all back.
    #[test]
    fn it_levels_the_tracks_picked() {
        let dir = std::env::temp_dir().join(format!("onirique-leveler-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, amps: &[f64]| {
            let p = dir.join(name);
            os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&p).unwrap(), 8000, &tone(amps)).unwrap();
            p.to_string_lossy().into_owned()
        };
        let mut a = App::new(None);
        a.state.playlist.leveler = None;
        let (lead, low, backs) = (write("Lead.wav", &[0.1, 0.05, 0.2, 0.1]), write("Low.wav", &[0.07, 0.07]), write("Backs.wav", &[0.2, 0.06, 0.2]));
        let add = |path: &str, track: u16, position: u32| Command::AddAudioClip { path: path.into(), track, position, mixer: None };
        crate::control_ui::command(&mut a.state, "Add", None, vec![add(&lead, 1, 0), add(&low, 1, 2000), add(&backs, 2, 0)]).unwrap();
        // The backs once more, on a track that is not levelled.
        crate::playlist::clip_ids(&mut a.state);
        let p = &a.state.session.project;
        let mut list: Vec<ClipIn> = clips(&a.state.session).iter().map(|c| ClipIn::of(c, p)).collect();
        let again = clips(&a.state.session).iter().find(|c| c.track == 1).map(|c| ClipIn { track: 5, id: None, ..ClipIn::of(c, p) }).unwrap();
        list.push(again);
        crate::control_ui::command(&mut a.state, "Add", None, vec![Command::SetClips { clips: list }]).unwrap();
        let before = a.state.session.project.clone();
        let paths = |a: &App, track: u16| -> Vec<String> {
            let p = &a.state.session.project;
            let on = clips(&a.state.session).iter().filter(|c| c.track == track);
            on.map(|c| p.channels.iter().find(|ch| ClipSource::Channel(ch.index) == c.source).unwrap().sample_path.clone().unwrap()).collect()
        };

        a.act(Action::PlLeveler);
        assert_eq!(label(&a.state).0, "Pick tracks");
        crate::playlist::press_header(&mut a, 0, false, (0.0, 0.0));
        crate::playlist::press_header(&mut a, 1, false, (0.0, 0.0));
        crate::playlist::press_header(&mut a, 7, false, (0.0, 0.0));
        crate::playlist::press_header(&mut a, 7, false, (0.0, 0.0));
        assert_eq!(label(&a.state).0, "Level 2 tracks");
        a.act(Action::PlLeveler);
        let said = wait(&mut a);
        assert!(said.starts_with("Leveler: 2 tracks, 3 takes levelled"), "{said}");
        assert!(paths(&a, 0).iter().chain(&paths(&a, 1)).all(|p| p.ends_with("(leveling).wav")), "{:?}", paths(&a, 0));
        assert_eq!(paths(&a, 4), vec![backs.clone()], "the clip elsewhere");

        // Every word of the first track, in both takes, within 1.2 dB.
        let mut levels = Vec::new();
        for p in paths(&a, 0) {
            let s = os_engine::sample::load(std::path::Path::new(&p)).unwrap();
            levels.extend(s.left.chunks(8000).map(|w| w[1000..5000].iter().fold(0f32, |m, x| m.max(x.abs()))).map(|p| 20.0 * p.log10()));
        }
        let spread = levels.iter().fold(f32::MIN, |a, b| a.max(*b)) - levels.iter().fold(f32::MAX, |a, b| a.min(*b));
        assert!(levels.len() == 6 && spread < 1.2, "{levels:?}");
        a.undo_key(false);
        assert_eq!(a.state.session.project.channels, before.channels);
        assert_eq!(paths(&a, 1), vec![backs]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The song as the app plays it, its hosted samplers included.
    fn played(a: &mut App, secs: usize) -> Vec<f32> {
        for _ in 0..200 {
            a.plugin_tick();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let ses = &mut a.state.session;
        ses.plugins.set_offline(true);
        let project = crate::rack::play_project_in(ses);
        let mut library = os_engine::sample::SampleLibrary::new(None);
        let mut e = os_engine::engine::Engine::with_instruments(&project, &mut library, 44100, os_engine::engine::PlayMode::Song, &ses.plugins.instruments());
        let mut v = Vec::new();
        while v.len() < 2 * 44100 * secs && !e.render_ticks(32, &mut v) {}
        v
    }

    fn level_of(v: impl Iterator<Item = f32>) -> f64 {
        10.0 * v.map(|x| f64::from(x) * f64::from(x)).sum::<f64>().max(1e-12).log10()
    }

    /// The tracks clicked anywhere, the panel that moves, and the levelled sound that is heard at once, then the first
    /// one again at the undo.
    #[test]
    fn what_plays_is_levelled() {
        let dir = std::env::temp_dir().join(format!("onirique-leveler-heard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Lead.wav");
        os_engine::wav::write_f32_stereo(&mut std::fs::File::create(&path).unwrap(), 8000, &tone(&[0.1, 0.02, 0.2, 0.1])).unwrap();
        let mut a = App::new(None);
        a.state.session.plugins = crate::plugins::Plugins::builtins();
        a.state.session.plugins.set_rate(44100);
        a.state.session.project.get_mut().channels.clear();
        a.state.session.project.get_mut().arrangements.iter_mut().for_each(|x| x.clips.clear());
        a.state.session.set_song_mode(true);
        let add = Command::AddAudioClip { path: path.to_string_lossy().into_owned(), track: 1, position: 0, mixer: None };
        crate::control_ui::command(&mut a.state, "Add", None, vec![add]).unwrap();
        let before = played(&mut a, 6);
        assert!(level_of(before.iter().copied()) > 0.0, "it plays");
        // The clip as drawn, without the panel that says what was done.
        let drawn = |a: &mut App| {
            a.leveled = None;
            let mut c = os_ui::Canvas::new(1600, 900, 1.0).unwrap();
            a.paint(&mut c, None);
            let g = crate::views::playlist::grid_of(&a.state).expect("the arranger");
            let (x0, y0) = (g.x as usize, g.y as usize);
            (y0 + 14..y0 + 40).flat_map(|y| c.pixmap.pixels()[y * 1600 + x0..y * 1600 + x0 + 60].to_vec()).collect::<Vec<_>>()
        };
        let was = drawn(&mut a);

        a.act(Action::PlLeveler);
        // On the clip itself, not its track's header.
        let mut c = os_ui::Canvas::new(1600, 900, 1.0).unwrap();
        a.paint(&mut c, None);
        let g = crate::views::playlist::grid_of(&a.state).expect("the arranger");
        a.mouse = (g.x + 6.0, g.y + 12.0);
        crate::playlist::press_grid(&mut a, g, false);
        assert_eq!(label(&a.state).0, "Level 1 track");
        a.act(Action::PlLeveler);
        assert!(a.leveler_panel().is_some_and(|(_, said, p)| said.starts_with("Levelling 1 take") && (0.0..=1.0).contains(&p)));
        let at = a.leveling.as_ref().unwrap().at.clone();
        assert!(wait(&mut a).contains("1 take levelled"));
        assert_eq!(at.load(Ordering::Relaxed), std::fs::metadata(&path).unwrap().len() * STEPS, "the bar went to its end");
        assert!(a.leveler_panel().is_some_and(|(_, said, p)| said.contains("1 take levelled") && p == 1.0), "what it did stays a moment");
        let curve = drawn(&mut a);
        assert!(curve != was, "the curve is on the clip");
        a.leveler_press(true);
        let wave = drawn(&mut a);
        assert!(wave != curve && wave != was, "hidden, the wave is the levelled one");
        let after = played(&mut a, 6);
        // The second word, the quiet one, comes up by the most a word can.
        let word = |v: &[f32]| level_of(v[2 * 46000..2 * 74000].iter().copied());
        assert!(word(&after) - word(&before) > 7.0, "{:.1} dB, {:.1} dB", word(&before), word(&after));
        a.undo_key(false);
        let back = drawn(&mut a);
        let again = played(&mut a, 6);
        assert!(back == was, "undone, the first wave");
        assert!(again.len() == before.len() && again.iter().zip(&before).all(|(a, b)| (a - b).abs() < 1e-4), "undone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Levels every audio track of `OS_LEVEL_FLP`, the files in `OS_LEVEL_OUT`, and says what each take got and how much
    /// what plays moved, over `OS_LEVEL_SECS` seconds.
    #[test]
    #[ignore]
    fn on_a_real_project() {
        let (Some(flp), Some(out)) = (std::env::var_os("OS_LEVEL_FLP"), std::env::var_os("OS_LEVEL_OUT")) else { return };
        let secs = std::env::var("OS_LEVEL_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
        let mut a = App::new(None);
        a.state.session.plugins = crate::plugins::Plugins::builtins();
        a.state.session.plugins.set_rate(44100);
        a.open(flp.into());
        while a.loading() {
            a.plugin_tick();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        crate::playlist::clip_ids(&mut a.state);
        let tracks: BTreeSet<u16> = clips(&a.state.session).iter().map(|c| c.track).collect();
        let mut list = jobs(&a.state, &tracks);
        list.iter_mut().for_each(|j| j.dir = PathBuf::from(&out));
        let shot = |a: &mut App, name: &str| {
            let mut c = os_ui::Canvas::new(1920, 1080, 1.0).unwrap();
            a.paint(&mut c, None);
            c.pixmap.save_png(PathBuf::from(&out).join(name)).unwrap();
        };
        a.key(&crate::keys::Key::Named(crate::keys::NamedKey::Escape), false, false);
        shot(&mut a, "avant.png");
        let before = played(&mut a, secs);
        let t = std::time::Instant::now();
        let at = Arc::new(AtomicU64::new(0));
        let results = work(&list, &at);
        eprintln!("{} takes of {} tracks in {:.1} s", list.len(), tracks.len(), t.elapsed().as_secs_f32());
        for (j, r) in list.iter().zip(&results) {
            eprintln!("  track {:>3} {}: {}", j.track, j.path.file_name().unwrap_or_default().to_string_lossy(), match r {
                Ok(Some((_, cut, boost, _))) => format!("{cut:.1} to +{boost:.1} dB"),
                Ok(None) => "no voice".into(),
                Err(e) => format!("ERROR {e}"),
            });
        }
        let run = Run { jobs: list, tracks: tracks.len(), done: mpsc::channel().1, at };
        eprintln!("{}", place(&mut a.state, run, results));
        shot(&mut a, "apres.png");
        let after = played(&mut a, secs);
        let moved = level_of(before.iter().zip(&after).map(|(x, y)| x - y));
        eprintln!("what plays: {:.1} dB, moved by {moved:.1} dB", level_of(before.iter().copied()));
    }

    #[test]
    fn it_can_be_left() {
        let mut a = App::new(None);
        a.act(Action::PlLeveler);
        a.key(&crate::keys::Key::Named(crate::keys::NamedKey::Escape), false, false);
        assert_eq!(a.state.playlist.leveler, None);
        a.act(Action::PlLeveler);
        a.leveler_pick(3);
        a.act(Action::PlLeveler);
        assert_eq!(a.state.message.as_deref(), Some("Leveler: no audio clip on those tracks"));
    }
}
