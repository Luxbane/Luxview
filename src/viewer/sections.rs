//! The Sections list in the sidebar: the document's outline as an expandable
//! tree, with the section being read highlighted.

use crate::pdf::outline::{OutlineNode, ancestors, current_section, has_children, visible_rows};
use crate::ui::theme::palette;
use eframe::egui::{self, Align, FontId, Sense, Stroke};

const INDENT_BASE: f32 = 10.0;
const INDENT_STEP: f32 = 16.0;
const ARROW_WIDTH: f32 = 22.0;
const RIGHT_PADDING: f32 = 14.0;
const ROW_PADDING: f32 = 7.0;

/// A click on a section: the target page and the position on it (points from
/// the page bottom), when the PDF gives one.
pub type Target = (usize, Option<f32>);

pub struct SectionsPanel {
    expanded: Vec<bool>,
    /// The section the list last followed, to react when it changes.
    followed: Option<usize>,
}

impl SectionsPanel {
    pub fn new(section_count: usize) -> Self {
        Self {
            expanded: vec![false; section_count],
            followed: None,
        }
    }

    /// True when every section that has children is open.
    pub fn all_expanded(&self, nodes: &[OutlineNode]) -> bool {
        (0..nodes.len()).all(|i| !has_children(nodes, i) || self.expanded[i])
    }

    /// Opens everything, or closes everything if it is all open already.
    pub fn toggle_all(&mut self, nodes: &[OutlineNode]) {
        let open = !self.all_expanded(nodes);
        for i in 0..nodes.len() {
            if has_children(nodes, i) {
                self.expanded[i] = open;
            }
        }
    }

    /// Draws the list. Returns the section the user clicked, if it has a page.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        nodes: &[OutlineNode],
        detected: bool,
        current_page: usize,
    ) -> Option<Target> {
        let current = current_section(nodes, current_page);
        let changed = current != self.followed;
        if changed {
            self.followed = current;
            if let Some(index) = current {
                // Open the path down to the current section so it is visible.
                for ancestor in ancestors(nodes, index) {
                    self.expanded[ancestor] = true;
                }
            }
        }

        let rows = visible_rows(nodes, &self.expanded);
        let mut target = None;
        egui::ScrollArea::vertical()
            .id_salt("luxview-sections-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(INDENT_BASE);
                    let muted = palette(ui.ctx()).text_muted;
                    let caption = if detected {
                        "Sections (detected from text)"
                    } else {
                        "Sections"
                    };
                    ui.label(egui::RichText::new(caption).small().color(muted));
                });
                ui.add_space(2.0);
                for index in rows {
                    let is_current = current == Some(index);
                    if let Some(hit) = self.row(ui, nodes, index, is_current, changed) {
                        target = Some(hit);
                    }
                }
                ui.add_space(12.0);
            });
        target
    }

    fn row(
        &mut self,
        ui: &mut egui::Ui,
        nodes: &[OutlineNode],
        index: usize,
        is_current: bool,
        scroll_into_view: bool,
    ) -> Option<Target> {
        let node = &nodes[index];
        let indent = INDENT_BASE + node.depth as f32 * INDENT_STEP;
        let wrap_width = (ui.available_width() - indent - ARROW_WIDTH - RIGHT_PADDING).max(40.0);
        let colors = palette(ui.ctx());
        let color = if is_current { colors.text_strong } else { colors.text };
        let galley = ui
            .painter()
            .layout(node.title.clone(), FontId::proportional(14.0), color, wrap_width);

        let height = galley.size().y + 2.0 * ROW_PADDING;
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
        let painter = ui.painter();

        if response.hovered() {
            painter.rect_filled(rect, 0.0, colors.hover);
        } else if is_current {
            painter.rect_filled(rect, 0.0, colors.current_row);
        }
        if is_current {
            let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
            painter.rect_filled(bar, 0.0, colors.accent);
            if scroll_into_view {
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
        }

        let expandable = has_children(nodes, index);
        if expandable {
            // A chevron: right when closed, down when open.
            let c = egui::pos2(rect.min.x + indent + ARROW_WIDTH / 2.0 - 2.0, rect.min.y + ROW_PADDING + 8.0);
            let points = if self.expanded[index] {
                vec![c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, 2.0), c + egui::vec2(4.0, -2.0)]
            } else {
                vec![c + egui::vec2(-2.0, -4.0), c + egui::vec2(2.0, 0.0), c + egui::vec2(-2.0, 4.0)]
            };
            painter.add(egui::Shape::line(points, Stroke::new(1.6, color)));
        }
        painter.galley(
            egui::pos2(rect.min.x + indent + ARROW_WIDTH, rect.min.y + ROW_PADDING),
            galley,
            color,
        );

        if response.clicked() {
            let on_arrow = response
                .interact_pointer_pos()
                .is_some_and(|p| p.x < rect.min.x + indent + ARROW_WIDTH);
            if expandable && on_arrow {
                self.expanded[index] = !self.expanded[index];
            } else if let Some(page) = node.page {
                return Some((page, node.y_pt));
            } else if expandable {
                self.expanded[index] = !self.expanded[index];
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(depth: usize) -> OutlineNode {
        OutlineNode {
            title: String::new(),
            depth,
            page: Some(0),
            y_pt: None,
        }
    }

    #[test]
    fn toggle_all_opens_everything_then_closes_it() {
        // 0 A / 1   B / 2     C / 3 D
        let nodes = vec![node(0), node(1), node(2), node(0)];
        let mut panel = SectionsPanel::new(nodes.len());
        assert!(!panel.all_expanded(&nodes));

        panel.toggle_all(&nodes);
        assert!(panel.all_expanded(&nodes));
        assert_eq!(panel.expanded, vec![true, true, false, false]); // leaves stay closed

        panel.toggle_all(&nodes);
        assert!(!panel.all_expanded(&nodes));
        assert_eq!(panel.expanded, vec![false; 4]);
    }

    #[test]
    fn a_flat_outline_counts_as_fully_expanded() {
        let nodes = vec![node(0), node(0)];
        let panel = SectionsPanel::new(2);
        assert!(panel.all_expanded(&nodes));
    }
}
