// Copyright (C) 2026 ItsAlphaNeon
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! Skins: the shapes and base colours of a look over the same layout. A theme (`.flstheme`) colours whichever skin is
//! in use.
//!
//! `Citrus` (formerly Classic) is the measured default look. `Lemon` is Lemon Studio's own look: neutral greys, one
//! lemon-yellow brand colour and rounded-square controls (knobs stay round). It re-colours every token and every
//! role-mapped literal (`Palette::s/a/h/tx/led`) through a `DesignMap` (a neutral lightness ramp plus key colours), sets
//! the tokens the map can't get right outright, and tells the widget kit which shape language to draw (`Style`). A
//! theme other than the stock Dark one is laid over Lemon's colours by a `Retint`.
// spec: ui/lemon-design.md

// This code is a part of L e m o n S t u d i o.

use crate::fl::{self, FlTheme};
use crate::{Color, Palette};

/// A skin: the look's shapes and base colours (Settings > Theme > Skins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Design {
    /// The measured default look (named Classic before 2026-10-17).
    #[default]
    Citrus,
    /// Lemon Studio's own look: lemon on neutral greys, rounded squares.
    Lemon,
}

impl Design {
    /// In the order Settings > Theme > Skins shows them.
    pub const ALL: [Design; 2] = [Design::Lemon, Design::Citrus];

    pub fn name(self) -> &'static str {
        match self {
            Design::Citrus => "Citrus",
            Design::Lemon => "Lemon",
        }
    }

    /// The name people read (`name` is the one files keep).
    pub fn label(self) -> &'static str {
        match self {
            Design::Citrus => "Citrus",
            Design::Lemon => "Nuit & Braise",
        }
    }

    /// A skin by name; `Classic` (Citrus's old name, still in older `design.txt` files) is Citrus.
    pub fn parse(s: &str) -> Option<Design> {
        if s.trim().eq_ignore_ascii_case("classic") {
            return Some(Design::Citrus);
        }
        Design::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(s.trim()))
    }

    pub fn next(self) -> Design {
        let i = Design::ALL.iter().position(|d| *d == self).unwrap_or(0);
        Design::ALL[(i + 1) % Design::ALL.len()]
    }

    pub fn style(self) -> Style {
        match self {
            Design::Citrus => Style::CITRUS,
            Design::Lemon => Style::LEMON,
        }
    }
}

/// Shape language of a design. Sizes that affect layout are not here: the layout never changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub design: Design,
    /// Corner radius of buttons, boxes and combos.
    pub radius: f32,
    /// Corner radius of small parts (steps, slots, LEDs, notes).
    pub radius_small: f32,
    /// Corner radius of panels, popups and floating windows.
    pub radius_panel: f32,
}

impl Style {
    pub const CITRUS: Style = Style { design: Design::Citrus, radius: 3.0, radius_small: 2.5, radius_panel: 4.0 };
    pub const LEMON: Style = Style { design: Design::Lemon, radius: 6.0, radius_small: 4.0, radius_panel: 10.0 };

    pub fn is(&self, d: Design) -> bool {
        self.design == d
    }

    pub fn lemon(&self) -> bool {
        self.design == Design::Lemon
    }
}

impl Default for Style {
    fn default() -> Self {
        Style::CITRUS
    }
}

/// How a design re-colours the measured (Classic) colours, by role.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignMap {
    /// Surface lightness: (classic lightness, design lightness) points, ascending input.
    pub ramp: &'static [(f32, f32)],
    /// Hue (degrees) and saturation of the design's neutrals.
    pub tint: (f32, f32),
    /// Classic key colours -> design key colours.
    pub accent: Color,
    pub highlight: Color,
    pub mute: Color,
    /// Text: the design's text colour and the surface it is read on (dimmer classic text moves toward it).
    pub text: Color,
    pub text_bg: Color,
}

/// Classic text and its toolbar background (the reference for `DesignMap::text_of`).
const CLASSIC_TEXT_L: f32 = 0.85;
const CLASSIC_BG_L: f32 = 0.19;

impl DesignMap {
    fn ramp_l(&self, l: f32) -> f32 {
        let r = self.ramp;
        if l <= r[0].0 {
            return r[0].1;
        }
        for w in r.windows(2) {
            let ((a, fa), (b, fb)) = (w[0], w[1]);
            if l <= b {
                let t = if b > a { (l - a) / (b - a) } else { 1.0 };
                return fa + (fb - fa) * t;
            }
        }
        r[r.len() - 1].1
    }

