// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! How a theme of the interface Lune moves its steel: every grey of the interface goes through `Tone::apply`; what is
//! lit (keys, meters, lamps) and the tracks' own colours stay.

use crate::fl::Surface;
use crate::Color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// Degrees the steel's tint turns.
    hue: f32,
    /// Its strength, 1 = as drawn.
    tint: f32,
    /// -0.9 … 0.9: darker or lighter, the darkest greys the most.
    light: f32,
    contrast: f32,
}

/// The theme Lune's own adjustments: the colours as drawn.
const DRAWN: Surface = Surface { hue: 0.0, saturation: 80.0, lightness: -135.0, contrast: -6.0 };

/// A colour with more than this between its channels is lit, not a grey.
const GREY: f32 = 48.0;
/// The brightness from which a grey is a letter or a plastic key: tinted only.
const LETTER: f32 = 200.0;

impl Tone {
    pub fn of(s: &Surface) -> Tone {
        Tone {
            hue: s.hue - DRAWN.hue,
            tint: (s.saturation / DRAWN.saturation).max(0.0),
            light: ((s.lightness - DRAWN.lightness) / -DRAWN.lightness).clamp(-0.9, 0.9),
            contrast: (s.contrast - DRAWN.contrast) / 100.0,
        }
    }

    pub fn apply(&self, c: Color) -> Color {
        let [r, g, b] = [c.r, c.g, c.b].map(f32::from);
        if *self == Tone::of(&DRAWN) || r.max(g).max(b) - r.min(g).min(b) > GREY {
            return c;
        }
        let l = 0.299 * r + 0.587 * g + 0.114 * b;
        let dark = (1.0 - l / LETTER).max(0.0);
        let to = l * (1.0 + self.light * dark) + self.contrast * dark * (l - 64.0);
        let (sin, cos) = self.hue.to_radians().sin_cos();
        let (u, v) = (0.492 * (b - l) * self.tint, 0.877 * (r - l) * self.tint);
        let (u, v) = (u * cos - v * sin, u * sin + v * cos);
        let (r, b) = (to + v / 0.877, to + u / 0.492);
        let g = (to - 0.299 * r - 0.114 * b) / 0.587;
        let [r, g, b] = [r, g, b].map(|v| v.round().clamp(0.0, 255.0) as u8);
        Color { r, g, b, a: c.a }
    }
}

#[cfg(test)]
mod tests {
    use crate::{design, presets::PRESETS, Color, Design, FlTheme};

    /// Lune's themes: the first draws the colours as they are, the others move the steel, keep its order from dark to
    /// light and leave what is lit alone.
    #[test]
    fn lune_themes_move_the_steel_only() {
        let lunes: Vec<_> = PRESETS.iter().filter(|(_, t)| FlTheme::parse(t).square).collect();
        assert_eq!((lunes.len(), lunes[0].0), (5, "Lune"));
        let greys = [0x101213, 0x262e31, 0x303437, 0x4b5054, 0x6a6f72, 0xbcc1c4, 0xf2f4f5].map(Color::rgb);
        let luma = |c: Color| 0.299 * f32::from(c.r) + 0.587 * f32::from(c.g) + 0.114 * f32::from(c.b);
        for (i, (name, text)) in lunes.iter().enumerate() {
            let p = design::palette(Design::Lemon, Some(&FlTheme::parse(text)));
            let now = greys.map(|c| p.tone(c));
            assert_eq!(now == greys, i == 0, "{name}");
            assert!(now.windows(2).all(|w| luma(w[0]) < luma(w[1])), "{name}: {now:?}");
            assert_eq!(p.tone(Color::rgb(0xf7b733)), Color::rgb(0xf7b733), "{name}");
        }
        let studio = design::palette(Design::Lemon, None);
        assert_eq!(greys.map(|c| studio.tone(c)), greys);
    }
}
