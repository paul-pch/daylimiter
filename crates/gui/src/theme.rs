//! Visual tokens (SPEC §7) and font setup.

use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};

pub const BG: Color32 = Color32::from_rgb(0x0F, 0x11, 0x15);
pub const SURFACE: Color32 = Color32::from_rgb(0x17, 0x1A, 0x21);
pub const BORDER: Color32 = Color32::from_rgb(0x22, 0x26, 0x32);
pub const BORDER_INPUT: Color32 = Color32::from_rgb(0x26, 0x2B, 0x36);
pub const HOVER: Color32 = Color32::from_rgb(0x1C, 0x20, 0x29);
pub const PILL_BORDER: Color32 = Color32::from_rgb(0x2A, 0x2F, 0x3B);
pub const TRACK: Color32 = Color32::from_rgb(0x25, 0x2A, 0x35);
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xE8, 0xEE);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8A, 0x90, 0xA0);
pub const DOING: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);
pub const DONE: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
pub const ACCENT: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);
/// Mockup extras: todo circle, planned value, disabled controls, placeholders.
pub const TODO_RING: Color32 = Color32::from_rgb(0x5A, 0x60, 0x70);
pub const TEXT_SOFT: Color32 = Color32::from_rgb(0xC9, 0xCD, 0xD6);
pub const DISABLED: Color32 = Color32::from_rgb(0x3A, 0x40, 0x4D);
pub const ERROR: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

pub const R_CARD: u8 = 14;
pub const R_INPUT: u8 = 10;
pub const R_ROW: u8 = 8;
pub const R_PILL: u8 = 6;

const INTER: &str = "Inter";
const INTER_SEMI: &str = "InterSemiBold";
const MONO: &str = "JetBrainsMono";
const MONO_BOLD: &str = "JetBrainsMonoBold";

/// Regular Inter (default proportional family).
pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn text_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(INTER_SEMI.into()))
}

/// JetBrains Mono, used for every number.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO.into()))
}

pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO_BOLD.into()))
}

fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(INTER, include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add(
        INTER_SEMI,
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    );
    add(
        MONO,
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    );
    add(
        MONO_BOLD,
        include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    );

    defs.families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, INTER.to_owned());
    defs.families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, MONO.to_owned());
    for (family, font) in [
        (INTER_SEMI, INTER_SEMI),
        (MONO, MONO),
        (MONO_BOLD, MONO_BOLD),
    ] {
        // Each named family falls back to Inter for missing glyphs.
        defs.families.insert(
            FontFamily::Name(family.into()),
            vec![font.to_owned(), INTER.to_owned()],
        );
    }
    defs
}

/// Installs fonts and the dark theme.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = BG;
        v.extreme_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.5);
        v.selection.stroke.color = ACCENT;
        v.text_cursor.stroke.color = TEXT;
        // Text fields: surface fill, input border, 10 px radius, accent ring on focus.
        let radius = egui::CornerRadius::same(R_INPUT);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = egui::Stroke::new(1.0, BORDER_INPUT);
        }
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, PILL_BORDER);
        v.selection.stroke = egui::Stroke::new(2.0, ACCENT);
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    });
}
