//! Sidebar chrome: its colours and the arrow handle that opens and closes it.

use super::icons::{Icon, icon_button};
use super::theme::palette;
use eframe::egui::{
    self, Align, Id, Layout, Pos2, Rect, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2,
};

pub const WIDTH: f32 = 260.0;
const HEADER_HEIGHT: f32 = 44.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Sections,
    Thumbnails,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HeaderResult {
    pub select: Option<SidebarTab>,
    /// The expand-all / collapse-all button was pressed.
    pub toggle_all: bool,
}

/// Draws the tab strip. The Sections tab only appears when the document has
/// sections; the expand/collapse button only shows on that tab.
pub fn header(ui: &mut Ui, active: SidebarTab, has_sections: bool, all_expanded: bool) -> HeaderResult {
    let mut result = HeaderResult::default();
    let colors = palette(ui.ctx());
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    ui.painter().line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, colors.divider),
    );

    let tab = |ui: &mut Ui, icon: Icon, tip: &str, tab: SidebarTab, active: SidebarTab| {
        let response = icon_button(ui, icon, tip, true);
        if tab == active {
            let y = response.rect.max.y + 4.0;
            ui.painter().line_segment(
                [pos2(response.rect.min.x + 2.0, y), pos2(response.rect.max.x - 2.0, y)],
                Stroke::new(2.0, colors.accent),
            );
        }
        response.clicked().then_some(tab)
    };

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(bar.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if has_sections {
                if let Some(t) = tab(ui, Icon::Sections, "Sections", SidebarTab::Sections, active) {
                    result.select = Some(t);
                }
            }
            if let Some(t) = tab(ui, Icon::Pages, "Thumbnails", SidebarTab::Thumbnails, active) {
                result.select = Some(t);
            }
        },
    );

    if has_sections && active == SidebarTab::Sections {
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(bar.shrink2(vec2(8.0, 0.0)))
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                let (icon, tip) = if all_expanded {
                    (Icon::CollapseAll, "Collapse all")
                } else {
                    (Icon::ExpandAll, "Expand all")
                };
                if icon_button(ui, icon, tip, true).clicked() {
                    result.toggle_all = true;
                }
            },
        );
    }
    result
}

const HANDLE_WIDTH: f32 = 14.0;
const HANDLE_HEIGHT: f32 = 60.0;

/// Where the handle sits for a sidebar of `sidebar_width` (0 when closed),
/// vertically centred in `area`.
pub fn handle_rect(area: Rect, sidebar_width: f32) -> Rect {
    let left = area.min.x + sidebar_width;
    let top = area.center().y - HANDLE_HEIGHT / 2.0;
    Rect::from_min_size(pos2(left, top), vec2(HANDLE_WIDTH, HANDLE_HEIGHT))
}

/// Draws the handle (an arrow pointing the way the sidebar will move) and
/// returns true when it was clicked.
pub fn toggle_handle(ui: &mut Ui, id: Id, rect: Rect, sidebar_open: bool) -> bool {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_text(if sidebar_open {
            "Hide sidebar"
        } else {
            "Show sidebar"
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand);

    let colors = palette(ui.ctx());
    let fill = if response.hovered() {
        colors.raised_hover
    } else {
        colors.raised
    };
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: 6,
            se: 6,
        },
        fill,
    );

    let c: Pos2 = rect.center();
    let dir = if sidebar_open { -1.0 } else { 1.0 };
    ui.painter().add(Shape::line(
        vec![
            c + vec2(-2.0 * dir, -6.0),
            c + vec2(2.0 * dir, 0.0),
            c + vec2(-2.0 * dir, 6.0),
        ],
        Stroke::new(1.8, colors.icon),
    ));
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_sits_on_the_sidebar_edge_and_is_vertically_centred() {
        let area = Rect::from_min_size(pos2(10.0, 50.0), vec2(800.0, 400.0));
        let open = handle_rect(area, WIDTH);
        assert_eq!(open.min.x, 10.0 + WIDTH);
        assert_eq!(open.center().y, 250.0);

        let closed = handle_rect(area, 0.0);
        assert_eq!(closed.min.x, 10.0);
    }
}
