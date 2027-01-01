//! Colours, fonts and scale, following the Python tool's themes plus the Layan scheme.

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};

pub struct Theme {
    pub bg: Color32,
    pub panel: Color32,
    pub field: Color32,
    pub button: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub select: Color32,
    pub select_hover: Color32,
}

impl Theme {
    /// Light themes need light-mode shadows and cursors; read off the panel colour.
    pub fn dark(&self) -> bool {
        let (r, g, b) = (self.panel.r() as u32, self.panel.g() as u32, self.panel.b() as u32);
        (r * 299 + g * 587 + b * 114) / 1000 < 128
    }
}

fn hex(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// BG, PANEL, FIELD, BUTTON, HOVER, LINE, TEXT, DIM, ACCENT, ACCENT_HOVER, SELECT, SELECT_HOVER.
const THEMES: [(&str, [u32; 12]); 14] = [
    ("Emerald", [0x070c0d, 0x0f1719, 0x090f11, 0x1a2628, 0x25383a, 0x203537, 0xeef6f4, 0x93a9a6, 0x2ee58a, 0x63f2ab, 0x12452f, 0x185a3d]),
    ("Ember", [0x0b0b0b, 0x171717, 0x050505, 0x2a2a2a, 0x3a3a3a, 0x353535, 0xf2f2f2, 0x9a9a9a, 0xff8a1f, 0xffa64d, 0x4a2a0c, 0x5e3610]),
    ("Amethyst", [0x100d1c, 0x1b1730, 0x0c0a16, 0x2b2550, 0x3b3370, 0x40386b, 0xefecff, 0xa9a1cc, 0xa98bff, 0xc0a9ff, 0x33275f, 0x43357a]),
    ("Slate gold", [0x252833, 0x323644, 0x1f212a, 0x434859, 0x545a6f, 0x4b5064, 0xf4f4f8, 0xb0b4c6, 0xf5b942, 0xffcc66, 0x5a4a22, 0x6e5b2b]),
    // Layan: blue grey surfaces with the deep purple accent of the Layan scheme.
    ("Layan", [0x25252d, 0x30303a, 0x25252d, 0x3c3c46, 0x44454b, 0x474950, 0xffffff, 0xa2a2aa, 0x7c4dff, 0x9670ff, 0x382f5e, 0x463a75]),
    ("Layan light", [0xebecf4, 0xf4f4f9, 0xffffff, 0xe9eaf3, 0xdfe1ee, 0xd3d5e3, 0x2b2b33, 0x6d6f7a, 0x7c4dff, 0x6a3ae8, 0xe7dfff, 0xd8ccff]),
    ("Layan blue", [0x25252d, 0x30303a, 0x25252d, 0x3c3c46, 0x44454b, 0x474950, 0xffffff, 0xa2a2aa, 0x5d7dfb, 0x7f9bff, 0x2c3a63, 0x3a4c80]),
    ("Layan green", [0x25252d, 0x30303a, 0x25252d, 0x3c3c46, 0x44454b, 0x474950, 0xffffff, 0xa2a2aa, 0x69f0ae, 0x8bf5c1, 0x1f4a38, 0x286048]),
    ("Ocean", [0x06111a, 0x0d1b26, 0x050d14, 0x172b3a, 0x22404f, 0x1e3947, 0xe8f4fb, 0x8fb0c4, 0x3ac8f0, 0x6fdcff, 0x11425c, 0x175a7c]),
    ("Crimson", [0x120607, 0x1e0d0f, 0x0d0405, 0x33161a, 0x4a2025, 0x3f1c21, 0xfcecec, 0xc39a9d, 0xff4d5e, 0xff7c88, 0x521a21, 0x6b222b]),
    ("Forest", [0x08110a, 0x111d14, 0x060e08, 0x1f3223, 0x2d4833, 0x283f2d, 0xeef7ee, 0x9db3a0, 0x7fd65f, 0xa3e88a, 0x2c4a24, 0x3b6330]),
    ("Midnight", [0x080b18, 0x101527, 0x050812, 0x1b2340, 0x27315a, 0x232c50, 0xeef0ff, 0x9ba3c9, 0x6f8cff, 0x97acff, 0x1f2a5e, 0x2a3878]),
    ("Coffee", [0x120d09, 0x1e1611, 0x0d0906, 0x33261c, 0x483626, 0x3d2d20, 0xf6efe8, 0xbfa894, 0xd9a066, 0xefb87e, 0x4c3520, 0x64452a]),
    ("Rose", [0x14090d, 0x221017, 0x0f0609, 0x3a1c26, 0x522834, 0x46222c, 0xfdeef2, 0xc8a3ad, 0xff9ab0, 0xffb8c8, 0x5c2634, 0x77313f]),
];

pub const DEFAULT_THEME: &str = "Emerald";
pub const DEFAULT_FONT_SIZE: f32 = 15.0;
pub const DEFAULT_SCALE: f32 = 1.0;

pub fn names() -> Vec<&'static str> {
    THEMES.iter().map(|(name, _)| *name).collect()
}