    /// A classic surface colour in this design: lightness through the ramp, neutrals take the design's tint;
    /// clearly coloured surfaces keep their hue with reduced saturation.
    pub fn surface(&self, c: Color) -> Color {
        let (h, s, l) = c.hsl();
        let l2 = self.ramp_l(l).clamp(0.0, 1.0);
        let (th, ts) = self.tint;
        // Coloured = visible chroma (HSL saturation overrates the stock look's blue-tinted dark greys).
        let chroma = f32::from(c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b)) / 255.0;
        let (h2, s2) = if chroma > 0.09 { (h, (s * 0.6).max(ts)) } else { (th, ts) };
        Color::from_hsl_pub(h2, s2.clamp(0.0, 1.0), l2, c.a)
    }

    pub fn accent_of(&self, c: Color) -> Color {
        fl::rekey(c, classic_keys().selected, self.accent)
    }
    pub fn highlight_of(&self, c: Color) -> Color {
        fl::rekey(c, classic_keys().highlight, self.highlight)
    }
    pub fn mute_of(&self, c: Color) -> Color {
        fl::rekey(c, classic_keys().mute, self.mute)
    }

    /// A classic text colour: its position between the classic background and text is kept between the
    /// design's text background and text colour (so dim text stays dim).
    pub fn text_of(&self, c: Color) -> Color {
        let (_, s, l) = c.hsl();
        let t = ((l - CLASSIC_BG_L) / (CLASSIC_TEXT_L - CLASSIC_BG_L)).clamp(-0.2, 1.25);
        let (th, ts, tl) = self.text.hsl();
        let bl = self.text_bg.hsl().2;
        let l2 = (bl + (tl - bl) * t).clamp(0.0, 1.0);
        Color::from_hsl_pub(th, if s > 0.25 { s * 0.6 } else { ts }, l2, c.a)
    }
}

/// Key colours of the stock look (Classic was measured with them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keys {
    pub selected: Color,
    pub highlight: Color,
    pub text: Color,
    pub mute: Color,
}

pub fn classic_keys() -> Keys {
    let d = FlTheme::dark();
    Keys {
        selected: d.selected.unwrap_or(Color::rgb(0xa8e44a)),
        highlight: d.highlight.unwrap_or(Color::rgb(0xfb9244)),
        text: d.text_color.unwrap_or(Color::rgb(0xc9d0d3)),
        mute: d.mute.unwrap_or(Color::rgb(0x78d008)),
    }
}

/// The ONIRIQUE brand palette, "Nuit & Braise": a night of near-neutral greys told apart by their lightness, bone
/// silk-screen, and ember kept for what is lit or chosen. (The module keeps the name the code it comes from gives it.)
pub mod lemon {
    use crate::Color;
    /// Ember: "on" controls, selection, notes, lit steps.
    pub const MAIN: Color = Color::rgb(0xe5384a);
    /// Hot ember: the bright top of lit controls, hover on lit controls.
    pub const HIGHLIGHT: Color = Color::rgb(0xff8e9a);
    /// The front panel (toolbar).
    pub const DARK: Color = Color::rgb(0x2e2a2b);
    /// Raised metal: faces on hover, hairlines, knob tracks.
    pub const DARK_HIGHLIGHT: Color = Color::rgb(0x554d4f);
    /// Ember gone dark: unlit LEDs, the row chosen in a list.
    pub const COLORED_DARK: Color = Color::rgb(0x541620);
    /// Ink on ember.
    pub const INK: Color = Color::rgb(0x1f0508);
    /// A lit control: smoked glass with the ember behind it, and the ink on it.
    pub const LIT_TOP: Color = Color::rgb(0x8a1526);
    pub const LIT_BOTTOM: Color = Color::rgb(0x560b17);
    pub const LIT_INK: Color = Color::rgb(0xffd2d6);
    /// Deep ember: edges of lit controls.
    pub const DEEP: Color = Color::rgb(0xb8203a);
    /// Silk-screen on the panel.
    pub const TEXT: Color = Color::rgb(0xf4eeec);
}

/// Classic lightness -> this skin's: Classic's toolbar (0.19) lands on DARK, its 0.33 raised greys on DARK_HIGHLIGHT.
const LEMON_RAMP: &[(f32, f32)] = &[
    (0.0, 0.030),
    (0.03, 0.050),
    (0.06, 0.075),
    (0.10, 0.098),
    (0.13, 0.120),
    (0.155, 0.140),
    (0.19, 0.172),
    (0.23, 0.210),
    (0.27, 0.245),
    (0.33, 0.315),
    (0.5, 0.500),
    (0.8, 0.820),
    (1.0, 1.000),
];

fn map_of(d: Design) -> Option<DesignMap> {// This code is a part of L e m o n S t u d i o.
    match d {
        Design::Citrus => None,
        Design::Lemon => Some(DesignMap {
            ramp: LEMON_RAMP,
            tint: (345.0, 0.045),
            accent: lemon::MAIN,
            highlight: lemon::MAIN,
            mute: lemon::MAIN,
            text: lemon::TEXT,
            text_bg: lemon::DARK,
        }),
    }
}

