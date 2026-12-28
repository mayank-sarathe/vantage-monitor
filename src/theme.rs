//! Design tokens: the one place colours live.
//!
//! Both the GTK stylesheet (`theme.css`, through `@define-color`) and the cairo charts read
//! from the same two palettes, so a chart can never drift from the widgets around it.
//! Light is the base; dark is its own set of values, not an inversion.

use std::cell::Cell;

/// The stylesheet. It names colours only through the `vt_*` tokens defined below.
pub const CSS: &str = include_str!("theme.css");

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
    /// Components in 0..1, for cairo.
    pub fn f(self) -> (f64, f64, f64) {
        (self.0 as f64 / 255.0, self.1 as f64 / 255.0, self.2 as f64 / 255.0)
    }
}

pub struct Palette {
    /// The window behind everything.
    pub canvas: Rgb,
    /// Cards and tables.
    pub surface: Rgb,
    /// Popovers, group headers: one step above a surface.
    pub raised: Rgb,
    /// Quiet fills: search field, neutral buttons, chips.
    pub pill: Rgb,
    pub ink: Rgb,
    pub mute: Rgb,
    /// Hairlines.
    pub outline: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
    pub on_danger: Rgb,
    /// How strongly the accent tints a selected item.
    pub select_alpha: f64,
}

pub const LIGHT: Palette = Palette {
    canvas: Rgb(0xF4, 0xF5, 0xFA),
    surface: Rgb(0xFF, 0xFF, 0xFF),
    raised: Rgb(0xFB, 0xFC, 0xFE),
    pill: Rgb(0xED, 0xF0, 0xF6),
    ink: Rgb(0x1C, 0x20, 0x30),
    mute: Rgb(0x4F, 0x57, 0x6C),
    outline: Rgb(0xE1, 0xE4, 0xEE),
    accent: Rgb(0x1F, 0x5F, 0xE0),
    on_accent: Rgb(0xFF, 0xFF, 0xFF),
    ok: Rgb(0x17, 0x7A, 0x36),
    warn: Rgb(0x95, 0x52, 0x00),
    danger: Rgb(0xC5, 0x38, 0x2F),
    on_danger: Rgb(0xFF, 0xFF, 0xFF),
    select_alpha: 0.16,
};

pub const DARK: Palette = Palette {
    canvas: Rgb(0x14, 0x16, 0x1D),
    surface: Rgb(0x1D, 0x20, 0x29),
    raised: Rgb(0x27, 0x2D, 0x39),
    pill: Rgb(0x2B, 0x32, 0x40),
    ink: Rgb(0xEC, 0xEE, 0xF6),
    mute: Rgb(0xB4, 0xBB, 0xCF),
    outline: Rgb(0x2C, 0x30, 0x40),
    accent: Rgb(0x6E, 0xA0, 0xFF),
    on_accent: Rgb(0x0B, 0x10, 0x20),
    ok: Rgb(0x4C, 0xC3, 0x8A),
    warn: Rgb(0xFF, 0xB4, 0x54),
    danger: Rgb(0xFF, 0x7B, 0x72),
    on_danger: Rgb(0x0B, 0x10, 0x20),
    select_alpha: 0.24,
};

thread_local! {
    static IS_DARK: Cell<bool> = const { Cell::new(false) };
}

/// Records which palette is showing. Call it whenever the theme changes.
pub fn set_dark(dark: bool) {
    IS_DARK.with(|d| d.set(dark));
}

/// The palette that is showing now. Drawing code reads its colours from here.
pub fn current() -> &'static Palette {
    if IS_DARK.with(|d| d.get()) {
        &DARK
    } else {
        &LIGHT
    }
}

/// The palette as `@define-color` lines: Vantage's own `vt_*` tokens, plus libadwaita's
/// named colours so stock widgets (menus, dialogs, switches) match.
pub fn define_colors(p: &Palette) -> String {
    let (ar, ag, ab) = (p.accent.0, p.accent.1, p.accent.2);
    let own = [
        ("vt_canvas", p.canvas),
        ("vt_surface", p.surface),
        ("vt_raised", p.raised),
        ("vt_pill", p.pill),
        ("vt_ink", p.ink),
        ("vt_mute", p.mute),
        ("vt_outline", p.outline),
        ("vt_accent", p.accent),
        ("vt_on_accent", p.on_accent),
        ("vt_ok", p.ok),
        ("vt_warn", p.warn),
        ("vt_danger", p.danger),
    ];
    let adw = [
        ("window_bg_color", p.canvas),
        ("window_fg_color", p.ink),
        ("view_bg_color", p.canvas),
        ("view_fg_color", p.ink),
        ("headerbar_bg_color", p.canvas),
        ("headerbar_fg_color", p.ink),
        ("headerbar_backdrop_color", p.canvas),
        ("headerbar_border_color", p.ink),
        ("sidebar_bg_color", p.canvas),
        ("sidebar_fg_color", p.ink),
        ("sidebar_backdrop_color", p.canvas),
        ("card_bg_color", p.surface),
        ("card_fg_color", p.ink),
        ("popover_bg_color", p.raised),
        ("popover_fg_color", p.ink),
        ("dialog_bg_color", p.surface),
        ("dialog_fg_color", p.ink),
        ("accent_bg_color", p.accent),
        ("accent_fg_color", p.on_accent),
        ("accent_color", p.accent),
        ("destructive_color", p.danger),
        ("destructive_bg_color", p.danger),
        ("destructive_fg_color", p.on_danger),
        ("success_color", p.ok),
        ("warning_color", p.warn),
        ("error_color", p.danger),
    ];
    let mut out = String::new();
    for (name, c) in own.iter().chain(adw.iter()) {
        out.push_str(&format!("@define-color {name} {};\n", c.hex()));
    }
    out.push_str(&format!("@define-color vt_select rgba({ar},{ag},{ab},{});\n", p.select_alpha));
    out.push_str("@define-color headerbar_shade_color rgba(0,0,0,0);\n@define-color sidebar_shade_color rgba(0,0,0,0);\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `@vt_*` name the stylesheet uses must be defined by the palette.
    #[test]
    fn stylesheet_uses_only_defined_tokens() {
        let defs = define_colors(&LIGHT);
        let mut rest = CSS;
        while let Some(i) = rest.find("@vt_") {
            let name: String = rest[i + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            assert!(defs.contains(&format!("@define-color {name} ")), "theme.css uses @{name}, which no palette defines");
            rest = &rest[i + 1 + name.len()..];
        }
    }

    /// Colours belong in the palettes, never in the stylesheet.
    #[test]
    fn stylesheet_has_no_raw_colours() {
        let b = CSS.as_bytes();
        for i in 0..b.len() {
            if b[i] == b'#' && b.len() > i + 6 && b[i + 1..i + 7].iter().all(u8::is_ascii_hexdigit) {
                panic!("theme.css has a raw colour: {}", &CSS[i..i + 7]);
            }
        }
        assert!(!CSS.contains("gradient"), "theme.css must stay flat: no gradients");
    }

    #[test]
    fn both_palettes_define_the_same_names() {
        let names = |s: String| s.lines().filter_map(|l| l.split_whitespace().nth(1).map(str::to_string)).collect::<Vec<_>>();
        assert_eq!(names(define_colors(&LIGHT)), names(define_colors(&DARK)));
    }
}
