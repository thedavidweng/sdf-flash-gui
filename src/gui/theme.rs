use eframe::egui;

// ── Spacing constants ──────────────────────────────────────────────
/// Between tightly coupled elements (label ↔ input, checkbox ↔ checkbox).
pub(crate) const GAP_TINY: f32 = 3.0;
/// Between related elements (input ↔ hint, button ↔ button).
pub(crate) const GAP_SMALL: f32 = 6.0;
/// Between loosely related groups inside the same section.
pub(crate) const GAP_MEDIUM: f32 = 12.0;
/// Outer padding of the main panel (egui `Margin` uses i8).
pub(crate) const PANEL_MARGIN: i8 = 10;

pub(crate) fn button_text_size(ui: &egui::Ui) -> f32 {
    ui.style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .map(|font| font.size)
        .unwrap_or(14.0)
}

pub(crate) fn body_text_size(ui: &egui::Ui) -> f32 {
    ui.style()
        .text_styles
        .get(&egui::TextStyle::Body)
        .map(|font| font.size)
        .unwrap_or(14.0)
}

pub(crate) fn toolbar_icon_button(ui: &egui::Ui, glyph: &'static str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(glyph).size(button_text_size(ui)))
}

pub(crate) fn icon_button(
    ui: &egui::Ui,
    glyph: &'static str,
    label: &str,
) -> egui::Button<'static> {
    egui::Button::new(icon_rich(ui, glyph, label, egui::TextStyle::Button))
}

pub(crate) fn icon_rich(
    ui: &egui::Ui,
    glyph: &'static str,
    text: &str,
    style: egui::TextStyle,
) -> egui::RichText {
    let size = ui
        .style()
        .text_styles
        .get(&style)
        .map(|font| font.size)
        .unwrap_or(14.0);
    egui::RichText::new(format!("{glyph}  {text}")).size(size)
}

pub(crate) fn combo_label_text(ui: &egui::Ui, text: &str) -> egui::RichText {
    egui::RichText::new(text).size(body_text_size(ui))
}

pub(crate) fn section_heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(GAP_SMALL);
    ui.heading(text);
    ui.separator();
    ui.add_space(GAP_TINY);
}

/// Window/dock icon embedded at compile time (same asset as packager `icons`).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn window_icon() -> std::sync::Arc<egui::IconData> {
    use std::sync::{Arc, OnceLock};

    static ICON: OnceLock<Arc<egui::IconData>> = OnceLock::new();
    ICON.get_or_init(|| {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png"))
            .expect("bundled app icon must be valid PNG");
        Arc::new(icon)
    })
    .clone()
}

pub(crate) fn apply_app_text_styles(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};
    use std::collections::BTreeMap;

    let text_styles: BTreeMap<TextStyle, FontId> = [
        (
            TextStyle::Small,
            FontId::new(10.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(19.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
    ]
    .into();
    ctx.all_styles_mut(move |style| {
        style.text_styles = text_styles.clone();
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(6.0, 3.0);
    });
}