/// Tokens a design sets outright (the ones the role map can't get right: signal colours, notes, keys, steps).
fn overrides(d: Design) -> Vec<(&'static str, Color)> {
    let c = Color::rgb;
    use lemon::*;
    match d {
        Design::Citrus => vec![],
        Design::Lemon => vec![
            ("toolbar", DARK),
            ("toolbar_line", c(0x1c191a)),
            ("toolbar_edge", c(0x403a3c)),
            ("sunken", c(0x211e1f)),
            ("sunken_dark", c(0x171415)),
            ("time_panel", c(0x171415)),
            ("menu_panel", c(0x353031)),
            ("menu_text", TEXT),
            ("news_panel", c(0x353031)),
            ("button", c(0x403a3c)),
            ("button_hi", c(0x4d4648)),
            ("glyph", c(0xeae2e0)),
            ("glyph_dim", c(0xa09593)),
            ("text", TEXT),
            ("text_dim", c(0xbdb2b0)),
            ("text_faint", c(0xa89d9b)),
            ("on_top", LIT_TOP),
            ("on_bottom", LIT_BOTTOM),
            ("on_glyph", LIT_INK),
            ("pill", MAIN),
            ("pill_text", c(0xfffafa)),
            ("record", c(0xff5a68)),
            ("tempo_box", c(0x211e1f)),
            ("accent", MAIN),
            ("accent_dim", COLORED_DARK),
            ("workspace", c(0x1c191a)),
            ("watermark", c(0x242021)),
            ("version_text", c(0x6f6564)),
            ("browser_title", c(0x353031)),
            ("browser_tabs", c(0x211e1f)),
            ("browser_tab_outline", MAIN),
            ("browser_list", c(0x171415)),
            ("browser_row_hi", c(0x352f31)),
            ("browser_folder", c(0xddd3d1)),
            ("browser_footer", c(0x211e1f)),
            ("browser_search", MAIN),
            ("cat_project", MAIN),
            ("cat_recent", c(0xd9b48a)),
            ("cat_plugin_db", c(0xa9b4c4)),
            ("cat_plugin_presets", c(0xd79aa6)),
            ("cat_channel_presets", c(0xb79ab8)),
            ("cat_mixer_presets", c(0x9aa3b8)),
            ("splitter", c(0x1c191a)),
            ("splitter_dark", c(0x131011)),
            ("window_title", c(0x353031)),
            ("window_title_float", c(0x353031)),
            ("window_title_hi", c(0x403a3c)),
            ("window_body", c(0x292526)),
            ("window_border", c(0x0f0d0e)),
            ("picker", c(0x211e1f)),
            ("track_header", c(0x363132)),
            ("overview", c(0x5a5254)),
            ("ruler", c(0x171415)),
            ("ruler_text", c(0xc0b5b3)),
            ("grid", c(0x252122)),
            ("grid_alt", c(0x2b2728)),
            ("grid_gap", c(0x181516)),
            ("grid_bar", c(0x0d0b0c)),
            ("scrollbar", c(0x211e1f)),
            ("playhead", c(0xffecee)),
            ("mixer_bg", c(0x1c191a)),
            ("mixer_strip", c(0x292526)),
            ("mixer_strip_dark", c(0x1c191a)),
            ("mixer_panel", c(0x312c2d)),
            ("slot", c(0x211e1f)),
            ("slot_text", c(0x8f8482)),
            ("slot_text_used", c(0xeae2e0)),
            ("fader_handle", c(0x5c5456)),
            ("meter_low", c(0xcdbfbb)),
            ("meter_high", c(0xf2a65a)),
            ("meter_clip", c(0xff3b4e)),
            ("rack_row_box", c(0x353031)),
            ("name_button", c(0x453f41)),
            ("name_button_sel", c(0x5a5254)),
            ("name_text", c(0xf0e8e6)),
            ("rack_inset", c(0x2e2a2b)),
            ("rack_inset_border", c(0x1c191a)),
            ("rack_control_border", c(0x171415)),
            ("step_a", c(0x4e484a)),
            ("step_b", c(0x623d43)),
            ("step_dim_a", c(0x383334)),
            ("step_dim_b", c(0x3e2f32)),
            ("step_dim_border", c(0x292526)),
            ("step_on", c(0xff6674)),
            ("add_hover", MAIN),
            ("menu_drop", c(0x2e2a2b)),
            ("menu_drop_hi", c(0x7a1626)),
            ("menu_drop_text", TEXT),
            ("menu_drop_disabled", c(0x8f8482)),
            ("menu_pop", c(0x2e2a2b)),
            ("menu_pop_border", c(0x0f0d0e)),
            ("menu_pop_hi", c(0x7a1626)),
            ("menu_pop_text", TEXT),
            ("menu_pop_shortcut", c(0xbdb2b0)),
            ("menu_pop_dim", c(0x8f8482)),
            ("menu_pop_head", c(0x211e1f)),
            ("menu_pop_head_text", c(0xa89d9b)),
            ("clip", c(0x9a4650)),
            ("pr_row", c(0x2b2728)),
            ("pr_row_black", c(0x211e1f)),
            ("pr_row_sel", c(0x372b2e)),
            ("pr_row_black_sel", c(0x2b2225)),
            ("pr_bar", c(0x0d0b0c)),
            ("note_top", MAIN),
            ("note_bottom", c(0xcb2d3e)),
            ("note_rim", c(0x6e0a18)),
            ("note_text", INK),
            ("note_sel_top", c(0xffecee)),
            ("note_sel_bottom", c(0xffd2d6)),
            ("note_sel_rim", INK),
            ("note_sel_text", INK),
            ("key_white", c(0xe7ddd6)),
            ("key_white_left", c(0xcbbfb8)),
            ("key_black", c(0x2e2a2b)),
            ("key_black_left", c(0x1c191a)),
            ("key_c", c(0xd8ccc5)),
            ("key_label", c(0x6e0a18)),
            ("key_lit", HIGHLIGHT),
            ("key_lit_left", MAIN),
            ("key_lit_edge", DEEP),
            ("key_black_lit", MAIN),
            ("key_black_lit_left", c(0x8a2230)),
            ("velocity", MAIN),
            ("velocity_dot", c(0x1f0508)),
        ],
    }
}

