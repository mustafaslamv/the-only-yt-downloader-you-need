use std::fs;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Button, Color32, ComboBox, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Label, Margin, Response, RichText, Sense, Stroke, TextEdit, Ui, Vec2,
};

pub const PRIMARY: Color32 = Color32::from_rgb(255, 59, 48);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(230, 43, 34);
pub const PRIMARY_DISABLED: Color32 = Color32::from_rgb(227, 232, 240);
pub const SIDEBAR_BG: Color32 = Color32::from_rgb(25, 38, 56);
pub const SIDEBAR_HOVER: Color32 = Color32::from_rgb(36, 52, 77);
pub const SIDEBAR_ACTIVE: Color32 = Color32::from_rgb(43, 62, 92);
pub const SIDEBAR_TEXT: Color32 = Color32::from_rgb(226, 234, 246);
pub const SIDEBAR_MUTED: Color32 = Color32::from_rgb(148, 166, 192);
pub const CONTENT_BG: Color32 = Color32::from_rgb(244, 246, 251);
pub const CARD_BG: Color32 = Color32::WHITE;
pub const SOFT_BG: Color32 = Color32::from_rgb(247, 249, 252);
pub const BORDER: Color32 = Color32::from_rgb(220, 226, 236);
pub const TEXT: Color32 = Color32::from_rgb(31, 41, 55);
pub const MUTED: Color32 = Color32::from_rgb(100, 116, 139);
pub const DISABLED_TEXT: Color32 = Color32::from_rgb(148, 163, 184);

pub const INFO_BG: Color32 = Color32::from_rgb(239, 246, 255);
pub const INFO_BORDER: Color32 = Color32::from_rgb(191, 219, 254);
pub const INFO_TEXT: Color32 = Color32::from_rgb(30, 64, 175);
pub const SUCCESS_BG: Color32 = Color32::from_rgb(236, 253, 243);
pub const SUCCESS_BORDER: Color32 = Color32::from_rgb(167, 227, 188);
pub const SUCCESS_TEXT: Color32 = Color32::from_rgb(22, 101, 52);
pub const WARN_BG: Color32 = Color32::from_rgb(255, 251, 235);
pub const WARN_BORDER: Color32 = Color32::from_rgb(252, 211, 77);
pub const WARN_TEXT: Color32 = Color32::from_rgb(146, 64, 14);
pub const ERROR_BG: Color32 = Color32::from_rgb(254, 242, 242);
pub const ERROR_BORDER: Color32 = Color32::from_rgb(252, 165, 165);
pub const ERROR_TEXT: Color32 = Color32::from_rgb(153, 27, 27);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    Success,
    Warning,
    Error,
}

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from("bold")))
}

pub fn text(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value.into()).font(font_regular(size)).color(TEXT)
}

pub fn bold(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value.into()).font(font_bold(size)).color(TEXT)
}

pub fn muted(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value.into()).font(font_regular(size)).color(MUTED)
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    install_style(ctx);
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold_family = proportional.clone();

    // Prefer a system font that covers Latin and Arabic. The bundled egui fonts stay as
    // fallbacks so symbols and less common scripts keep working.
    const REGULAR_CANDIDATES: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    ];
    const BOLD_CANDIDATES: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeuib.ttf",
        "C:\\Windows\\Fonts\\arialbd.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    ];
    if let Some(bytes) = read_first_font(REGULAR_CANDIDATES) {
        fonts
            .font_data
            .insert("app-font".into(), FontData::from_owned(bytes).into());
        proportional.insert(0, "app-font".into());
    }
    if let Some(bytes) = read_first_font(BOLD_CANDIDATES) {
        fonts
            .font_data
            .insert("app-font-bold".into(), FontData::from_owned(bytes).into());
        bold_family.insert(0, "app-font-bold".into());
    }

    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts
        .families
        .insert(FontFamily::Name(Arc::from("bold")), bold_family);
    ctx.set_fonts(fonts);
}

