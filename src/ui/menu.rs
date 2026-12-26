//! Rows for pop-up menus, with a tick in front of the active choice.

use super::theme::palette;
use eframe::egui::{self, Response, Sense, Shape, Stroke, Ui, pos2, vec2};

pub const ROW_HEIGHT: f32 = 32.0;
const MIN_WIDTH: f32 = 220.0;

/// One row of a menu. Disabled rows are dimmed and ignore clicks.
pub fn menu_item(ui: &mut Ui, label: &str, checked: bool, enabled: bool) -> Response {
    let colors = palette(ui.ctx());
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width().max(MIN_WIDTH), ROW_HEIGHT), sense);
    let painter = ui.painter();
    if enabled && response.hovered() {
        painter.rect_filled(rect, 4.0, colors.hover);
    }
    let color = if enabled { colors.text } else { colors.icon_disabled };
    if checked {
        let c = pos2(rect.min.x + 16.0, rect.center().y);
        painter.add(Shape::line(
            vec![c + vec2(-4.5, 0.0), c + vec2(-1.5, 3.5), c + vec2(5.0, -4.0)],
            Stroke::new(1.8, color),
        ));
    }
    painter.text(
        pos2(rect.min.x + 34.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        color,
    );
    response
}

/// A small muted caption above a group of rows.
pub fn menu_caption(ui: &mut Ui, text: &str) {
    let colors = palette(ui.ctx());
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).small().color(colors.text_muted));
    ui.add_space(2.0);
}
