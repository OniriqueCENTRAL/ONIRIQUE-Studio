// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Sessions other programs export as AAF, LUNA's among them (its own files are encrypted; File ▸ Export Session writes
//! one of these with its audio files beside it): the tracks, their clips and what each plays, in seconds.
//!
//! An AAF file is a compound file. Each object is a storage named by its class, with its properties in the stream
//! "properties"; an object it holds is a storage inside it, a list of them has a stream "... index" of their numbers
//! (AAF Object Specification 1.1, AAF Stored Format Specification 1.0.1).

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub name: String,
    pub clips: Vec<Clip>,
}

/// A clip: `file` (an address, empty: the sound is inside the AAF) from `from` on. All seconds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Clip {
    pub name: String,
    pub file: String,
    pub start: f64,
    pub len: f64,
    pub from: f64,
    pub fade_in: f64,
    pub fade_out: f64,
}

/// The classes read, as the third part of their identifiers.
mod class {
    pub const OPERATION_GROUP: u16 = 0x0a00;
    pub const NESTED_SCOPE: u16 = 0x0b00;
    pub const SELECTOR: u16 = 0x0e00;
    pub const SEQUENCE: u16 = 0x0f00;
    pub const SOURCE_CLIP: u16 = 0x1100;
    pub const TRANSITION: u16 = 0x1700;
    pub const COMPOSITION: u16 = 0x3500;
}

mod pid {
    pub const LENGTH: u16 = 0x0202;
    pub const INPUTS: u16 = 0x0b02;
    pub const SCOPE_SLOTS: u16 = 0x0c01;
    pub const SELECTED: u16 = 0x0f01;
    pub const COMPONENTS: u16 = 0x1001;
    pub const SOURCE: u16 = 0x1101;
    pub const SOURCE_SLOT: u16 = 0x1102;
    pub const START: u16 = 0x1201;
    pub const FADE_IN: u16 = 0x1202;
    pub const FADE_OUT: u16 = 0x1204;
    pub const MOBS: u16 = 0x1901;
    pub const LOCATORS: u16 = 0x2f01;
    pub const CONTENT: u16 = 0x3b03;
    pub const URL: u16 = 0x4001;
    pub const MOB_ID: u16 = 0x4401;
    pub const MOB_NAME: u16 = 0x4402;
    pub const SLOTS: u16 = 0x4403;
    pub const DESCRIPTION: u16 = 0x4701;
    pub const SLOT_ID: u16 = 0x4801;
    pub const SLOT_NAME: u16 = 0x4802;
    pub const SEGMENT: u16 = 0x4803;
    pub const EDIT_RATE: u16 = 0x4b01;
}

/// How deep objects are followed: a damaged file could go round for ever.
const DEPTH: usize = 12;

struct Object {
    at: PathBuf,
    class: u16,
    props: HashMap<u16, Vec<u8>>,
}

impl Object {
    fn text(&self, p: u16) -> Option<String> {
        self.props.get(&p).map(|d| utf16(d)).filter(|t| !t.is_empty())
    }

    fn long(&self, p: u16) -> f64 {
        self.props.get(&p).and_then(|d| d.as_slice().try_into().ok()).map_or(0, i64::from_le_bytes) as f64
    }

    fn int(&self, p: u16) -> Option<u32> {
        self.props.get(&p).and_then(|d| d.as_slice().try_into().ok()).map(u32::from_le_bytes)
    }

    /// Units a second.
    fn rate(&self, p: u16) -> Option<f64> {
        let d = self.props.get(&p).filter(|d| d.len() == 8)?;
        let of = |i: usize| f64::from(i32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]));
        Some(of(0) / of(4)).filter(|r| r.is_finite() && *r > 0.0)
    }
}

fn utf16(d: &[u8]) -> String {
    let u: Vec<u16> = d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|&c| c != 0).collect();
    String::from_utf16_lossy(&u)
}

struct Store(cfb::CompoundFile<Cursor<Vec<u8>>>);

impl Store {
    fn stream(&mut self, p: &Path) -> Option<Vec<u8>> {
        let mut v = Vec::new();
        self.0.open_stream(p).ok()?.read_to_end(&mut v).ok()?;
        Some(v)
    }

