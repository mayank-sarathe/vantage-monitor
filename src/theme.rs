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

// Add inside the existing `mod tests` of src/theme.rs (after the three tests that are there).
// No change to the module is needed.

    /// Contrast ratio as WCAG 2 defines it: 1 (none) to 21 (black on white).
    fn contrast(a: Rgb, b: Rgb) -> f64 {
        fn lum(c: Rgb) -> f64 {
            let ch = |v: u8| {
                let x = v as f64 / 255.0;
                if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(c.0) + 0.7152 * ch(c.1) + 0.0722 * ch(c.2)
        }
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn contrast_helper_is_right() {
        assert!((contrast(Rgb(0, 0, 0), Rgb(255, 255, 255)) - 21.0).abs() < 0.01);
        assert!((contrast(Rgb(9, 9, 9), Rgb(9, 9, 9)) - 1.0).abs() < 1e-9);
        // A published reference pair: #767676 on white is 4.54.
        assert!((contrast(Rgb(0x76, 0x76, 0x76), Rgb(255, 255, 255)) - 4.54).abs() < 0.01);
    }

    #[test]
    fn hex_and_fractions() {
        assert_eq!(Rgb(0, 0, 0).hex(), "#000000");
        assert_eq!(Rgb(255, 255, 255).hex(), "#FFFFFF");
        assert_eq!(Rgb(0x1F, 0x5F, 0xE0).hex(), "#1F5FE0");
        assert_eq!(Rgb(0, 255, 51).f(), (0.0, 1.0, 0.2));
    }

    #[test]
    fn accents_are_the_agreed_ones() {
        assert_eq!(LIGHT.accent.hex(), "#1F5FE0");
        assert_eq!(DARK.accent.hex(), "#6EA0FF");
    }

    #[test]
    fn define_colors_output() {
        for p in [&LIGHT, &DARK] {
            let out = define_colors(p);
            // Every line is one complete definition.
            for l in out.lines() {
                assert!(l.starts_with("@define-color ") && l.ends_with(';') && l.split_whitespace().count() == 3, "{l:?}");
            }
            // No name is defined twice.
            let mut names: Vec<&str> = out.lines().filter_map(|l| l.split_whitespace().nth(1)).collect();
            let n = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), n);
            assert!(out.contains(&format!("@define-color vt_accent {};", p.accent.hex())));
            assert!(out.contains(&format!("@define-color window_bg_color {};", p.canvas.hex())));
            assert!(out.contains(&format!("@define-color vt_select rgba({},{},{},{});", p.accent.0, p.accent.1, p.accent.2, p.select_alpha)));
        }
    }

    #[test]
    fn current_follows_set_dark() {
        set_dark(true);
        assert_eq!(current().canvas, DARK.canvas);
        set_dark(false);
        assert_eq!(current().canvas, LIGHT.canvas);
    }

    /// Body text needs 4.5:1 against everything it is drawn on (WCAG 2 level AA).
    #[test]
    fn text_contrast_meets_aa() {
        for (theme, p) in [("light", &LIGHT), ("dark", &DARK)] {
            let pairs = [
                ("ink on canvas", p.ink, p.canvas),
                ("ink on surface", p.ink, p.surface),
                ("ink on raised", p.ink, p.raised),
                ("ink on pill", p.ink, p.pill),
                ("mute on canvas", p.mute, p.canvas),
                ("mute on surface", p.mute, p.surface),
                ("mute on raised", p.mute, p.raised),
                ("mute on pill", p.mute, p.pill),
                ("accent on canvas", p.accent, p.canvas),
                ("accent on surface", p.accent, p.surface),
                ("on_accent on accent", p.on_accent, p.accent),
                ("on_danger on danger", p.on_danger, p.danger),
                ("ok on surface", p.ok, p.surface),
                ("warn on surface", p.warn, p.surface),
                ("danger on surface", p.danger, p.surface),
                ("ok on canvas", p.ok, p.canvas),
                ("warn on canvas", p.warn, p.canvas),
                ("danger on canvas", p.danger, p.canvas),
            ];
            let low: Vec<String> = pairs.iter().filter(|(_, a, b)| contrast(*a, *b) < 4.5).map(|(n, a, b)| format!("{theme}: {n} {:.2}", contrast(*a, *b))).collect();
            assert!(low.is_empty(), "below 4.5:1 -> {low:?}");
        }
    }

    /// The three status colours must not be told apart by hue alone, but they should at least differ.
    #[test]
    fn status_colours_are_distinct() {
        for p in [&LIGHT, &DARK] {
            assert!(p.ok != p.warn && p.warn != p.danger && p.ok != p.danger && p.accent != p.ok);
        }
    }

    /// Prints every ratio. Run with `cargo test contrast_report -- --nocapture`.
    #[test]
    fn contrast_report() {
        for (theme, p) in [("light", &LIGHT), ("dark", &DARK)] {
            println!("{theme}: outline on surface {:.2}, outline on canvas {:.2}, accent on surface {:.2}, mute on pill {:.2}, warn on surface {:.2}, ok on surface {:.2}, danger on surface {:.2}",
                contrast(p.outline, p.surface), contrast(p.outline, p.canvas), contrast(p.accent, p.surface), contrast(p.mute, p.pill),
                contrast(p.warn, p.surface), contrast(p.ok, p.surface), contrast(p.danger, p.surface));
        }
    }
}