fn read_first_font(candidates: &[&str]) -> Option<Vec<u8>> {
    candidates.iter().find_map(|path| fs::read(path).ok())
}

fn install_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.scroll.bar_width = 8.0;

    let visuals = &mut style.visuals;
    *visuals = egui::Visuals::light();
    visuals.panel_fill = CONTENT_BG;
    visuals.window_fill = CARD_BG;
    visuals.extreme_bg_color = CARD_BG;
    visuals.faint_bg_color = SOFT_BG;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = PRIMARY;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    visuals.widgets.noninteractive.bg_fill = CARD_BG;
    visuals.widgets.noninteractive.weak_bg_fill = CARD_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = CARD_BG;
    visuals.widgets.inactive.weak_bg_fill = SOFT_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(238, 242, 248);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(238, 242, 248);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(185, 195, 211));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = Color32::from_rgb(230, 236, 245);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(230, 236, 245);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = Color32::from_rgb(238, 242, 248);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(238, 242, 248);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);

    ctx.set_style(style);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let inner_width = (width - 36.0).max(120.0);
    Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(12)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(inner_width);
            ui.set_min_width(inner_width);
            add(ui)
        })
        .inner
}

pub fn soft_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let inner_width = (width - 24.0).max(80.0);
    Frame::new()
        .fill(SOFT_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(inner_width);
            ui.set_min_width(inner_width);
            add(ui)
        })
        .inner
}

pub fn banner(ui: &mut Ui, kind: BannerKind, message: &str) {
    let (fill, border, color) = match kind {
        BannerKind::Info => (INFO_BG, INFO_BORDER, INFO_TEXT),
        BannerKind::Success => (SUCCESS_BG, SUCCESS_BORDER, SUCCESS_TEXT),
        BannerKind::Warning => (WARN_BG, WARN_BORDER, WARN_TEXT),
        BannerKind::Error => (ERROR_BG, ERROR_BORDER, ERROR_TEXT),
    };
    let width = ui.available_width();
    let inner_width = (width - 24.0).max(60.0);
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(inner_width);
            ui.set_min_width(inner_width);
            ui.add(
                Label::new(
                    RichText::new(message)
                        .font(font_regular(14.0))
                        .color(color),
                )
                .wrap(),
            );
        });
}

pub fn divider(ui: &mut Ui) {
    ui.add_space(2.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER);
    ui.add_space(2.0);
}

pub fn primary_button(ui: &mut Ui, label: &str, width: f32, enabled: bool) -> Response {
    let fill = if enabled { PRIMARY } else { PRIMARY_DISABLED };
    let text_color = if enabled { Color32::WHITE } else { DISABLED_TEXT };
    let response = ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).font(font_bold(14.0)).color(text_color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(Vec2::new(width, 36.0)),
    );
    if enabled && response.hovered() {
        // A soft hover underline keeps the custom red button responsive without changing its fill.
        let rect = response.rect;
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.5_f32, PRIMARY_HOVER),
            egui::StrokeKind::Inside,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

pub fn secondary_button(ui: &mut Ui, label: &str, width: f32, enabled: bool) -> Response {
    let text_color = if enabled { TEXT } else { DISABLED_TEXT };
    let response = ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).font(font_bold(13.0)).color(text_color))
            .fill(CARD_BG)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8)
            .min_size(Vec2::new(width, 32.0)),
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

pub fn danger_button(ui: &mut Ui, label: &str, width: f32, enabled: bool) -> Response {
    let fill = if enabled { Color32::from_rgb(254, 242, 242) } else { SOFT_BG };
    let text_color = if enabled { ERROR_TEXT } else { DISABLED_TEXT };
    let stroke_color = if enabled { Color32::from_rgb(248, 180, 180) } else { BORDER };
    let response = ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).font(font_bold(14.0)).color(text_color))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke_color))
            .corner_radius(8)
            .min_size(Vec2::new(width, 36.0)),
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