    fn object(&mut self, at: PathBuf) -> Option<Object> {
        let class = self.0.entry(&at).ok()?.clsid().as_fields().2;
        let d = self.stream(&at.join("properties"))?;
        if d.first() != Some(&0x4c) {
            return None;
        }
        let n = usize::from(u16::from_le_bytes([*d.get(2)?, *d.get(3)?]));
        let mut from = 4 + 6 * n;
        let mut props = HashMap::new();
        for e in d.get(4..from)?.chunks_exact(6) {
            let len = usize::from(u16::from_le_bytes([e[4], e[5]]));
            props.insert(u16::from_le_bytes([e[0], e[1]]), d.get(from..from + len)?.to_vec());
            from += len;
        }
        Some(Object { at, class, props })
    }

    fn one(&mut self, o: &Object, p: u16) -> Option<Object> {
        let name = o.text(p)?;
        self.object(o.at.join(name))
    }

    /// The objects a list (in its order) or a set of `o` holds.
    fn many(&mut self, o: &Object, p: u16) -> Vec<Object> {
        /// A set's index has the property its objects are told apart by (u16) and the size of its values (u8) in its
        /// header, and after each number how many use it (u32) and the value.
        fn numbers(d: &[u8]) -> Option<Vec<u32>> {
            let u32_at = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?));
            let n = u32_at(0)? as usize;
            let (from, step) = if d.len() == 12 + 4 * n { (12, 4) } else { (15, 8 + usize::from(*d.get(14)?)) };
            (0..n).map(|k| u32_at(from + step * k)).collect()
        }
        let Some(name) = o.text(p) else { return Vec::new() };
        let list = self.stream(&o.at.join(format!("{name} index"))).and_then(|d| numbers(&d)).unwrap_or_default();
        list.into_iter().filter_map(|k| self.object(o.at.join(format!("{name}{{{k:x}}}")))).collect()
    }
}

struct Slot {
    id: u32,
    name: Option<String>,
    rate: f64,
    segment: Object,
}

struct Mob {
    class: u16,
    name: Option<String>,
    slots: Vec<Slot>,
    /// Where its sound is, when it is a file; empty: in this one.
    file: Option<String>,
}

struct Reader {
    store: Store,
    mobs: HashMap<Vec<u8>, Mob>,
}

impl Reader {
    /// The clips `seg` has from `at` seconds on, onto `out`.
    fn walk(&mut self, seg: &Object, rate: f64, at: f64, depth: usize, out: &mut Vec<Clip>) {
        if depth > DEPTH {
            return;
        }
        match seg.class {
            class::SEQUENCE => {
                let (mut at, mut cross) = (at, 0.0);
                for c in self.store.many(seg, pid::COMPONENTS) {
                    let len = c.long(pid::LENGTH) / rate;
                    if c.class == class::TRANSITION {
                        // The two clips lie over each other for as long.
                        at -= len;
                        cross = len;
                        if let Some(l) = out.last_mut() {
                            l.fade_out = l.fade_out.max(len);
                        }
                        continue;
                    }
                    let from = out.len();
                    self.walk(&c, rate, at, depth + 1, out);
                    if let Some(f) = out.get_mut(from) {
                        f.fade_in = f.fade_in.max(cross);
                    }
                    (at, cross) = (at + len, 0.0);
                }
            }
            class::SOURCE_CLIP => {
                let Some((name, file, from)) = self.source(seg, rate, 0) else { return };
                let s = |p: u16| seg.long(p) / rate;
                let c = Clip { name, file, start: at, len: s(pid::LENGTH), from, fade_in: s(pid::FADE_IN), fade_out: s(pid::FADE_OUT) };
                // The two sides of a stereo file are two clips of it.
                if c.len > 0.0 && !out.contains(&c) {
                    out.push(c);
                }
            }
            class::OPERATION_GROUP | class::NESTED_SCOPE => {
                for c in self.store.many(seg, if seg.class == class::NESTED_SCOPE { pid::SCOPE_SLOTS } else { pid::INPUTS }) {
                    self.walk(&c, rate, at, depth + 1, out);
                }
            }
            class::SELECTOR => {
                if let Some(c) = self.store.one(seg, pid::SELECTED) {
                    self.walk(&c, rate, at, depth + 1, out);
                }
            }
            _ => {}
        }
    }

