//! Where everything goes in the presenter view and its grid of slides.
//! Pure geometry, so it can be checked for any screen size.

use eframe::egui::{Rect, pos2, vec2};
use std::ops::Range;

const MARGIN: f32 = 28.0;
const TOP_BAR_HEIGHT: f32 = 48.0;
const TIMER_ROW_HEIGHT: f32 = 40.0;
const TOOLS_ROW_HEIGHT: f32 = 48.0;
const NAV_ROW_HEIGHT: f32 = 64.0;
const COLUMN_GAP: f32 = 28.0;
/// Share of the width taken by the current slide's column.
const LEFT_SHARE: f32 = 0.64;
const NEXT_LABEL_HEIGHT: f32 = 28.0;
const HINT_HEIGHT: f32 = 28.0;

/// The areas of the presenter view, in window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConsoleLayout {
    /// Buttons across the top: display settings, end of the show.
    pub top_bar: Rect,
    /// Timer on the left, clock on the right, above the current slide.
    pub timer_row: Rect,
    /// Where the current slide fits.
    pub slide_area: Rect,
    /// The grid and black-screen buttons under the slide.
    pub tools_row: Rect,
    /// Previous, "Slide n of m", next.
    pub nav_row: Rect,
    /// The vertical line between the two columns.
    pub divider_x: f32,
    pub next_label: Rect,
    /// Where the next slide fits.
    pub next_area: Rect,
    /// Room under the next slide for the typed slide number.
    pub hint_row: Rect,
}

pub fn layout(window: Rect) -> ConsoleLayout {
    let top_bar = Rect::from_min_size(window.min, vec2(window.width(), TOP_BAR_HEIGHT));
    let content = Rect::from_min_max(
        pos2(window.min.x + MARGIN, top_bar.max.y + 12.0),
        pos2(window.max.x - MARGIN, window.max.y - MARGIN),
    );
    let left_width = (content.width() - COLUMN_GAP) * LEFT_SHARE;
    let left = Rect::from_min_size(content.min, vec2(left_width, content.height()));
    let right = Rect::from_min_max(pos2(left.max.x + COLUMN_GAP, content.min.y), content.max);

    let timer_row = Rect::from_min_size(left.min, vec2(left.width(), TIMER_ROW_HEIGHT));
    let nav_row = Rect::from_min_max(pos2(left.min.x, left.max.y - NAV_ROW_HEIGHT), left.max);
    let tools_row = Rect::from_min_max(
        pos2(left.min.x, nav_row.min.y - TOOLS_ROW_HEIGHT),
        pos2(left.max.x, nav_row.min.y),
    );
    let slide_area = Rect::from_min_max(
        pos2(left.min.x, timer_row.max.y + 8.0),
        pos2(left.max.x, tools_row.min.y - 8.0),
    );

    let next_label = Rect::from_min_size(right.min, vec2(right.width(), NEXT_LABEL_HEIGHT));
    let room_below = right.height() - NEXT_LABEL_HEIGHT - 8.0 - HINT_HEIGHT - 16.0;
    let next_height = (right.width() * 0.75).min(room_below).max(40.0);
    let next_area = Rect::from_min_size(
        pos2(right.min.x, next_label.max.y + 8.0),
        vec2(right.width(), next_height),
    );
    let hint_row = Rect::from_min_size(
        pos2(right.min.x, next_area.max.y + 16.0),
        vec2(right.width(), HINT_HEIGHT),
    );

    ConsoleLayout {
        top_bar,
        timer_row,
        slide_area,
        tools_row,
        nav_row,
        divider_x: left.max.x + COLUMN_GAP / 2.0,
        next_label,
        next_area,
        hint_row,
    }
}

/// How far the highlight around a slide in the grid reaches beyond the slide.
pub const SELECTION_OUTSET: f32 = 3.0;
/// Space around the whole grid, so that the highlight of a slide in the first
/// row or column is not cut off by the edge of the scrolling area.
pub const GRID_PADDING: f32 = 10.0;
const GRID_GAP: f32 = 18.0;
/// Height reserved under each grid cell for its number.
pub const GRID_LABEL_HEIGHT: f32 = 26.0;
const TARGET_CELL_WIDTH: f32 = 230.0;
const MAX_CELL_WIDTH: f32 = 320.0;

