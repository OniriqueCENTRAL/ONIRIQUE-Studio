// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Settings ▸ General ▸ Language: the interface in English or French (`os_ui::lang`); Automatic is the system's.

use crate::prefs::{index, LANGUAGE};

/// Whether choice `i` is French, on a system in French or not.
fn is_french(i: usize, system: bool) -> bool {
    match i {
        0 => system,
        i => i == 2,
    }
}

#[cfg(windows)]
fn system_french() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: no argument, no failure. The low ten bits are the language, 0x0c French.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x0c }
}

#[cfg(not(windows))]
fn system_french() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()).is_some_and(|v| v.starts_with("fr"))
}

/// Puts the interface in the language chosen: at start, and when the choice changes.
pub fn apply() {
    os_ui::lang::set_french(is_french(index(&LANGUAGE), system_french()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_is_the_system_s() {
        assert_eq!(LANGUAGE.choices, ["Automatic", "English", "Français"]);
        assert_eq!([(0, true), (0, false), (1, true), (2, false)].map(|(i, s)| is_french(i, s)), [true, false, false, true]);
    }
}