    /// The name, the file and the place in it (seconds) of what source clip `c` plays.
    fn source(&mut self, c: &Object, rate: f64, depth: usize) -> Option<(String, String, f64)> {
        let from = c.long(pid::START) / rate;
        let m = self.mobs.get(c.props.get(&pid::SOURCE)?)?;
        let name = m.name.clone().unwrap_or_default();
        if let Some(f) = &m.file {
            return Some((name, f.clone(), from));
        }
        let id = c.int(pid::SOURCE_SLOT)?;
        let s = m.slots.iter().find(|s| s.id == id)?;
        let (rate, seg) = (s.rate, s.segment.at.clone());
        let clip = self.first_clip(seg, depth)?;
        let (inner, file, more) = self.source(&clip, rate, depth + 1)?;
        Some((if name.is_empty() { inner } else { name }, file, from + more))
    }

    /// The source clip a sound's own track is, inside whatever holds it.
    fn first_clip(&mut self, at: PathBuf, depth: usize) -> Option<Object> {
        let o = self.store.object(at)?;
        let list = match o.class {
            class::SOURCE_CLIP => return Some(o),
            class::SEQUENCE => pid::COMPONENTS,
            class::OPERATION_GROUP => pid::INPUTS,
            _ => return None,
        };
        if depth > DEPTH {
            return None;
        }
        self.store.many(&o, list).into_iter().find_map(|c| self.first_clip(c.at, depth + 1))
    }
}

/// The tracks of the session in AAF file `bytes` that have clips.
pub fn read(bytes: Vec<u8>) -> Result<Vec<Track>, String> {
    let bad = || "it is not an AAF file ONIRIQUE Studio reads".to_string();
    let mut store = Store(cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| bad())?);
    let root = store.object("/".into()).ok_or_else(bad)?;
    // The root holds the header and the dictionary: the header is the one with the content.
    let names: Vec<String> = root.props.values().map(|d| utf16(d)).filter(|n| !n.is_empty()).collect();
    let content = names.into_iter().find_map(|n| {
        let head = store.object(root.at.join(n))?;
        store.one(&head, pid::CONTENT)
    });
    let content = content.ok_or_else(bad)?;
    let mut mobs = HashMap::new();
    for m in store.many(&content, pid::MOBS) {
        let mut slots = Vec::new();
        for s in store.many(&m, pid::SLOTS) {
            let (Some(rate), Some(segment)) = (s.rate(pid::EDIT_RATE), store.one(&s, pid::SEGMENT)) else { continue };
            slots.push(Slot { id: s.int(pid::SLOT_ID).unwrap_or(0), name: s.text(pid::SLOT_NAME), rate, segment });
        }
        let file = store.one(&m, pid::DESCRIPTION).map(|d| store.many(&d, pid::LOCATORS).iter().find_map(|l| l.text(pid::URL)).unwrap_or_default());
        let Some(id) = m.props.get(&pid::MOB_ID).cloned() else { continue };
        mobs.insert(id, Mob { class: m.class, name: m.text(pid::MOB_NAME), slots, file });
    }
    let mut r = Reader { store, mobs };
    // The session: the composition with the most tracks (others are its nested parts).
    let main = r.mobs.iter().filter(|(_, m)| m.class == class::COMPOSITION).max_by_key(|(_, m)| m.slots.len()).map(|(id, _)| id.clone());
    let main = main.and_then(|id| r.mobs.remove(&id)).ok_or("the file has no session in it")?;
    let mut out = Vec::new();
    for s in main.slots {
        let mut clips = Vec::new();
        r.walk(&s.segment, s.rate, 0.0, 0, &mut clips);
        if !clips.is_empty() {
            out.push(Track { name: s.name.unwrap_or_else(|| format!("Track {}", out.len() + 1)), clips });
        }
    }
    Ok(out)
}

