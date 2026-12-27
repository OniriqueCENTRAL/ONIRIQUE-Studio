// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! The project's lyrics: the text, and the song ticks some of its lines were placed at.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lyrics {
    pub text: String,
    /// (line, song tick), by line.
    pub starts: Vec<(u32, u32)>,
}

/// A line that is sung: not blank, not a heading (`[Chorus]`).
fn sung(line: &str) -> bool {
    let l = line.trim();
    !l.is_empty() && !l.starts_with('[')
}

impl Lyrics {
    /// The tick each line starts at (none: not sung). A line follows the one before by a bar, or fills evenly what lies
    /// between two placed ones; with none placed, the first starts the song.
    pub fn times(&self, bar: f64) -> Vec<Option<f64>> {
        let mut out: Vec<Option<f64>> = Vec::new();
        let lines: Vec<usize> = self.text.split('\n').enumerate().filter(|(_, l)| sung(l)).map(|(i, _)| i).collect();
        out.resize(self.text.split('\n').count(), None);
        // The placed ones, by their rank among the sung; one placed before an earlier line is left out.
        let mut at: Vec<(usize, f64)> = Vec::new();
        for &(line, tick) in &self.starts {
            if let Ok(k) = lines.binary_search(&(line as usize)) {
                if at.last().is_none_or(|l| f64::from(tick) > l.1) {
                    at.push((k, f64::from(tick)));
                }
            }
        }
        if at.is_empty() {
            at.push((0, 0.0));
        }
        for (k, &line) in lines.iter().enumerate() {
            let next = at.partition_point(|a| a.0 <= k);
            out[line] = Some(match (next.checked_sub(1).map(|i| at[i]), at.get(next)) {
                (Some((a, ta)), Some(&(b, tb))) => ta + (tb - ta) * (k - a) as f64 / (b - a) as f64,
                (Some((a, ta)), None) => ta + (k - a) as f64 * bar,
                (None, Some(&(b, tb))) => tb - (b - k) as f64 * bar,
                (None, None) => 0.0,
            });
        }
        out
    }

    /// Changes the text; the lines left as they were keep their places.
    pub fn set_text(&mut self, text: &str) {
        let (old, new): (Vec<&str>, Vec<&str>) = (self.text.split('\n').collect(), text.split('\n').collect());
        let least = old.len().min(new.len());
        let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let tail = old.iter().rev().zip(new.iter().rev()).take(least - head).take_while(|(a, b)| a == b).count();
        let (n, m) = (old.len(), new.len());
        // As many lines as before: a line reworded stays where it was.
        self.starts = self
            .starts
            .iter()
            .filter_map(|&(l, t)| match l as usize {
                l if l < head || n == m => Some((l as u32, t)),
                l if l >= n - tail => Some(((l + m - n) as u32, t)),
                _ => None,
            })
            .collect();
        self.text = text.into();
    }

    /// Line `line` starts at `tick`.
    pub fn place(&mut self, line: u32, tick: u32) {
        self.starts.retain(|s| s.0 != line);
        let i = self.starts.partition_point(|s| s.0 < line);
        self.starts.insert(i, (line, tick));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_follow_by_a_bar_and_fill_between_placed_ones() {
        let mut l = Lyrics { text: "[Verse]\none\ntwo\n\nthree\nfour\nfive".into(), starts: vec![] };
        let t = |l: &Lyrics| l.times(100.0);
        assert_eq!(t(&l), vec![None, Some(0.0), Some(100.0), None, Some(200.0), Some(300.0), Some(400.0)]);
        l.place(2, 1_000);
        l.place(5, 1_600);
        assert_eq!(t(&l), vec![None, Some(900.0), Some(1_000.0), None, Some(1_300.0), Some(1_600.0), Some(1_700.0)]);
        l.place(6, 50);
        assert_eq!(t(&l)[6], Some(1_700.0), "placed before what comes before it: left out");
        assert_eq!(Lyrics::default().times(100.0), vec![None]);
    }

    #[test]
    fn places_stay_with_their_lines() {
        let mut l = Lyrics { text: "a\nb\nc".into(), starts: vec![(0, 10), (1, 20), (2, 30)] };
        l.set_text("a\nnew\nb\nc");
        assert_eq!(l.starts, [(0, 10), (2, 20), (3, 30)]);
        l.set_text("a\nnew\nb!\nc");
        assert_eq!(l.starts, [(0, 10), (2, 20), (3, 30)], "a line reworded keeps its place");
        l.set_text("a\nc");
        assert_eq!(l.starts, [(0, 10), (1, 30)]);
        l.set_text("");
        assert_eq!(l.starts, [(0, 10)].into_iter().filter(|_| false).collect::<Vec<(u32, u32)>>());
    }
}