/// The grid of all slides: cells in rows, each with its number underneath.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLayout {
    pub columns: usize,
    pub cell_width: f32,
    pub cell_height: f32,
    count: usize,
}

impl GridLayout {
    /// `aspect` is the slide's width over its height.
    pub fn new(available_width: f32, aspect: f32, count: usize) -> Self {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            16.0 / 9.0
        };
        let columns = (((available_width + GRID_GAP) / (TARGET_CELL_WIDTH + GRID_GAP)).floor() as usize).max(1);
        let cell_width = ((available_width - GRID_GAP * (columns - 1) as f32) / columns as f32)
            .clamp(40.0, MAX_CELL_WIDTH);
        Self {
            columns,
            cell_width,
            cell_height: cell_width / aspect,
            count,
        }
    }

    fn row_height(&self) -> f32 {
        self.cell_height + GRID_LABEL_HEIGHT + GRID_GAP
    }

    pub fn rows(&self) -> usize {
        self.count.div_ceil(self.columns)
    }

    pub fn total_height(&self) -> f32 {
        self.rows() as f32 * self.row_height()
    }

    /// The image area of cell `index`, relative to the top-left of the grid.
    pub fn cell_rect(&self, index: usize) -> Rect {
        let (row, column) = (index / self.columns, index % self.columns);
        let x = column as f32 * (self.cell_width + GRID_GAP);
        let y = row as f32 * self.row_height();
        Rect::from_min_size(pos2(x, y), vec2(self.cell_width, self.cell_height))
    }

    /// The cells in the rows that overlap the window `[scroll_y, scroll_y + height)`.
    pub fn visible(&self, scroll_y: f32, height: f32) -> Range<usize> {
        if self.count == 0 {
            return 0..0;
        }
        let row_height = self.row_height();
        let first_row = (scroll_y / row_height).floor().max(0.0) as usize;
        let last_row = ((scroll_y + height) / row_height).ceil().max(0.0) as usize;
        let start = (first_row * self.columns).min(self.count);
        let end = (last_row * self.columns).min(self.count);
        start..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height))
    }

    fn all_areas(l: &ConsoleLayout) -> [Rect; 8] {
        [
            l.top_bar,
            l.timer_row,
            l.slide_area,
            l.tools_row,
            l.nav_row,
            l.next_label,
            l.next_area,
            l.hint_row,
        ]
    }

    #[test]
    fn everything_fits_inside_the_window_on_common_screens() {
        for (w, h) in [(1920.0, 1080.0), (1536.0, 864.0), (1366.0, 768.0), (1280.0, 720.0), (1024.0, 600.0)] {
            let win = window(w, h);
            let l = layout(win);
            for area in all_areas(&l) {
                assert!(win.contains_rect(area), "{area:?} outside {win:?} at {w}x{h}");
            }
            assert!(l.divider_x > 0.0 && l.divider_x < w);
        }
    }

    #[test]
    fn the_current_slide_gets_a_generous_area() {
        let l = layout(window(1920.0, 1080.0));
        assert!(l.slide_area.width() > 1000.0, "{:?}", l.slide_area);
        assert!(l.slide_area.height() > 500.0, "{:?}", l.slide_area);
        let small = layout(window(1024.0, 600.0));
        assert!(small.slide_area.width() > 300.0 && small.slide_area.height() > 150.0);
    }

    #[test]
    fn the_left_column_is_stacked_in_order_without_overlap() {
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0)] {
            let l = layout(window(w, h));
            assert!(l.timer_row.max.y <= l.slide_area.min.y);
            assert!(l.slide_area.max.y <= l.tools_row.min.y);
            assert!(l.tools_row.max.y <= l.nav_row.min.y);
            assert!(l.top_bar.max.y <= l.timer_row.min.y);
        }
    }

    #[test]
    fn the_right_column_is_stacked_in_order_without_overlap() {
        let l = layout(window(1920.0, 1080.0));
        assert!(l.next_label.max.y <= l.next_area.min.y);
        assert!(l.next_area.max.y <= l.hint_row.min.y);
    }

    #[test]
    fn the_two_columns_do_not_overlap_and_the_divider_lies_between_them() {
        let l = layout(window(1920.0, 1080.0));
        assert!(l.slide_area.max.x < l.divider_x);
        assert!(l.divider_x < l.next_area.min.x);
        assert!(l.timer_row.max.x < l.next_label.min.x);
    }

    #[test]
    fn the_current_slide_column_is_wider_than_the_next_slide_column() {
        let l = layout(window(1920.0, 1080.0));
        assert!(l.slide_area.width() > 1.5 * l.next_area.width());
    }

    #[test]
    fn the_grid_uses_as_many_columns_as_fit() {
        let g = GridLayout::new(1000.0, 16.0 / 9.0, 10);
        assert_eq!(g.columns, 4);
        assert!((g.cell_width - 236.5).abs() < 0.01, "{}", g.cell_width);
        assert!((g.cell_height - 236.5 * 9.0 / 16.0).abs() < 0.01);
        assert_eq!(g.rows(), 3);
    }

    #[test]
    fn a_narrow_window_still_gets_one_column() {
        let g = GridLayout::new(120.0, 16.0 / 9.0, 5);
        assert_eq!(g.columns, 1);
        assert_eq!(g.rows(), 5);
        assert!(g.cell_width >= 40.0);
    }

    #[test]
    fn grid_cells_never_exceed_the_maximum_width() {
        let g = GridLayout::new(320.0, 16.0 / 9.0, 3);
        assert!(g.cell_width <= 320.0);
    }

    #[test]
    fn grid_cells_sit_on_a_regular_lattice() {
        let g = GridLayout::new(1000.0, 4.0 / 3.0, 10);
        let first = g.cell_rect(0);
        assert_eq!(first.min, pos2(0.0, 0.0));
        let second = g.cell_rect(1);
        assert_eq!(second.min.y, 0.0);
        assert!((second.min.x - (g.cell_width + 18.0)).abs() < 0.01);
        let fifth = g.cell_rect(4); // first of the second row
        assert_eq!(fifth.min.x, 0.0);
        assert!((fifth.min.y - (g.cell_height + GRID_LABEL_HEIGHT + 18.0)).abs() < 0.01);
        assert!(g.total_height() >= g.cell_rect(9).max.y);
    }

    #[test]
    fn only_the_rows_in_view_are_listed() {
        // 4 columns, 10 cells in 3 rows.
        let g = GridLayout::new(1000.0, 16.0 / 9.0, 10);
        let row = g.cell_height + GRID_LABEL_HEIGHT + 18.0;
        assert_eq!(g.visible(0.0, 10.0), 0..4);
        assert_eq!(g.visible(0.0, row * 1.5), 0..8);
        assert_eq!(g.visible(row * 2.0 + 1.0, 100.0), 8..10);
        assert_eq!(g.visible(0.0, 100_000.0), 0..10);
    }

    #[test]
    fn the_padding_leaves_room_for_the_highlight_of_the_first_slide() {
        // The highlight is a 2 pt line drawn outside the slide: its outer edge
        // reaches the outset plus half the line's width past the slide.
        assert!(GRID_PADDING >= SELECTION_OUTSET + 2.0);
    }

    #[test]
    fn an_empty_grid_shows_nothing() {
        let g = GridLayout::new(1000.0, 16.0 / 9.0, 0);
        assert!(g.visible(0.0, 500.0).is_empty());
        assert_eq!(g.total_height(), 0.0);
    }

    #[test]
    fn a_nonsense_aspect_ratio_falls_back_to_widescreen() {
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let g = GridLayout::new(1000.0, bad, 4);
            assert!((g.cell_width / g.cell_height - 16.0 / 9.0).abs() < 0.01, "{bad}");
        }
    }
}
