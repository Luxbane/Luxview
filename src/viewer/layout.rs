//! Vertical page layout: where each page sits, which pages are on screen,
//! and which page counts as "current". Pure geometry, no UI types.

use crate::pdf::image_ops::Rotation;
use crate::pdf::worker::PageSize;
use std::ops::Range;

/// Space between pages.
pub const PAGE_GAP: f32 = 12.0;
/// Space around the whole stack of pages.
pub const MARGIN: f32 = 12.0;

/// Page size in points after the viewer rotation is applied.
pub fn rotated_size(size: &PageSize, rotation: Rotation) -> (f32, f32) {
    if rotation.swaps_axes() {
        (size.height_pt, size.width_pt)
    } else {
        (size.width_pt, size.height_pt)
    }
}

/// Items that overlap the vertical window `[scroll_y, scroll_y + height)`, for
/// a list whose items are stacked top to bottom without overlapping.
/// `tops` must be ascending and `bottom_of(i)` the bottom edge of item `i`.
pub fn visible_range_of(
    tops: &[f32],
    bottom_of: impl Fn(usize) -> f32,
    scroll_y: f32,
    height: f32,
) -> Range<usize> {
    let n = tops.len();
    let y_end = scroll_y + height;
    // First item whose bottom edge is below the top of the window.
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if bottom_of(mid) > scroll_y {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let start = lo;
    // Items whose top edge is above the bottom of the window.
    let end = tops.partition_point(|&top| top < y_end);
    if start < end { start..end } else { start.min(n)..start.min(n) }
}

/// Scroll offset that brings the item `[top, top + height)` into view, centred.
/// `None` when it is already fully visible.
pub fn scroll_to_reveal(top: f32, height: f32, scroll_y: f32, viewport_h: f32) -> Option<f32> {
    if top >= scroll_y && top + height <= scroll_y + viewport_h {
        None
    } else {
        Some((top + height / 2.0 - viewport_h / 2.0).max(0.0))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageLayout {
    /// Top edge of each page, in content coordinates.
    pub tops: Vec<f32>,
    /// `[width, height]` of each page on screen.
    pub sizes: Vec<[f32; 2]>,
    /// Width of the widest page.
    pub content_width: f32,
    /// Height of the whole scrollable content.
    pub total_height: f32,
}

impl PageLayout {
    /// `scale` is screen pixels per PDF point.
    pub fn compute(pages: &[PageSize], rotation: Rotation, scale: f32) -> Self {
        let mut tops = Vec::with_capacity(pages.len());
        let mut sizes = Vec::with_capacity(pages.len());
        let mut content_width = 0.0f32;
        let mut y = MARGIN;
        for page in pages {
            let (w, h) = rotated_size(page, rotation);
            let (w, h) = (w * scale, h * scale);
            tops.push(y);
            sizes.push([w, h]);
            content_width = content_width.max(w);
            y += h + PAGE_GAP;
        }
        let total_height = if pages.is_empty() {
            2.0 * MARGIN
        } else {
            y - PAGE_GAP + MARGIN
        };
        Self {
            tops,
            sizes,
            content_width,
            total_height,
        }
    }

    pub fn page_count(&self) -> usize {
        self.tops.len()
    }

    fn bottom(&self, page: usize) -> f32 {
        self.tops[page] + self.sizes[page][1]
    }

    /// Pages that overlap the vertical window `[scroll_y, scroll_y + height)`.
    pub fn visible_range(&self, scroll_y: f32, height: f32) -> Range<usize> {
        visible_range_of(&self.tops, |page| self.bottom(page), scroll_y, height)
    }

    /// The page showing the largest part of the window (ties go to the first).
    pub fn current_page(&self, scroll_y: f32, height: f32) -> usize {
        let n = self.page_count();
        if n == 0 {
            return 0;
        }
        let range = self.visible_range(scroll_y, height);
        if range.is_empty() {
            return n - 1;
        }
        let y_end = scroll_y + height;
        let mut best = range.start;
        let mut best_overlap = f32::MIN;
        for page in range {
            let overlap = self.bottom(page).min(y_end) - self.tops[page].max(scroll_y);
            if overlap > best_overlap + 0.5 {
                best = page;
                best_overlap = overlap;
            }
        }
        best
    }

    /// Scroll offset that puts the top of `page` at the top of the window.
    pub fn offset_of_page(&self, page: usize) -> f32 {
        match self.tops.get(page) {
            Some(top) => (top - MARGIN).max(0.0),
            None => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(n: usize) -> Vec<PageSize> {
        vec![
            PageSize {
                width_pt: 100.0,
                height_pt: 200.0,
            };
            n
        ]
    }

    #[test]
    fn stacks_pages_with_gaps_and_margins() {
        let l = PageLayout::compute(&pages(2), Rotation::Deg0, 1.0);
        assert_eq!(l.tops, vec![12.0, 224.0]);
        assert_eq!(l.sizes, vec![[100.0, 200.0], [100.0, 200.0]]);
        assert_eq!(l.content_width, 100.0);
        assert_eq!(l.total_height, 436.0);
    }

    #[test]
    fn scale_multiplies_page_sizes_but_not_gaps() {
        let l = PageLayout::compute(&pages(2), Rotation::Deg0, 2.0);
        assert_eq!(l.sizes[0], [200.0, 400.0]);
        assert_eq!(l.tops, vec![12.0, 12.0 + 400.0 + 12.0]);
    }

    #[test]
    fn rotation_swaps_page_dimensions() {
        let l = PageLayout::compute(&pages(1), Rotation::Deg90, 1.0);
        assert_eq!(l.sizes[0], [200.0, 100.0]);
        assert_eq!(l.content_width, 200.0);
    }

    #[test]
    fn empty_document_has_only_margins() {
        let l = PageLayout::compute(&[], Rotation::Deg0, 1.0);
        assert_eq!(l.page_count(), 0);
        assert_eq!(l.total_height, 24.0);
        assert!(l.visible_range(0.0, 500.0).is_empty());
        assert_eq!(l.current_page(0.0, 500.0), 0);
    }

    #[test]
    fn visible_range_follows_the_scroll_window() {
        // Pages occupy [12,212], [224,424], [436,636], [648,848].
        let l = PageLayout::compute(&pages(4), Rotation::Deg0, 1.0);
        assert_eq!(l.visible_range(0.0, 100.0), 0..1);
        assert_eq!(l.visible_range(0.0, 300.0), 0..2);
        assert_eq!(l.visible_range(215.0, 100.0), 1..2); // inside the gap below page 0
        assert_eq!(l.visible_range(400.0, 100.0), 1..3);
        assert_eq!(l.visible_range(0.0, 10_000.0), 0..4);
        assert!(l.visible_range(5_000.0, 100.0).is_empty());
    }

    #[test]
    fn current_page_is_the_one_with_most_visible_area() {
        let l = PageLayout::compute(&pages(4), Rotation::Deg0, 1.0);
        assert_eq!(l.current_page(0.0, 300.0), 0); // 200 vs 76 visible
        assert_eq!(l.current_page(150.0, 300.0), 1); // 62 vs 200 visible: page 1 wins
        assert_eq!(l.current_page(430.0, 100.0), 2);
    }

    #[test]
    fn reveal_does_nothing_for_a_fully_visible_item() {
        assert_eq!(scroll_to_reveal(100.0, 50.0, 80.0, 400.0), None);
        assert_eq!(scroll_to_reveal(80.0, 320.0, 80.0, 320.0), None);
    }

    #[test]
    fn reveal_centres_an_item_that_is_below_or_above() {
        // Item [1000, 1100), window of 400: centre it -> 1050 - 200.
        assert_eq!(scroll_to_reveal(1000.0, 100.0, 0.0, 400.0), Some(850.0));
        // Partly visible counts as not visible.
        assert_eq!(scroll_to_reveal(350.0, 100.0, 0.0, 400.0), Some(200.0));
        // Above the window.
        assert_eq!(scroll_to_reveal(100.0, 100.0, 900.0, 400.0), Some(0.0));
    }

    #[test]
    fn offset_of_page_puts_its_top_at_the_window_top() {
        let l = PageLayout::compute(&pages(3), Rotation::Deg0, 1.0);
        assert_eq!(l.offset_of_page(0), 0.0);
        assert_eq!(l.offset_of_page(1), 212.0);
        assert_eq!(l.offset_of_page(99), 0.0);
    }
}
