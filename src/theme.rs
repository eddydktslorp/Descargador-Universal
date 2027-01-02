use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct StudioTokens {
    pub dark: bool,
    pub bg: Color32,
    pub glow_a: Color32,
    pub glow_b: Color32,
    pub card: Color32,
    pub card2: Color32,
    pub card_stroke: Color32,
    pub field: Color32,
    pub track: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub chrome_hi: Color32,
    pub chrome_mid: Color32,
    pub chrome_dark: Color32,
    pub success: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub selection: Color32,
    pub shadow: Color32,
}

/// Alias usado por las vistas; los valores viven en el sistema Studio.
pub type Palette = StudioTokens;

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        StudioTokens {
            dark: true,
            bg: rgb(4, 7, 18),
            glow_a: rgba(34, 88, 235, 72),
            glow_b: rgba(70, 123, 255, 50),
            card: rgb(10, 17, 36),
            card2: rgb(6, 11, 24),
            card_stroke: rgba(157, 187, 255, 44),
            field: rgb(5, 10, 22),
            track: rgb(23, 36, 63),
            text: rgb(242, 247, 255),
            text2: rgb(209, 223, 247),
            muted: rgb(140, 160, 195),
            line: rgba(151, 184, 255, 32),
            line_strong: rgba(167, 201, 255, 74),
            accent: rgb(75, 140, 255),
            accent_hover: rgb(118, 168, 255),
            accent_soft: rgba(66, 131, 255, 40),
            accent_text: rgb(247, 251, 255),
            chrome_hi: rgb(247, 252, 255),
            chrome_mid: rgb(157, 184, 229),
            chrome_dark: rgb(8, 19, 42),
            success: rgb(92, 228, 168),
            warn: rgb(255, 209, 102),
            danger: rgb(255, 126, 148),
            selection: rgb(35, 93, 225),
            shadow: rgba(0, 0, 0, 150),
        }
    } else {
        StudioTokens {
            dark: false,
            bg: rgb(235, 241, 253),
            glow_a: rgba(42, 105, 255, 40),
            glow_b: rgba(83, 152, 255, 32),
            card: rgb(249, 251, 255),
            card2: rgb(234, 241, 254),
            card_stroke: rgba(27, 62, 132, 38),
            field: rgb(232, 240, 255),
            track: rgb(211, 224, 246),
            text: rgb(7, 18, 39),
            text2: rgb(29, 47, 82),
            muted: rgb(79, 98, 128),
            line: rgba(27, 62, 132, 30),
            line_strong: rgba(29, 73, 158, 80),
            accent: rgb(22, 86, 230),
            accent_hover: rgb(14, 67, 186),
            accent_soft: rgba(31, 102, 255, 28),
            accent_text: rgb(255, 255, 255),
            chrome_hi: rgb(255, 255, 255),
            chrome_mid: rgb(95, 125, 174),
            chrome_dark: rgb(6, 18, 43),
            success: rgb(11, 120, 79),
            warn: rgb(122, 82, 0),
            danger: rgb(183, 32, 60),
            selection: rgb(23, 86, 224),
            shadow: rgba(25, 54, 120, 36),
        }
    }
}

pub fn display_medium_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display600".into()))
}

pub fn semibold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn body_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "SpaceGrotesk".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/space-grotesk-var-400.ttf"
        ))),
    );
    fonts.font_data.insert(
        "SpaceGroteskSemi".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/space-grotesk-var-600.ttf"
        ))),
    );
    fonts.font_data.insert(
        "UnboundedMedium".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/unbounded-var-600.ttf"
        ))),
    );
    fonts.font_data.insert(
        "UnboundedBold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/unbounded-var-800.ttf"
        ))),
    );

    let proportional = fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .clone();
    let mut body = vec!["SpaceGrotesk".to_owned()];
    body.extend(proportional.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, body);

    let mut semibold = vec!["SpaceGroteskSemi".to_owned()];
    semibold.extend(proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), semibold);

    let mut display600 = vec!["UnboundedMedium".to_owned(), "SpaceGroteskSemi".to_owned()];
    display600.extend(proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("display600".into()), display600);

    let mut display = vec!["UnboundedBold".to_owned(), "UnboundedMedium".to_owned()];
    display.extend(proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("display".into()), display);

    ctx.set_fonts(fonts);
}

fn make_style(dark: bool, palette: &Palette) -> egui::Style {
    let mut style = egui::Style::default();
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.dark_mode = dark;
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.card;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.line_strong);
    visuals.window_corner_radius = CornerRadius::same(22);
    visuals.menu_corner_radius = CornerRadius::same(14);
    visuals.extreme_bg_color = palette.field;
    visuals.faint_bg_color = palette.card2;
    visuals.code_bg_color = palette.field;
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.danger;
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.chrome_hi);
    visuals.widgets.noninteractive.bg_fill = palette.card;
    visuals.widgets.noninteractive.weak_bg_fill = palette.card2;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(12);
    visuals.widgets.inactive.bg_fill = palette.field;
    visuals.widgets.inactive.weak_bg_fill = palette.field;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette.line_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text2);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(11);
    visuals.widgets.hovered.bg_fill = palette.accent_soft;
    visuals.widgets.hovered.weak_bg_fill = palette.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(11);
    visuals.widgets.active.bg_fill = palette.accent_soft;
    visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, palette.accent_hover);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(11);
    visuals.widgets.open.bg_fill = palette.accent_soft;
    visuals.widgets.open.weak_bg_fill = palette.accent_soft;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(11);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 16],
        blur: 36,
        spread: 0,
        color: palette.shadow,
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 26,
        spread: 0,
        color: palette.shadow,
    };
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(16.0, 10.0);
    style.spacing.interact_size = egui::vec2(40.0, 34.0);
    style.spacing.window_margin = egui::Margin::same(24);
    style.spacing.menu_margin = egui::Margin::same(10);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.floating_width = 6.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(30.0, FontFamily::Name("display600".into())),
    );
    style.text_styles.insert(TextStyle::Body, body_font(15.5));
    style
        .text_styles
        .insert(TextStyle::Button, semibold_font(14.5));
    style.text_styles.insert(TextStyle::Small, body_font(12.5));
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    style
}

pub fn install_styles(ctx: &egui::Context) {
    let dark = make_style(true, &palette(true));
    let light = make_style(false, &palette(false));
    ctx.set_style_of(egui::Theme::Dark, dark);
    ctx.set_style_of(egui::Theme::Light, light);
}

pub fn apply_theme(ctx: &egui::Context, pref: &str) {
    let preference = match pref {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    };
    ctx.set_theme(preference);
}

pub fn chrome_frame(palette: &Palette, radius: u8, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0_f32, palette.card_stroke))
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(egui::Margin::same(margin))
        .shadow(egui::epaint::Shadow {
            offset: [0, 16],
            blur: 34,
            spread: 0,
            color: palette.shadow,
        })
}
