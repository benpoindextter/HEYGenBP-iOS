//! Colours, fonts and the few custom widgets (MECHANICS.md "Colours" and "Layout").

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Response, RichText, Sense, Stroke, Ui, Vec2,
};

pub const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const BG: Color32 = hex(0x0a0a0a);
pub const ACCENT: Color32 = hex(0xcc1122);
pub const ACCENT_HOVER: Color32 = hex(0xa50e1c);
pub const GOLD: Color32 = hex(0xd4af37);
pub const OK_GREEN: Color32 = hex(0xd4af37); // the original's "green" is gold
pub const ERR_RED: Color32 = hex(0xff5a5a);
pub const MUTED: Color32 = hex(0x9a9a9a);
pub const LIGHT: Color32 = hex(0xe8e8e8);
pub const TEXT: Color32 = hex(0xdce4ee);
pub const WHITE: Color32 = hex(0xffffff);
pub const CARD: Color32 = hex(0x161213);
pub const QUEUE_BG: Color32 = hex(0x0d0b0b);
pub const JOB_ROW: Color32 = hex(0x1c1717);
pub const BTN: Color32 = hex(0x2a2020);
pub const BTN_HOVER: Color32 = hex(0x3a2a2a);
pub const LOGOUT: Color32 = hex(0x2a1416);
pub const LOGOUT_HOVER: Color32 = hex(0x3a1c20);
pub const OPEN: Color32 = hex(0x8a6d1f);
pub const OPEN_HOVER: Color32 = hex(0xa5842a);
pub const SEG_BG: Color32 = hex(0x4a4d50);
pub const SEG_HOVER: Color32 = hex(0x5c6064);

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

pub fn txt(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(regular(size)).color(color)
}

pub fn btxt(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(bold(size)).color(color)
}

/// Reads a system font, checking it parses before egui sees it.
fn system_font(path: &str, index: u32) -> Option<FontData> {
    let bytes = std::fs::read(path).ok()?;
    ab_glyph::FontRef::try_from_slice_and_index(&bytes, index).ok()?;
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    Some(data)
}

fn first_font(candidates: &[(&str, u32)]) -> Option<FontData> {
    candidates.iter().find_map(|(p, i)| system_font(p, *i))
}

/// The system's own UI font (San Francisco on a Mac, Segoe UI on Windows),
/// with egui's built-in fonts kept as fallback for emoji and symbols.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let (regular_list, bold_list): (&[(&str, u32)], &[(&str, u32)]) = if cfg!(target_os = "macos") {
        (
            &[
                ("/System/Library/Fonts/SFNS.ttf", 0),
                ("/System/Library/Fonts/Helvetica.ttc", 0),
            ],
            &[
                ("/Library/Fonts/SF-Pro-Text-Semibold.otf", 0),
                ("/System/Library/Fonts/Helvetica.ttc", 1),
                ("/System/Library/Fonts/Supplemental/Arial Bold.ttf", 0),
            ],
        )
    } else if cfg!(windows) {
        (
            &[("C:\\Windows\\Fonts\\segoeui.ttf", 0)],
            &[
                ("C:\\Windows\\Fonts\\seguisb.ttf", 0),
                ("C:\\Windows\\Fonts\\segoeuib.ttf", 0),
            ],
        )
    } else {
        (&[], &[])
    };

    let mut prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(data) = first_font(regular_list) {
        fonts.font_data.insert("system".into(), Arc::new(data));
        prop.insert(0, "system".into());
    }
    let mut bold_fams = prop.clone();
    if let Some(data) = first_font(bold_list) {
        fonts.font_data.insert("system-bold".into(), Arc::new(data));
        bold_fams.insert(0, "system-bold".into());
    }
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(bold_family(), bold_fams);
    ctx.set_fonts(fonts);
}

pub fn install_style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::dark());
    ctx.style_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = BG;
        v.override_text_color = None;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.selection.bg_fill = ACCENT;
        v.extreme_bg_color = QUEUE_BG;
        style.spacing.item_spacing = Vec2::new(8.0, 0.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.0);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.interaction.selectable_labels = false;
    });
}

pub fn card(radius: u8) -> Frame {
    Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(Margin::ZERO)
}

/// A filled button with its own hover colour (like the original's buttons).
#[allow(clippy::too_many_arguments)]
pub fn button(
    ui: &mut Ui,
    label: &str,
    font: FontId,
    size: Vec2,
    fill: Color32,
    hover: Color32,
    radius: u8,
    enabled: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let mut bg = if hovered { hover } else { fill };
        if !enabled {
            bg = bg.gamma_multiply(0.55);
        }
        ui.painter().rect_filled(rect, CornerRadius::same(radius), bg);
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            font,
            if enabled { WHITE } else { hex(0x8a8a8a) },
        );
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, WHITE);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Two-or-more option segmented control; the selected one is filled with ACCENT.
pub fn segmented(ui: &mut Ui, options: &[&str], selected: &mut String) -> bool {
    let font = regular(13.0);
    let seg_w: Vec<f32> = options
        .iter()
        .map(|o| {
            ui.painter()
                .layout_no_wrap(o.to_string(), font.clone(), WHITE)
                .size()
                .x
                + 26.0
        })
        .collect();
    let total = Vec2::new(seg_w.iter().sum::<f32>() + 4.0, 28.0);
    let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), SEG_BG);
    let mut x = rect.left() + 2.0;
    let mut changed = false;
    for (i, opt) in options.iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 2.0), Vec2::new(seg_w[i], 24.0));
        let resp = ui.interact(r, ui.id().with(("seg", opt)), Sense::click());
        let is_sel = selected.as_str() == *opt;
        let bg = match (is_sel, resp.hovered()) {
            (true, true) => Some(ACCENT_HOVER),
            (true, false) => Some(ACCENT),
            (false, true) => Some(SEG_HOVER),
            (false, false) => None,
        };
        if let Some(bg) = bg {
            ui.painter().rect_filled(r, CornerRadius::same(5), bg);
        }
        let g = ui.painter().layout_no_wrap(opt.to_string(), font.clone(), WHITE);
        ui.painter().galley(r.center() - g.size() / 2.0, g, WHITE);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !is_sel {
            *selected = opt.to_string();
            changed = true;
        }
        x += seg_w[i];
    }
    changed
}
