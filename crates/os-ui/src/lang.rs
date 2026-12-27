// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The interface's language. The program writes English; where a text is drawn or measured it goes through [`tr`],
//! which gives its French from `fr.txt` when French is on. A line there is the English, a tab, the French; `{}` stands
//! for any text and `{n}` for a number, in the same order on both sides. What it does not know stays as it is.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static FRENCH: AtomicBool = AtomicBool::new(false);
const TEXT: &str = include_str!("fr.txt");
/// The texts kept with their translation, for the ones made of parts.
const KEPT: usize = 4096;

pub fn set_french(on: bool) {
    FRENCH.store(on, Ordering::Relaxed);
}

pub fn french() -> bool {
    FRENCH.load(Ordering::Relaxed)
}

struct Words {
    whole: HashMap<&'static str, &'static str>,
    /// (its parts, the French), the longest first.
    made: Vec<(Vec<Piece>, &'static str)>,
}

#[derive(Debug, PartialEq)]
enum Piece {
    Text(&'static str),
    Any,
    Number,
}

fn pieces(mut s: &'static str) -> Vec<Piece> {
    let mut v = Vec::new();
    while let Some(i) = s.find('{') {
        let (hole, len) = if s[i..].starts_with("{n}") { (Piece::Number, 3) } else if s[i..].starts_with("{}") { (Piece::Any, 2) } else { break };
        if i > 0 {
            v.push(Piece::Text(&s[..i]));
        }
        v.push(hole);
        s = &s[i + len..];
    }
    if !s.is_empty() {
        v.push(Piece::Text(s));
    }
    v
}

fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| {
        // `\n` stands for a line's end.
        let text: &'static str = Box::leak(TEXT.replace("\\n", "\u{1}").into_boxed_str());
        let whole = |s: &'static str| -> &'static str { if s.contains('\u{1}') { Box::leak(s.replace('\u{1}', "\n").into_boxed_str()) } else { s } };
        let lines = text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).map(|(en, fr)| (whole(en), whole(fr)));
        let (mut made, whole): (Vec<_>, Vec<_>) = lines.partition(|(en, _)| en.contains("{}") || en.contains("{n}"));
        made.sort_by_key(|(en, _)| std::cmp::Reverse(en.len()));
        Words { whole: whole.into_iter().collect(), made: made.into_iter().map(|(en, fr)| (pieces(en), fr)).collect() }
    })
}

/// The parts of `s` that fill the holes of `p`; none when it is another text.
fn filled<'a>(p: &[Piece], s: &'a str) -> Option<Vec<&'a str>> {
    match p {
        [] => s.is_empty().then(Vec::new),
        [Piece::Text(t), rest @ ..] => filled(rest, s.strip_prefix(t)?),
        [hole, rest @ ..] => {
            // Up to the next words, which may come more than once.
            let ends: Vec<usize> = match rest.first() {
                Some(Piece::Text(t)) => s.match_indices(t).map(|m| m.0).collect(),
                _ => vec![s.len()],
            };
            ends.into_iter().filter(|&e| e > 0).find_map(|e| {
                let part = &s[..e];
                let number = part.chars().all(|c| c.is_ascii_digit() || "+-.,:%\u{2212}".contains(c)) && part.chars().any(|c| c.is_ascii_digit());
                if *hole == Piece::Number && !number {
                    return None;
                }
                let mut v = filled(rest, &s[e..])?;
                v.insert(0, part);
                Some(v)
            })
        }
    }
}

fn find(s: &str) -> Option<Cow<'static, str>> {
    let w = words();
    if let Some(fr) = w.whole.get(s) {
        return Some(Cow::Borrowed(fr));
    }
    let made = w.made.iter().find_map(|(p, fr)| {
        let parts = filled(p, s)?;
        let mut parts = parts.into_iter();
        let mut out = String::new();
        for p in pieces(fr) {
            match p {
                Piece::Text(t) => out.push_str(t),
                _ => {
                    let x = parts.next()?;
                    out.push_str(&find(x).unwrap_or(Cow::Borrowed(x)));
                }
            }
        }
        Some(out)
    });
    // "What: its value", said of anything.
    made.or_else(|| {
        let (what, value) = s.split_once(": ")?;
        let (a, b) = (w.whole.get(what), w.whole.get(value));
        (a.is_some() || b.is_some()).then(|| format!("{} : {}", a.unwrap_or(&what), b.unwrap_or(&value)))
    })
    .map(Cow::Owned)
}

thread_local!(static RAW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Runs `f` with the texts left as they are: what the user wrote, or lines already translated.
pub fn raw<T>(f: impl FnOnce() -> T) -> T {
    let was = RAW.replace(true);
    let out = f();
    RAW.set(was);
    out
}

/// Runs `f`, which shows the name `s` of something of the user's: only a default one ("Track 3") is translated.
pub fn own<T>(s: &str, f: impl FnOnce() -> T) -> T {
    let default = s.strip_prefix("Track ").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
    if default { f() } else { raw(f) }
}

/// `s` in the interface's language.
pub fn tr(s: &str) -> Cow<'_, str> {
    if !french() || RAW.get() || !s.bytes().any(|b| b.is_ascii_alphabetic()) {
        return Cow::Borrowed(s);
    }
    if let Some(fr) = words().whole.get(s) {
        return Cow::Borrowed(fr);
    }
    thread_local!(static MADE: RefCell<HashMap<String, Option<String>>> = RefCell::default());
    MADE.with_borrow_mut(|m| {
        if let Some(known) = m.get(s) {
            return known.clone().map_or(Cow::Borrowed(s), Cow::Owned);
        }
        if m.len() >= KEPT {
            m.clear();
        }
        let fr = find(s).map(Cow::into_owned);
        m.insert(s.into(), fr.clone());
        fr.map_or(Cow::Borrowed(s), Cow::Owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line can be used: a French for each English, once, with the same holes in the same order.
    #[test]
    fn the_french_is_whole() {
        let mut seen = std::collections::HashSet::new();
        for (i, l) in TEXT.lines().enumerate().filter(|(_, l)| !l.starts_with('#') && !l.is_empty()) {
            let (en, fr) = l.split_once('\t').unwrap_or_else(|| panic!("line {}: no tab: {l}", i + 1));
            assert!(!fr.is_empty() && !fr.contains('\t'), "line {}", i + 1);
            assert!(seen.insert(en), "line {}: twice: {en}", i + 1);
            let holes = |s: &'static str| pieces(s).into_iter().filter(|p| !matches!(p, Piece::Text(_))).collect::<Vec<_>>();
            assert_eq!(holes(en), holes(fr), "line {}: {en}", i + 1);
        }
        assert!(seen.len() > 10);
    }

    #[test]
    fn parts_are_kept() {
        let p = pieces("Level {n} tracks of {}");
        assert_eq!(filled(&p, "Level 12 tracks of My song"), Some(vec!["12", "My song"]));
        assert_eq!(filled(&p, "Level my tracks of x"), None);
        assert_eq!(filled(&pieces("{} to {}"), "a to b to c"), Some(vec!["a", "b to c"]));
        assert_eq!(find("Voice track").as_deref(), Some("Piste voix"));
        // A part is translated too, and what is said of anything.
        assert_eq!(find("Plugin scan: 3 new plugins").as_deref(), Some("Recherche de plugins : 3 nouveaux plugins"));
        assert_eq!(find("Notes: off").as_deref(), Some("Notes : éteint"));
    }
}