/// The palette of skin `design` coloured by `theme` (a `.flstheme`). The stock Dark theme (whatever its options), or
/// none, leaves a skin its own colours: Citrus the measured look, Lemon the brand palette; any other theme colours
/// Citrus through `fl::palette` and is laid over Lemon's colours by a `Retint`. The theme's workspace picture goes with
/// it on either skin, also where it keeps the skin's own colours (spec: ui/flstheme.md §3).
/// The interface Lune's surfaces: blue-grey steel, near-black wells, and menus of light steel with dark text.
fn lune(p: &mut Palette, tone: crate::tone::Tone) {
    p.lune = Some(tone);
    for (name, hex) in [
        ("toolbar", 0x2b3439),
        ("toolbar_line", 0x1b2125),
        ("toolbar_edge", 0x4b5054),
        ("sunken", 0x262e31),
        ("sunken_dark", 0x1c2125),
        ("workspace", 0x1f2326),
        ("watermark", 0x2a2f33),
        ("version_text", 0x6a7276),
        ("browser_title", 0x4b5054),
        ("browser_tabs", 0x303437),
        ("browser_list", 0x23282b),
        ("browser_row_hi", 0x3f5566),
        ("browser_footer", 0x303437),
        ("splitter", 0x303437),
        ("splitter_dark", 0x0e1011),
        ("window_title", 0x3f4448),
        ("window_title_float", 0x3f4448),
        ("window_title_hi", 0x565c60),
        ("window_body", 0x363b3f),
        ("window_border", 0x0e1011),
        ("picker", 0x303437),
        ("track_header", 0x363b3f),
        ("overview", 0x5b6266),
        ("ruler", 0x323337),
        ("ruler_text", 0xc9ced1),
        ("grid", 0x1f2326),
        ("grid_alt", 0x222629),
        ("grid_gap", 0x15181a),
        ("grid_bar", 0x0d0f10),
        ("scrollbar", 0x242529),
        ("playhead", 0xffffff),
        ("mixer_bg", 0x303437),
        ("mixer_strip", 0x474c50),
        ("mixer_strip_dark", 0x363b3f),
        ("mixer_panel", 0x474c50),
        ("slot", 0x3c3c3c),
        ("rack_inset", 0x343a3e),
        ("rack_inset_border", 0x1c2125),
        ("rack_control_border", 0x15181a),
        ("rack_row_box", 0x262e31),
        ("name_button", 0x474c50),
        ("name_button_sel", 0x676e72),
        ("name_text", 0xf2f4f5),
        ("menu_drop", 0xa9b0b5),
        ("menu_drop_hi", 0xe2e7ea),
        ("menu_drop_text", 0x101213),
        ("menu_drop_disabled", 0x4f575c),
        ("menu_pop", 0xa9b0b5),
        ("menu_pop_border", 0x3a3f43),
        ("menu_pop_hi", 0xe2e7ea),
        ("menu_pop_text", 0x101213),
        ("menu_pop_shortcut", 0x24292c),
        ("menu_pop_dim", 0x4f575c),
        ("on_top", 0x6b4f17),
        ("on_bottom", 0x5a4213),
        ("on_glyph", 0xffd060),
        ("pill_text", 0x14171a),
        ("menu_pop_head", 0x959da2),
        ("menu_pop_head_text", 0x14506f),
        ("pr_row", 0x262a2d),
        ("pr_row_black", 0x1f2326),
        ("pr_row_sel", 0x2e3438),
        ("pr_row_black_sel", 0x262b2f),
        ("pr_bar", 0x0d0f10),
        ("note_top", 0x62b0ff),
        ("note_bottom", 0x4a96e6),
        ("note_rim", 0x1a3f66),
        ("note_text", 0x0c1a28),
        ("key_white", 0xe4e7e9),
        ("key_white_left", 0xc4c8cb),
        ("key_black", 0x2b2e30),
        ("key_black_left", 0x1a1c1d),
        ("key_c", 0xcfd3d6),
        ("key_label", 0x3c4a54),
        ("velocity", 0x62b0ff),
    ] {
        if let Some(c) = p.get_mut(name) {
            *c = tone.apply(Color::rgb(hex));
        }
    }
}