pub fn find(name: &str) -> Theme {
    let (_, c) = THEMES.iter().find(|(known, _)| *known == name).unwrap_or(&THEMES[0]);
    Theme {
        bg: hex(c[0]),
        panel: hex(c[1]),
        field: hex(c[2]),
        button: hex(c[3]),
        hover: hex(c[4]),
        line: hex(c[5]),
        text: hex(c[6]),
        dim: hex(c[7]),
        accent: hex(c[8]),
        accent_hover: hex(c[9]),
        select: hex(c[10]),
        select_hover: hex(c[11]),
    }
}

/// Puts the bundled Roboto in front of egui's own fonts, plus a bold family for headings.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "roboto".to_string(),
        egui::FontData::from_static(include_bytes!("../fonts/static/Roboto-Regular.ttf")),
    );
    fonts.font_data.insert(
        "roboto-bold".to_string(),
        egui::FontData::from_static(include_bytes!("../fonts/static/Roboto-Bold.ttf")),
    );
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "roboto".to_string());
    let bold = fonts.families.entry(FontFamily::Name("bold".into())).or_default();
    bold.insert(0, "roboto-bold".to_string());
    bold.push("roboto".to_string());
    ctx.set_fonts(fonts);
}

/// Applies the theme, the font size and the display scale to the whole window.
pub fn apply(ctx: &egui::Context, theme: &Theme, font_size: f32, scale: f32) {
    ctx.set_zoom_factor(scale.clamp(0.5, 3.0));
    let mut style = (*ctx.style()).clone();
    let visuals = &mut style.visuals;
    visuals.dark_mode = theme.dark();
    // Shadows follow the mode, so the light theme does not get heavy dark shadows.
    let shadows = if theme.dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
    visuals.window_shadow = shadows.window_shadow;
    visuals.popup_shadow = shadows.popup_shadow;
    visuals.panel_fill = theme.panel;
    visuals.window_fill = theme.panel;
    visuals.window_stroke = Stroke::new(1.0_f32, theme.line);
    visuals.extreme_bg_color = theme.field;
    visuals.faint_bg_color = theme.bg;
    visuals.code_bg_color = theme.field;
    visuals.override_text_color = None;
    visuals.hyperlink_color = theme.accent;
    visuals.selection.bg_fill = theme.select;
    visuals.selection.stroke = Stroke::new(1.0_f32, theme.accent);
    // The caret takes the accent, so it stays visible on light fields too.
    visuals.text_cursor.stroke = Stroke::new(2.0_f32, theme.accent);

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = theme.panel;
    widgets.noninteractive.weak_bg_fill = theme.panel;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.line);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.text);
    widgets.inactive.bg_fill = theme.button;
    widgets.inactive.weak_bg_fill = theme.button;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, theme.line);
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, theme.text);
    widgets.hovered.bg_fill = theme.hover;
    widgets.hovered.weak_bg_fill = theme.hover;
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, theme.accent_hover);
    widgets.hovered.fg_stroke = Stroke::new(1.0_f32, theme.text);
    widgets.active.bg_fill = theme.select_hover;
    widgets.active.weak_bg_fill = theme.select_hover;
    widgets.active.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    widgets.active.fg_stroke = Stroke::new(1.0_f32, theme.text);
    widgets.open.bg_fill = theme.select;
    widgets.open.weak_bg_fill = theme.select_hover;
    widgets.open.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    widgets.open.fg_stroke = Stroke::new(1.0_f32, theme.text);

    let bold = FontFamily::Name("bold".into());
    style.text_styles = [
        (TextStyle::Heading, FontId::new(font_size + 5.0, bold)),
        (TextStyle::Body, FontId::new(font_size, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(font_size, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(font_size - 3.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(font_size, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_style(style);
}

fn settings_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    std::path::Path::new(&home).join(".krabaratos_ui.txt")
}

/// Reads the saved theme, font size and display scale.
pub fn load() -> (String, f32, f32) {
    let (mut theme, mut font_size, mut scale) = (DEFAULT_THEME.to_string(), DEFAULT_FONT_SIZE, DEFAULT_SCALE);
    let Ok(text) = std::fs::read_to_string(settings_path()) else { return (theme, font_size, scale) };
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key.trim() {
            "theme" => theme = value.trim().to_string(),
            "font_size" => font_size = value.trim().parse().unwrap_or(font_size),
            "scale" => scale = value.trim().parse().unwrap_or(scale),
            _ => {}
        }
    }
    (theme, font_size.clamp(8.0, 24.0), scale.clamp(0.5, 3.0))
}

pub fn save(theme: &str, font_size: f32, scale: f32) {
    let text = format!("theme={theme}\nfont_size={font_size}\nscale={scale}\n");
    let _ = std::fs::write(settings_path(), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brightness(colour: Color32) -> f32 {
        0.299 * colour.r() as f32 + 0.587 * colour.g() as f32 + 0.114 * colour.b() as f32
    }

    /// How far apart two colours are in brightness.
    fn contrast(a: Color32, b: Color32) -> f32 {
        (brightness(a) - brightness(b)).abs()
    }

    #[test]
    fn themes_match_the_python_palette() {
        let all = names();
        assert_eq!(all[..4], ["Emerald", "Ember", "Amethyst", "Slate gold"]);
        assert_eq!(all.len(), 14, "{all:?}");
        let mut unique = all.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), all.len(), "theme names should be unique: {all:?}");
        let emerald = find("Emerald");
        assert_eq!(emerald.accent, Color32::from_rgb(0x2e, 0xe5, 0x8a));
        assert_eq!(emerald.panel, Color32::from_rgb(0x0f, 0x17, 0x19));
        assert_eq!(emerald.select, Color32::from_rgb(0x12, 0x45, 0x2f));
        assert_eq!(find("Ember").accent, Color32::from_rgb(0xff, 0x8a, 0x1f));
        // An unknown name falls back to Emerald.
        assert_eq!(find("nonsense").accent, emerald.accent);
        assert_eq!(DEFAULT_FONT_SIZE, 15.0);
        assert_eq!(DEFAULT_SCALE, 1.0);
    }

    #[test]
    fn the_layan_scheme_is_there_in_light_and_dark() {
        let dark = find("Layan");
        let light = find("Layan light");
        // Layan's blue grey surfaces and its deep purple accent.
        assert_eq!(dark.panel, Color32::from_rgb(0x30, 0x30, 0x3a));
        assert_eq!(dark.accent, Color32::from_rgb(0x7c, 0x4d, 0xff));
        assert_eq!(light.panel, Color32::from_rgb(0xf4, 0xf4, 0xf9));
        assert_eq!(light.accent, Color32::from_rgb(0x7c, 0x4d, 0xff));
        assert!(dark.dark(), "Layan should be a dark theme");
        assert!(!light.dark(), "Layan light should be a light theme");
        // The accent variants share Layan's surfaces.
        assert_eq!(find("Layan blue").panel, dark.panel);
        assert_eq!(find("Layan blue").accent, Color32::from_rgb(0x5d, 0x7d, 0xfb));
        assert_eq!(find("Layan green").panel, dark.panel);
        assert_eq!(find("Layan green").accent, Color32::from_rgb(0x69, 0xf0, 0xae));
    }

    #[test]
    fn every_theme_applies_and_draws() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        for name in names() {
            let theme = find(name);
            apply(&ctx, &theme, DEFAULT_FONT_SIZE, DEFAULT_SCALE);
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label("Krabaratos");
                    let _ = ui.button("Start");
                });
            });
            assert!(!output.shapes.is_empty(), "{name} should draw");
            assert_eq!(ctx.style().visuals.dark_mode, theme.dark(), "{name}: light or dark");
            assert_eq!(ctx.style().visuals.panel_fill, theme.panel, "{name}: panel colour");
        }
    }

    #[test]
    fn every_theme_can_be_read() {
        for name in names() {
            let theme = find(name);
            // Text, dim text and the accent have to stand out from the panel they sit on.
            assert!(contrast(theme.text, theme.panel) > 100.0, "{name}: text on panel");
            assert!(contrast(theme.dim, theme.panel) > 60.0, "{name}: dim text on panel");
            assert!(contrast(theme.accent, theme.panel) > 60.0, "{name}: accent on panel");
            assert!(contrast(theme.accent_hover, theme.panel) > 60.0, "{name}: accent hover");
            // Buttons, fields and selections are told apart from the panel.
            assert_ne!(theme.button, theme.panel, "{name}: button fill");
            assert_ne!(theme.field, theme.panel, "{name}: field fill");
            assert_ne!(theme.select, theme.panel, "{name}: selection fill");
            assert_ne!(theme.select_hover, theme.select, "{name}: selection hover");
            assert_ne!(theme.line, theme.panel, "{name}: border colour");
            // The panel sits between the deepest background and the buttons.
            if theme.dark() {
                assert!(brightness(theme.bg) <= brightness(theme.panel), "{name}: bg should be the darkest");
                assert!(brightness(theme.button) >= brightness(theme.panel), "{name}: buttons should lift off the panel");
            } else {
                assert!(brightness(theme.bg) <= brightness(theme.panel), "{name}: light bg should be a touch darker");
            }
        }
    }
}
