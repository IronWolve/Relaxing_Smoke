use egui::epaint::Shadow;
use egui::{Color32, Context, FontFamily, Frame, Response, Stroke, StrokeKind, Theme, Ui};

pub(crate) const BACKGROUND: Color32 = Color32::from_rgb(8, 7, 6);
pub(crate) const ACCENT: Color32 = Color32::from_rgb(212, 225, 232);
pub(crate) const BORDER: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 28);
pub(crate) const HIGHLIGHT: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 26);
pub(crate) const ICON: Color32 = Color32::from_rgba_unmultiplied_const(246, 242, 236, 219);
pub(crate) const TEXT: Color32 = Color32::from_rgba_unmultiplied_const(246, 242, 236, 224);
pub(crate) const VALUE: Color32 = Color32::from_rgba_unmultiplied_const(246, 242, 236, 148);
pub(crate) const VERSION: Color32 = Color32::from_rgba_unmultiplied_const(246, 242, 236, 117);
pub(crate) const FPS: Color32 = Color32::from_rgba_unmultiplied_const(246, 242, 236, 122);

pub(crate) fn configure(context: &Context) {
    context.set_theme(Theme::Dark);
    context.style_mut_of(Theme::Dark, |style| {
        style.visuals.override_text_color = Some(TEXT);
    });
    #[cfg(target_os = "windows")]
    windows_fonts(context);
}

pub(crate) fn heading_family(context: &Context) -> FontFamily {
    let _ = context;
    #[cfg(target_os = "windows")]
    if context.fonts(|fonts| {
        fonts
            .definitions()
            .families
            .contains_key(&FontFamily::Name("Heading".into()))
    }) {
        return FontFamily::Name("Heading".into());
    }
    FontFamily::Proportional
}

#[cfg(target_os = "windows")]
fn windows_fonts(context: &Context) {
    use std::{env, fs, path::PathBuf, sync::Arc};

    use egui::{FontData, FontDefinitions};

    let Some(windows) = env::var_os("WINDIR") else {
        return;
    };
    let folder = PathBuf::from(windows).join("Fonts");
    let mut fonts = FontDefinitions::default();
    if let Ok(bytes) = fs::read(folder.join("segoeui.ttf")) {
        fonts.font_data.insert(
            "Interface".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "Interface".to_owned());
    }
    if let Ok(bytes) =
        fs::read(folder.join("georgia.ttf")).or_else(|_| fs::read(folder.join("times.ttf")))
    {
        fonts
            .font_data
            .insert("Heading".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(
            FontFamily::Name("Heading".into()),
            vec!["Heading".to_owned()],
        );
    }
    context.set_fonts(fonts);
}

pub(crate) fn panel_frame(settings: bool, blurred: bool) -> Frame {
    let (padding, opacity, offset, blur, shade) = match (settings, blurred) {
        (true, true) => (16, 184, 18, 44, 82),
        (true, false) => (16, 209, 18, 44, 82),
        (false, true) => (5, 148, 8, 30, 61),
        (false, false) => (5, 173, 8, 30, 61),
    };
    Frame::new()
        .inner_margin(padding)
        .corner_radius(8)
        .fill(Color32::from_rgba_unmultiplied(18, 16, 14, opacity))
        .stroke(Stroke::new(1.0, BORDER))
        .shadow(Shadow {
            offset: [0, offset],
            blur,
            spread: 0,
            color: Color32::from_black_alpha(shade),
        })
}

pub(crate) fn focus_ring(ui: &Ui, response: &Response, rounding: u8) {
    if response.has_focus()
        && response
            .focused_via()
            .is_some_and(|direction| direction != egui::FocusDirection::None)
    {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            rounding,
            Stroke::new(2.0, Color32::from_rgba_unmultiplied(203, 224, 239, 217)),
            StrokeKind::Outside,
        );
    }
}