pub fn palette(design: Design, theme: Option<&FlTheme>) -> Palette {
    let mut p = skin_palette(design, theme);
    p.wallpaper = theme.and_then(fl::wallpaper);
    if let Some(t) = theme.filter(|t| t.square) {
        p.style = Style { radius: 3.0, radius_small: 2.0, radius_panel: 4.0, ..p.style };
        lune(&mut p, crate::tone::Tone::of(&t.surface));
    }
    p
}

fn skin_palette(design: Design, theme: Option<&FlTheme>) -> Palette {
    // The Lemon and Citrus themes (`skin_text`): the Lemon theme on Citrus is Lemon's colours with Citrus's shapes; the
    // Citrus theme on Lemon is the stock Dark theme laid over Lemon (stock Dark without the key counts as Lemon's own);
    // Citrus with the Citrus theme is the stock Dark theme, as usual.
    match (design, theme.and_then(|t| t.colors)) {
        (Design::Lemon, Some(Design::Lemon)) => return palette(design, None),
        (Design::Citrus, Some(Design::Lemon)) => {
            let mut p = palette(Design::Lemon, None);
            p.style = Design::Citrus.style();
            return p;
        }
        (Design::Lemon, Some(Design::Citrus)) => {
            let mut p = palette(Design::Lemon, None);
            retint(&mut p, &FlTheme { colors: None, ..theme.expect("a theme").clone() });
            return p;
        }
        // An ONIRIQUE theme is the brand colours moved to its own, the same on either skin's shapes.
        (_, None) if theme.is_some_and(|t| t.onirique) => {
            let mut p = palette(Design::Lemon, None);
            retint(&mut p, theme.expect("a theme"));
            p.style = design.style();
            return p;
        }
        _ => {}
    }
    let Some(map) = map_of(design) else {
        return match theme {
            Some(th) => fl::palette(th),
            None => Palette::default(),
        };
    };
    let classic = Palette::default();
    let mut p = classic.clone();
    for name in Palette::NAMES {
        let c = classic.get(name).expect("token");
        let v = match fl::role(name) {
            fl::Role::Surface | fl::Role::StepEven | fl::Role::StepOdd | fl::Role::Fixed => map.surface(c),
            fl::Role::Accent => map.accent_of(c),
            fl::Role::Highlight => map.highlight_of(c),
            fl::Role::Text => map.text_of(c),
            fl::Role::Mute => map.mute_of(c),
        };
        *p.get_mut(name).expect("token") = v;
    }
    for (name, c) in overrides(design) {
        if let Some(slot) = p.get_mut(name) {
            *slot = c;
        }
    }
    p.xf = fl::Xform { design: Some(map), ..fl::Xform::default() };
    p.style = design.style();
    if let Some(th) = theme.filter(|t| !t.is_stock()) {
        retint(&mut p, th);
    }
    p
}

/// FL's base palette toolbar (spec: ui/flstheme.md §5): its slight blue tint is what a theme's Hue and Saturation turn.
const BASE_TINT: Color = Color::rgb(0x434c51);

/// A theme laid over a skin's own colours: the theme's surface adjustment tints and lights the skin's greys (read as
/// stock Dark surfaces, given FL's base tint), its selection / highlight / mute colours take the place of the skin's
/// key colour, and its text colour the skin's text, keeping each text's place between the skin's background and text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Retint {
    /// The theme's surface adjustment.
    pub surface: fl::Surface,
    /// The skin's key colour (Lemon: Main) and the theme's keys (`None` = keep the skin's).
    pub key: Color,
    pub accent: Option<Color>,
    pub highlight: Option<Color>,
    pub mute: Option<Color>,
    /// (text, background) of the skin, and of the theme.
    pub text_from: (Color, Color),
    pub text_to: (Color, Color),
}

