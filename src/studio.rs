//! Sistema de diseño Studio para ORBIS.
//!
//! La interfaz nativa usa los tokens de `theme::StudioTokens`, construidos por
//! `StudioProvider`. `assets/studio.css` es el espejo documental de los mismos
//! valores (`--studio-*`) para herramientas de diseño.

use eframe::egui;

pub use crate::theme::StudioTokens as Palette;

/// Tokens CSS de Studio, incluidos en el binario como documentación viva.
pub const STUDIO_CSS: &str = include_str!("../assets/studio.css");

pub struct StudioProvider;

impl StudioProvider {
    pub const NAME: &'static str = "Studio";
    pub const VERSION: &'static str = "1.0";
    pub const TOKENS: &'static str = STUDIO_CSS;

    pub fn tokens(dark: bool) -> Palette {
        crate::theme::palette(dark)
    }

    pub fn install_fonts(ctx: &egui::Context) {
        crate::theme::install_fonts(ctx);
    }

    pub fn install_styles(ctx: &egui::Context) {
        crate::theme::install_styles(ctx);
    }

    pub fn apply_theme(ctx: &egui::Context, preference: &str) {
        crate::theme::apply_theme(ctx, preference);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_studio_tienen_contraste_en_ambos_temas() {
        for dark in [true, false] {
            let tokens = StudioProvider::tokens(dark);
            assert_ne!(tokens.text, tokens.bg);
            assert_ne!(tokens.accent, tokens.card);
            assert!(!StudioProvider::NAME.is_empty());
        }
        assert!(StudioProvider::TOKENS.contains("--studio-accent"));
    }
}
