//! The floating "find in document" bar, in the top-right corner of the page area.

use super::icons::{Icon, icon_button};
use super::theme::palette;
use crate::viewer::Viewer;
use eframe::egui::{
    self, Align, Id, Key, Label, Layout, Rect, RichText, Stroke, TextEdit, Ui, UiBuilder, pos2,
    vec2,
};

const WIDTH: f32 = 380.0;
const HEIGHT: f32 = 44.0;
/// Keeps the bar clear of the page area's scrollbar.
const RIGHT_MARGIN: f32 = 28.0;

pub struct FindBar {
    open: bool,
    text: String,
    /// Give the text box keyboard focus on the next frame.
    focus: bool,
    input_id: Id,
}

impl Default for FindBar {
    fn default() -> Self {
        Self::new()
    }
}

impl FindBar {
    pub fn new() -> Self {
        Self {
            open: false,
            text: String::new(),
            focus: false,
            input_id: Id::unique("luxview-find-input"),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Shows the bar and focuses its text box. If it was closed, the text
    /// typed last time is searched for again.
    pub fn open(&mut self, viewer: &mut Viewer) {
        let was_open = self.open;
        self.open = true;
        self.focus = true;
        if !was_open && !self.text.trim().is_empty() {
            viewer.start_search(&self.text);
        }
    }

    /// Hides the bar and removes the highlights.
    pub fn close(&mut self, viewer: &mut Viewer) {
        self.open = false;
        viewer.clear_search();
    }

    /// Forgets everything, for when another document is opened.
    pub fn reset(&mut self) {
        self.open = false;
        self.text.clear();
    }

    /// Draws the bar over `area` and applies what the user does with it.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, viewer: &mut Viewer) {
        let width = WIDTH.min((area.width() - 2.0 * RIGHT_MARGIN).max(240.0));
        let rect = Rect::from_min_size(
            pos2(area.max.x - width - RIGHT_MARGIN, area.min.y + 10.0),
            vec2(width, HEIGHT),
        );
        let builder = UiBuilder::new()
            .id_salt("luxview-find-bar")
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center));

        let mut close = false;
        let colors = palette(ui.ctx());
        ui.scope_builder(builder, |ui| {
            ui.painter().rect_filled(rect, 8.0, colors.raised);
            ui.painter().rect_stroke(
                rect,
                8.0,
                Stroke::new(1.0, colors.raised_border),
                egui::StrokeKind::Inside,
            );
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(12.0);

            let edit_width = (width - 12.0 - 64.0 - 3.0 * 36.0 - 12.0).max(60.0);
            let response = ui.add(
                TextEdit::singleline(&mut self.text)
                    .id(self.input_id)
                    .hint_text("Find in document")
                    .frame(egui::Frame::NONE)
                    .desired_width(edit_width),
            );
            if self.focus {
                response.request_focus();
                self.focus = false;
            }
            if response.changed() {
                viewer.start_search(&self.text);
            }
            // Enter goes to the next match (Shift+Enter: the previous one) and
            // keeps the text box focused so it can be pressed again.
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                if ui.input(|i| i.modifiers.shift) {
                    viewer.search_previous();
                } else {
                    viewer.search_next();
                }
                self.focus = true;
                ui.ctx().request_repaint();
            }

            let (current, total) = viewer.search_progress();
            let status = if self.text.trim().is_empty() {
                String::new()
            } else {
                format!("{current} / {total}")
            };
            ui.add_sized(
                [64.0, 28.0],
                Label::new(RichText::new(status).color(colors.text_muted)),
            );

            let has_matches = total > 0;
            if icon_button(ui, Icon::ChevronUp, "Previous match (Shift+Enter)", has_matches).clicked() {
                viewer.search_previous();
            }
            if icon_button(ui, Icon::ChevronDown, "Next match (Enter)", has_matches).clicked() {
                viewer.search_next();
            }
            if icon_button(ui, Icon::Close, "Close (Esc)", true).clicked() {
                close = true;
            }
        });
        if close {
            self.close(viewer);
        }
    }
}