impl Retint {
    /// `th` over the Lemon skin.
    pub fn lemon(th: &FlTheme) -> Retint {
        let mut r = Retint {
            surface: th.surface,
            key: lemon::MAIN,
            accent: th.selected,
            highlight: th.highlight,
            mute: th.mute,
            text_from: (lemon::TEXT, lemon::DARK),
            text_to: (lemon::TEXT, lemon::DARK),
        };
        let bg = r.surface(lemon::DARK);
        let text = th.text_color.unwrap_or(if bg.hsl().2 > 0.5 { Color::rgb(0x1e1e1e) } else { lemon::TEXT });
        r.text_to = (fl::readable(text, bg, 0.38), bg);
        r
    }

    pub fn surface(&self, c: Color) -> Color {
        let l = fl::DARK.invert(c).hsl().2;
        let (h, s, _) = BASE_TINT.hsl();
        let (h2, s2, l2) = self.surface.apply(Color::from_hsl_pub(h, s, l, c.a)).hsl();
        // A coloured surface (Lemon's lemon-tinted wells and hovers) takes the theme's selection hue.
        let chroma = f32::from(c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b)) / 255.0;
        let (h2, s2) = if chroma > 0.09 {
            let (kh, ks, _) = self.accent(c).hsl();
            (kh, ks.min(c.hsl().1))
        } else {
            (h2, s2)
        };
        Color::from_hsl_pub(h2, s2, l2, c.a)
    }

    fn key(&self, c: Color, to: Option<Color>) -> Color {
        to.map_or(c, |t| fl::rekey(c, self.key, t))
    }
    pub fn accent(&self, c: Color) -> Color {
        self.key(c, self.accent)
    }
    pub fn highlight(&self, c: Color) -> Color {
        self.key(c, self.highlight)
    }
    pub fn mute(&self, c: Color) -> Color {
        self.key(c, self.mute)
    }

    pub fn text(&self, c: Color) -> Color {
        let (_, s, l) = c.hsl();
        let ((ft, fb), (tt, tb)) = (self.text_from, self.text_to);
        let (fl_, bl) = (ft.hsl().2, fb.hsl().2);
        let t = if (fl_ - bl).abs() > 1e-3 { ((l - bl) / (fl_ - bl)).clamp(-0.2, 1.25) } else { 1.0 };
        // Between the two colours themselves: the saturation of a near-white text would colour its dimmer shades.
        let mid = tb.mix(tt, t);
        if s <= 0.25 {
            return mid.with_alpha(c.a);
        }
        Color::from_hsl_pub(tt.hsl().0, s * 0.6, mid.hsl().2, c.a)
    }
}

/// A skin's own colours as theme text: where Settings ▸ Theme ▸ Adjustments start with no theme applied. Citrus: the
/// stock Dark theme. Lemon: the stock Dark surface with saturation at its lowest (Lemon's neutral greys), Lemon's Main
/// as selection, highlight and mute, Lemon's text, and no step colours, so it colours Lemon as Lemon is (spec:
/// ui/theme-presets.md §C).
pub fn default_text(d: Design) -> String {
    match d {
        Design::Citrus => fl::DARK_TEXT.to_string(),
        Design::Lemon => {
            let v = |key: &str, c: Color| format!("{key}={}\n", fl::colour_value(key, c));
            format!(
                "Hue=0\nSaturation=-256\nLightness=-153\nContrast=-8\nText=0\n{}{}{}{}BackMode=2\n",
                v("Selected", lemon::MAIN),
                v("Highlight", lemon::MAIN),
                v("Mute", lemon::MAIN),
                v("TextColor", lemon::TEXT)
            )
        }
    }
}

/// The Lemon and Citrus themes (Settings ▸ Theme ▸ Themes): skin `d`'s own colours as a theme file, marked with
/// `fl::COLORS_KEY` so either skin draws them exactly (spec: ui/theme-presets.md §B). The rest of the file is
/// `default_text(d)`, which is what FL reads.
pub fn skin_text(d: Design) -> String {
    format!("{}{}={}\n", default_text(d), fl::COLORS_KEY, d.name())
}