/// The file an address of an AAF names: there, else of the same name in `beside` or a folder of it.
pub fn find(address: &str, beside: &Path) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://").unwrap_or(address);
    let raw = rest.strip_prefix("localhost").unwrap_or(rest).as_bytes();
    let mut plain = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let hex = raw.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (raw[i], hex) {
            (b'%', Some(b)) => {
                plain.push(b);
                i += 3;
            }
            (b, _) => {
                plain.push(b);
                i += 1;
            }
        }
    }
    let plain = String::from_utf8_lossy(&plain).into_owned();
    // "/C:/Music/a.wav" is "C:/Music/a.wav".
    let path = PathBuf::from(if plain.as_bytes().get(2) == Some(&b':') { &plain[1..] } else { &plain });
    if path.is_file() {
        return Some(path);
    }
    let name = plain.rsplit(['/', '\\']).next().filter(|n| !n.is_empty())?.to_lowercase();
    let mut dirs = vec![(beside.to_path_buf(), 0)];
    while let Some((d, depth)) = dirs.pop() {
        for p in std::fs::read_dir(d).ok()?.flatten().map(|e| e.path()) {
            if p.is_dir() && depth < 3 {
                dirs.push((p, depth + 1));
            } else if p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == name) {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A storage with the properties `props`: (number, stored form, value).
    type Props<'a> = &'a [(u16, u16, Vec<u8>)];

    struct Maker(cfb::CompoundFile<Cursor<Vec<u8>>>);

    impl Maker {
        fn object(&mut self, at: &str, class: u16, props: Props) {
            if at != "/" {
                self.0.create_storage(at).unwrap();
            }
            self.0.set_storage_clsid(at, uuid(class)).unwrap();
            let mut d = vec![0x4c, 0x20];
            d.extend((props.len() as u16).to_le_bytes());
            for (p, form, v) in props {
                d.extend([*p, *form, v.len() as u16].iter().flat_map(|x| x.to_le_bytes()));
            }
            props.iter().for_each(|p| d.extend(&p.2));
            self.put(&format!("{at}/properties"), &d);
        }

        fn put(&mut self, at: &str, d: &[u8]) {
            self.0.create_stream(at).unwrap().write_all(d).unwrap();
        }

        /// The index of a list of `n`, or of a set with keys of 32 bytes.
        fn index(&mut self, at: &str, n: u32, set: bool) {
            let mut d: Vec<u8> = [n, n, u32::MAX].iter().flat_map(|x| x.to_le_bytes()).collect();
            if set {
                d.extend([1, 0x44, 32]);
            }
            for k in 0..n {
                d.extend(k.to_le_bytes());
                if set {
                    d.extend([1, 0, 0, 0]);
                    d.extend([k as u8; 32]);
                }
            }
            self.put(&format!("{at} index"), &d);
        }
    }

    fn uuid(class: u16) -> uuid::Uuid {
        uuid::Uuid::from_fields(0x0d01_0101, 0x0101, class, &[6, 0x0e, 0x2b, 0x34, 2, 6, 1, 1])
    }

    fn text(t: &str) -> Vec<u8> {
        t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    /// The sessions `ONIRIQUE_AAF` names, one to a line, as they are read.
    #[test]
    #[ignore = "needs sessions other programs exported"]
    fn real_sessions_are_read() {
        for f in std::env::var("ONIRIQUE_AAF").unwrap_or_default().lines() {
            println!("{f}");
            for t in read(std::fs::read(f).unwrap()).unwrap() {
                println!("  {t:#?}");
            }
        }
    }

    /// A session of one track at 48000 units a second: a second of nothing, a clip from a quarter of a second into its
    /// file with a fade in, a crossfade, then the same file again.
    #[test]
    fn a_session_is_read() {
        let mut m = Maker(cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap());
        let (one, list, set, data) = (0x22, 0x32, 0x3a, 0x82);
        let long = |v: i64| v.to_le_bytes().to_vec();
        let id = |k: u8| vec![k; 32];
        let rate = || [48000i32, 1].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        m.object("/", 0, &[(2, one, text("Header"))]);
        m.object("/Header", 0x2f00, &[(pid::CONTENT, one, text("Content"))]);
        m.object("/Header/Content", 0x1800, &[(pid::MOBS, set, text("Mobs"))]);
        m.index("/Header/Content/Mobs", 3, true);
        let mob = |k: u8| format!("/Header/Content/Mobs{{{k}}}");
        for (k, class, name) in [(0u8, class::COMPOSITION, "Song"), (1, 0x3600, "Voice"), (2, 0x3700, "")] {
            let mut p = vec![(pid::MOB_ID, data, id(k)), (pid::MOB_NAME, data, text(name)), (pid::SLOTS, list, text("Slots"))];
            if k == 2 {
                p.push((pid::DESCRIPTION, one, text("Description")));
            }
            m.object(&mob(k), class, &p);
            m.index(&format!("{}/Slots", mob(k)), 1, false);
            let slot = format!("{}/Slots{{0}}", mob(k));
            m.object(&slot, 0x3b00, &[(pid::SLOT_ID, data, vec![1, 0, 0, 0]), (pid::SLOT_NAME, data, text("LEAD")), (pid::EDIT_RATE, data, rate()), (pid::SEGMENT, one, text("Segment"))]);
        }
        m.object(&format!("{}/Description", mob(2)), 0x2700, &[(pid::LOCATORS, list, text("Locator"))]);
        m.index(&format!("{}/Description/Locator", mob(2)), 1, false);
        m.object(&format!("{}/Description/Locator{{0}}", mob(2)), 0x3200, &[(pid::URL, data, text("file:///C:/Mes%20sons/Voix%20%C3%A9.wav"))]);
        let clip = |of: u8, len: i64, start: i64| vec![(pid::LENGTH, data, long(len)), (pid::SOURCE, data, id(of)), (pid::SOURCE_SLOT, data, vec![1, 0, 0, 0]), (pid::START, data, long(start))];
        m.object(&format!("{}/Slots{{0}}/Segment", mob(2)), class::SOURCE_CLIP, &clip(9, 480_000, 0));
        m.object(&format!("{}/Slots{{0}}/Segment", mob(1)), class::SOURCE_CLIP, &clip(2, 480_000, 0));
        let seq = format!("{}/Slots{{0}}/Segment", mob(0));
        m.object(&seq, class::SEQUENCE, &[(pid::COMPONENTS, list, text("Components"))]);
        m.index(&format!("{seq}/Components"), 4, false);
        let part = |k: u8| format!("{seq}/Components{{{k}}}");
        m.object(&part(0), 0x0900, &[(pid::LENGTH, data, long(48_000))]);
        let mut faded = clip(1, 96_000, 12_000);
        faded.push((pid::FADE_IN, data, long(4_800)));
        m.object(&part(1), class::SOURCE_CLIP, &faded);
        m.object(&part(2), class::TRANSITION, &[(pid::LENGTH, data, long(24_000))]);
        m.object(&part(3), class::SOURCE_CLIP, &clip(1, 48_000, 0));
        let bytes = m.0.into_inner().into_inner();

        let file = "file:///C:/Mes%20sons/Voix%20%C3%A9.wav".to_string();
        let first = Clip { name: "Voice".into(), file: file.clone(), start: 1.0, len: 2.0, from: 0.25, fade_in: 0.1, fade_out: 0.5 };
        let second = Clip { name: "Voice".into(), file: file.clone(), start: 2.5, len: 1.0, from: 0.0, fade_in: 0.5, fade_out: 0.0 };
        assert_eq!(read(bytes).unwrap(), [Track { name: "LEAD".into(), clips: vec![first, second] }]);
        assert!(read(b"RIFF".to_vec()).is_err());

        // The file is found beside the session when its address is another computer's.
        let dir = std::env::temp_dir().join(format!("onirique-aaf-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Audio Files")).unwrap();
        let wav = dir.join("Audio Files").join("Voix é.wav");
        std::fs::write(&wav, b"").unwrap();
        assert_eq!(find(&file, &dir), Some(wav.clone()));
        assert_eq!(find(&format!("file://localhost/{}", wav.to_string_lossy().replace('\\', "/").replace(' ', "%20")), Path::new("Z:/")), Some(wav.to_string_lossy().replace('\\', "/").into()));
        assert_eq!(find("file:///C:/autre.wav", &dir), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