pub fn chip(ui: &mut Ui, label: &str, selected: bool, enabled: bool) -> Response {
    let (fill, text_color, stroke_color) = if !enabled {
        (SOFT_BG, DISABLED_TEXT, BORDER)
    } else if selected {
        (PRIMARY, Color32::WHITE, PRIMARY)
    } else {
        (CARD_BG, TEXT, BORDER)
    };
    let response = ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).font(font_bold(13.0)).color(text_color))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke_color))
            .corner_radius(15)
            .min_size(Vec2::new(0.0, 30.0)),
    );
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

pub fn segmented(ui: &mut Ui, labels: &[&str], selected: usize, enabled: bool) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (index, label) in labels.iter().enumerate() {
            let is_selected = index == selected;
            let (fill, text_color, stroke_color) = if is_selected {
                (PRIMARY, Color32::WHITE, PRIMARY)
            } else {
                (CARD_BG, TEXT, BORDER)
            };
            let button = Button::new(
                RichText::new(*label)
                    .font(font_bold(14.0))
                    .color(if enabled { text_color } else { DISABLED_TEXT }),
            )
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke_color))
            .corner_radius(8)
            .min_size(Vec2::new(122.0, 34.0));
            let response = ui.add_enabled(enabled, button);
            if enabled && response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() && !is_selected {
                clicked = Some(index);
            }
        }
    });
    clicked
}

pub fn input_frame<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let inner_width = (width - 20.0).max(20.0);
    Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(inner_width);
            ui.set_min_width(inner_width);
            add(ui)
        })
        .inner
}

pub fn text_input(ui: &mut Ui, hint: &str, width: f32, value: &mut String) -> Response {
    input_frame(ui, width, |ui| {
        ui.add(
            TextEdit::singleline(value)
                .frame(false)
                .font(font_regular(15.0))
                .text_color(TEXT)
                .hint_text(RichText::new(hint).font(font_regular(14.0)).color(MUTED))
                .desired_width(ui.available_width())
                .margin(Margin::ZERO),
        )
    })
}

pub fn combo_box(ui: &mut Ui, id: &str, selected: &mut usize, options: &[&str], width: f32) {
    let current = options.get(*selected).copied().unwrap_or_default();
    ComboBox::from_id_salt(id)
        .selected_text(
            RichText::new(current)
                .font(font_regular(14.0))
                .color(TEXT),
        )
        .width(width)
        .show_ui(ui, |ui| {
            ui.set_min_width(width);
            for (index, label) in options.iter().enumerate() {
                ui.selectable_value(
                    selected,
                    index,
                    RichText::new(*label).font(font_regular(14.0)).color(TEXT),
                );
            }
        });
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        egui::Checkbox::new(
            checked,
            RichText::new(label)
                .font(font_regular(14.0))
                .color(if enabled { TEXT } else { DISABLED_TEXT }),
        ),
    )
}

pub fn progress_bar(ui: &mut Ui, fraction: f32, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = CornerRadius::same((height / 2.0).clamp(0.0, 255.0) as u8);
    let fraction = fraction.clamp(0.0, 1.0);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, Color32::from_rgb(228, 233, 242));
    if fraction > 0.0 {
        let mut fill_rect = rect;
        fill_rect.set_width((rect.width() * fraction).max(height));
        if fill_rect.width() > rect.width() {
            fill_rect.set_width(rect.width());
        }
        painter.rect_filled(fill_rect, radius, PRIMARY);
    }
    let label = format!("{:.0}%", fraction * 100.0);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font_bold(12.5),
        if fraction > 0.5 { Color32::WHITE } else { TEXT },
    );
}

pub fn sidebar_nav(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
    let fill = if selected {
        SIDEBAR_ACTIVE
    } else if response.hovered() {
        SIDEBAR_HOVER
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    if selected {
        let bar = egui::Rect::from_min_size(
            rect.left_top() + Vec2::new(0.0, 8.0),
            Vec2::new(3.0, 24.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), PRIMARY);
    }
    painter.text(
        rect.left_center() + Vec2::new(16.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        font_bold(15.0),
        if selected { Color32::WHITE } else { SIDEBAR_TEXT },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