/// Lemon's palette `p` coloured by `th` (see `Retint`). Step faces are the theme's own (as Citrus draws them); the
/// fixed tokens drawn in the lemon key colour (lit steps, notes, key labels, the default clip, the project category)
/// follow the theme's selection colour; then what the theme colours directly (`fl::finish`).
fn retint(p: &mut Palette, th: &FlTheme) {
    let r = Retint::lemon(th);
    let citrus = fl::palette(th);
    let skin = p.clone();
    for name in Palette::NAMES {
        let c = skin.get(name).expect("token");
        let v = match fl::role(name) {
            fl::Role::Surface => r.surface(c),
            fl::Role::Accent => r.accent(c),
            fl::Role::Highlight => r.highlight(c),
            fl::Role::Text => r.text(c),
            fl::Role::Mute => r.mute(c),
            // A theme without step colours leaves the skin's own step faces (only re-greyed like its surfaces).
            fl::Role::StepEven if th.step_even.is_none() => r.surface(c),
            fl::Role::StepOdd if th.step_odd.is_none() => r.surface(c),
            fl::Role::StepEven | fl::Role::StepOdd => citrus.get(name).expect("token"),
            fl::Role::Fixed => match *name {
                "step_on" | "note_top" | "note_bottom" | "note_rim" | "note_text" | "note_sel_top" | "note_sel_bottom"
                | "note_sel_rim" | "note_sel_text" | "key_label" | "clip" | "cat_project" | "velocity" | "velocity_dot" => r.accent(c),
                _ => c,
            },
        };
        *p.get_mut(name).expect("token") = v;
    }
    fl::finish(p, th, skin.note_top, true);
    // The pill's ink on a light highlight; on light surfaces, the meters and the categories dark enough to be read.
    if p.pill.hsl().2 > 0.62 {
        p.pill_text = lemon::INK;
    }
    if p.mixer_strip_dark.hsl().2 > 0.5 {
        (p.meter_low, p.meter_high, p.meter_clip) = (p.meter_low.shade(-0.55), p.meter_high.shade(-0.3), p.meter_clip.shade(-0.2));
        for name in ["cat_recent", "cat_plugin_db", "cat_plugin_presets", "cat_channel_presets", "cat_mixer_presets"] {
            let c = p.get_mut(name).expect("token");
            *c = c.shade(-0.35);
        }
    }
    p.xf.retint = Some(r);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        (a.hsl().2 - b.hsl().2).abs()
    }

    /// Adjustments start from the skin's own colours as a theme: Citrus's is the stock Dark theme; Lemon's colours
    /// Lemon as it is (within rounding), so the first knob turn changes only what it turns.
    #[test]
    fn default_text_is_the_skins_own_colours() {
        assert!(FlTheme::parse(&default_text(Design::Citrus)).is_stock());
        let own = palette(Design::Lemon, None);
        let th = FlTheme::parse(&default_text(Design::Lemon));
        assert!(!th.is_stock());
        let p = palette(Design::Lemon, Some(&th));
        let worst = Palette::NAMES
            .iter()
            .map(|n| {
                let (a, b) = (own.get(n).unwrap(), p.get(n).unwrap());
                let d = [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b)].into_iter().max().unwrap();
                (d, *n)
            })
            .max()
            .unwrap();
        assert!(worst.0 <= 12, "{worst:?}");
        assert_eq!(p.a(0x2d7cd0), own.a(0x2d7cd0), "accents stay Lemon's Main");
    }

    #[test]
    fn classic_is_unchanged() {
        assert_eq!(palette(Design::Citrus, None), Palette::default());
        let th = FlTheme::parse("Hue=120\nSaturation=60\nLightness=-90\nContrast=0\nSelected=16744576\n");
        assert_eq!(palette(Design::Citrus, Some(&th)), fl::palette(&th));
    }

    #[test]
    fn lemon_uses_the_brand_colours() {
        let p = palette(Design::Lemon, None);
        assert!(p.style.lemon());
        assert_eq!(p.toolbar, lemon::DARK);
        assert_eq!(p.pill, lemon::MAIN);
        assert_eq!(p.on_glyph, lemon::LIT_INK);
        // Role-mapped literals follow the design: Classic's raised grey lands on the dark highlight, near neutral;
        // orange highlights on ember.
        let g = p.s(0x505355);
        assert!(g.r.abs_diff(lemon::DARK_HIGHLIGHT.r) <= 6 && g.r.abs_diff(g.g) <= 8, "{g}");
        let (h, s, _) = p.h(0xfb9244).hsl();
        assert!((h - lemon::MAIN.hsl().0).abs() < 4.0 && s > 0.7, "{}", p.h(0xfb9244));
        assert_eq!(p.a(0xa8e44a), lemon::MAIN);
    }

    /// Contrast ratio of two opaque colours (WCAG 2).
    fn ratio(a: Color, b: Color) -> f32 {
        let l = |c: Color| {
            let f = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        let (x, y) = (l(a) + 0.05, l(b) + 0.05);
        x.max(y) / x.min(y)
    }

    /// The brand colours and the ONIRIQUE themes read easily, on both skins: text at 7:1, second-rank text at 4.5:1,
    /// the rest at 3:1, and the surfaces that touch are told apart.
    #[test]
    fn the_onirique_colours_are_readable() {
        let mut bad = Vec::new();
        let themes: Vec<(&str, FlTheme)> = crate::presets::PRESETS[..crate::presets::OWN].iter().map(|(n, t)| (*n, FlTheme::parse(t))).collect();
        let mut looks = vec![("own".to_string(), palette(Design::Lemon, None))];
        for (n, t) in &themes {
            looks.extend(Design::ALL.map(|d| (format!("{n} {}", d.name()), palette(d, Some(t)))));
        }
        for (name, p) in &looks {
            let mut need = |what: &str, fg: Color, bg: Color, least: f32| {
                let r = ratio(fg, bg);
                if r < least {
                    bad.push(format!("{name}: {what} {fg} on {bg}: {r:.1} < {least}"));
                }
            };
            need("text", p.text, p.window_title, 7.0);
            need("menu", p.menu_text, p.menu_panel, 7.0);
            need("popup", p.menu_pop_text, p.menu_pop, 7.0);
            need("popup hovered", p.menu_pop_text, p.menu_pop_hi, 4.5);
            need("glyph", p.glyph, p.toolbar, 7.0);
            need("channel", p.name_text, p.name_button, 7.0);
            need("folder", p.browser_folder, p.browser_list, 7.0);
            need("slot used", p.slot_text_used, p.slot, 7.0);
            need("dim", p.text_dim, p.window_title, 4.5);
            need("ruler", p.ruler_text, p.ruler, 4.5);
            need("track name", p.text_faint, p.track_header, 4.5);
            need("shortcut", p.menu_pop_shortcut, p.menu_pop, 4.5);
            need("lit", p.on_glyph, p.on_top, 4.5);
            need("lit", p.on_glyph, p.on_bottom, 4.5);
            need("pill", p.pill_text, p.pill, 3.0);
            need("disabled", p.menu_pop_dim, p.menu_pop, 3.0);
            need("slot", p.slot_text, p.slot, 3.0);
            need("accent", p.accent, p.toolbar, 3.0);
            need("step", p.step_on, p.step_a, 2.0);
            need("step", p.step_on, p.step_b, 2.0);
            need("bar line", p.grid_bar, p.grid, 1.15);
            need("header on grid", p.track_header, p.grid_gap, 1.25);
            need("button", p.button, p.toolbar, 1.1);
            need("category", p.cat_plugin_db, p.browser_list, 4.5);
            need("steps apart", p.step_a, p.rack_inset, 1.3);
            need("meter", p.meter_low, p.mixer_strip_dark, 3.0);
        }
        assert!(bad.is_empty(), "{}\n{}", bad.len(), bad.join("\n"));
        let p = &looks[0].1;
        for (fg, bg) in [(p.note_text, p.note_top), (p.note_sel_text, p.note_sel_top), (p.note_top, p.pr_row)] {
            assert!(ratio(fg, bg) >= 3.0, "{fg} on {bg}");
        }
    }

    /// A theme colours the Lemon skin (spec: ui/theme-presets.md "Skins"): Lemon's shapes stay, the theme's
    /// selection replaces Main, its surfaces are light where Citrus's clearly are, and text stays readable on them.
    #[test]
    fn themes_colour_lemon() {
        for (name, text) in crate::presets::PRESETS {
            let th = FlTheme::parse(text);
            let p = palette(Design::Lemon, Some(&th));
            assert!(p.style.lemon(), "{name}");
            assert_eq!(p.accent, th.selected.unwrap(), "{name}");
            assert_eq!(p.a(0xa8e44a), th.selected.unwrap(), "{name}");
            let citrus = palette(Design::Citrus, Some(&th));
            // Light where Citrus is clearly light, dark where it is clearly dark (a mid-grey theme may sit either side).
            let (l, cl) = (p.toolbar.hsl().2, citrus.toolbar.hsl().2);
            assert!(!(cl > 0.6 && l <= 0.5) && !(cl < 0.4 && l >= 0.5), "{name}: light like Citrus ({l} vs {cl})");
            for (fg, bg) in [(p.text, p.window_title), (p.glyph, p.toolbar), (p.menu_text, p.menu_panel), (p.name_text, p.name_button)] {
                assert!(contrast(fg, bg) >= 0.3, "{name}: {fg} on {bg}");
            }
        }
    }

    #[test]
    fn names_round_trip() {
        for d in Design::ALL {
            assert_eq!(Design::parse(d.name()), Some(d));
        }
        assert_eq!(Design::Lemon.next(), Design::Citrus);
        assert_eq!(Design::parse("Classic"), Some(Design::Citrus));
    }
}
