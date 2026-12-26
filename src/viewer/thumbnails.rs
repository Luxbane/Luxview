//! The thumbnail list shown in the sidebar: one small image per page, a page
//! number under it, the current page highlighted.

use super::cache::LruCache;
use super::layout::{scroll_to_reveal, visible_range_of};
use crate::pdf::image_ops::{PageImage, Rotation};
use crate::pdf::worker::{JobPriority, PageSize, PdfWorker, RenderJob};
use crate::ui::theme::palette;
use eframe::egui;
use std::collections::{HashMap, HashSet};

/// Space above the first and below the last thumbnail, and beside them.
const PAD: f32 = 14.0;
/// Height reserved for the page number under each thumbnail.
const LABEL_HEIGHT: f32 = 24.0;
/// Space between two thumbnails.
const ITEM_GAP: f32 = 10.0;
/// A thumbnail is never taller than this many times the available width.
const MAX_ASPECT: f32 = 1.5;
const SCROLLBAR_ALLOWANCE: f32 = 12.0;
/// Thumbnails rendered ahead of and behind the visible ones.
const PREFETCH_ITEMS: usize = 2;
const MAX_IN_FLIGHT: usize = 4;
const WIDTH_BUCKET_PX: f32 = 32.0;
const CACHE_BUDGET_BYTES: usize = 64 * 1024 * 1024;


/// Where each thumbnail sits. Pure geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThumbnailLayout {
    /// Top edge of each item (thumbnail plus label).
    pub tops: Vec<f32>,
    /// `[width, height]` of each thumbnail image.
    pub sizes: Vec<[f32; 2]>,
    pub total_height: f32,
}

impl ThumbnailLayout {
    /// `box_width` is the widest a thumbnail may be.
    pub fn compute(pages: &[PageSize], box_width: f32) -> Self {
        let mut tops = Vec::with_capacity(pages.len());
        let mut sizes = Vec::with_capacity(pages.len());
        let mut y = PAD;
        for page in pages {
            let scale = (box_width / page.width_pt)
                .min(box_width * MAX_ASPECT / page.height_pt);
            let size = [page.width_pt * scale, page.height_pt * scale];
            tops.push(y);
            sizes.push(size);
            y += size[1] + LABEL_HEIGHT + ITEM_GAP;
        }
        let total_height = if pages.is_empty() {
            2.0 * PAD
        } else {
            y - ITEM_GAP + PAD
        };
        Self {
            tops,
            sizes,
            total_height,
        }
    }

    /// Height of item `index`: its thumbnail plus the label.
    pub fn item_height(&self, index: usize) -> f32 {
        self.sizes[index][1] + LABEL_HEIGHT
    }

    pub fn visible_range(&self, scroll_y: f32, height: f32) -> std::ops::Range<usize> {
        visible_range_of(
            &self.tops,
            |i| self.tops[i] + self.item_height(i),
            scroll_y,
            height,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ThumbKey {
    page: usize,
    width_px: u32,
}

pub struct Thumbnails {
    cache: LruCache<ThumbKey, egui::TextureHandle>,
    pending: HashSet<ThumbKey>,
    failed: HashSet<ThumbKey>,
    job_keys: HashMap<u64, ThumbKey>,
    layout: ThumbnailLayout,
    layout_key: Option<(u32, usize)>,
    /// Scroll offset to apply on the next frame.
    scroll_to: Option<f32>,
    /// The page that was current when the list last followed it.
    followed_page: Option<usize>,
}

impl Default for Thumbnails {
    fn default() -> Self {
        Self::new()
    }
}

impl Thumbnails {
    pub fn new() -> Self {
        Self {
            cache: LruCache::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            job_keys: HashMap::new(),
            layout: ThumbnailLayout::default(),
            layout_key: None,
            scroll_to: None,
            followed_page: None,
        }
    }

    /// Stores a finished thumbnail render.
    pub fn accept(&mut self, ctx: &egui::Context, job: &RenderJob, image: Result<PageImage, String>) {
        let Some(key) = self.job_keys.remove(&job.id) else {
            return;
        };
        self.pending.remove(&key);
        match image {
            Ok(img) => {
                let color = egui::ColorImage::from_rgba_premultiplied(
                    [img.width as usize, img.height as usize],
                    &img.rgba,
                );
                let name = format!("thumb-{}-{}", key.page, key.width_px);
                let texture = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
                let cost = img.width as usize * img.height as usize * 4;
                self.cache.insert(key, texture, cost);
            }
            Err(_) => {
                self.failed.insert(key);
            }
        }
    }

    /// Draws the list in the available space. Returns the page the user clicked.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        worker: &PdfWorker,
        next_job_id: &mut u64,
        current_page: usize,
    ) -> Option<usize> {
        self.cache.begin_frame();
        let pixels_per_point = ui.ctx().pixels_per_point();
        let pages = worker.page_sizes();
        let box_width = (ui.available_width() - 2.0 * PAD - SCROLLBAR_ALLOWANCE).max(40.0);

        let key = (box_width.to_bits(), pages.len());
        if self.layout_key != Some(key) {
            self.layout = ThumbnailLayout::compute(pages, box_width);
            self.layout_key = Some(key);
        }

        let mut clicked = None;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("luxview-thumbnail-scroll")
            .auto_shrink([false, false]);
        if let Some(y) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(y);
        }
        area.show_viewport(ui, |ui, viewport| {
            let (content, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), self.layout.total_height),
                egui::Sense::hover(),
            );
            let painter = ui.painter_at(ui.clip_rect());

            // Follow the page being read, unless it is already on screen.
            if self.followed_page != Some(current_page) && current_page < pages.len() {
                self.followed_page = Some(current_page);
                let top = self.layout.tops[current_page];
                let height = self.layout.item_height(current_page);
                if let Some(y) = scroll_to_reveal(top, height, viewport.min.y, viewport.height()) {
                    self.scroll_to = Some(y);
                    ui.ctx().request_repaint();
                }
            }

            let visible = self.layout.visible_range(viewport.min.y, viewport.height());
            for page in visible.clone() {
                if self.paint_item(ui, &painter, content, page, current_page, pixels_per_point) {
                    clicked = Some(page);
                }
            }

            // Queue renders just outside the window as well.
            let start = visible.start.saturating_sub(PREFETCH_ITEMS);
            let end = (visible.end + PREFETCH_ITEMS).min(pages.len());
            for page in (start..visible.start).rev().chain(visible.end..end) {
                let key = self.key_for(page, pixels_per_point);
                self.request(worker, next_job_id, key);
            }
        });

        self.cache.trim(CACHE_BUDGET_BYTES);
        clicked
    }

    fn key_for(&self, page: usize, pixels_per_point: f32) -> ThumbKey {
        let px = self.layout.sizes[page][0] * pixels_per_point;
        let width_px = ((px / WIDTH_BUCKET_PX).ceil().max(1.0) * WIDTH_BUCKET_PX) as u32;
        ThumbKey { page, width_px }
    }

    fn request(&mut self, worker: &PdfWorker, next_job_id: &mut u64, key: ThumbKey) {
        if self.cache.contains(&key)
            || self.pending.contains(&key)
            || self.failed.contains(&key)
            || self.pending.len() >= MAX_IN_FLIGHT
        {
            return;
        }
        let id = *next_job_id;
        *next_job_id += 1;
        self.job_keys.insert(id, key);
        self.pending.insert(key);
        worker.request_render(RenderJob {
            id,
            page: key.page,
            width_px: key.width_px,
            rotation: Rotation::Deg0,
            night: false,
            priority: JobPriority::Thumbnail,
        });
    }

    /// Draws one thumbnail with its number. True when it was clicked.
    fn paint_item(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        content: egui::Rect,
        page: usize,
        current_page: usize,
        pixels_per_point: f32,
    ) -> bool {
        let [w, h] = self.layout.sizes[page];
        let top = content.min.y + self.layout.tops[page];
        let left = content.min.x + (content.width() - w) / 2.0;
        let image_rect = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(w, h));
        let item_rect = egui::Rect::from_min_max(
            egui::pos2(content.min.x + PAD / 2.0, top - 4.0),
            egui::pos2(content.max.x - PAD / 2.0, top + h + LABEL_HEIGHT),
        );

        let response = ui
            .interact(
                item_rect,
                ui.scope_id().with(("thumbnail", page)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let is_current = page == current_page;

        let colors = palette(ui.ctx());
        painter.rect_filled(image_rect, 0.0, colors.thumbnail_placeholder);
        let key = self.key_for(page, pixels_per_point);
        let texture = self.cache.get(&key).map(|t| t.id()).or_else(|| {
            // A different resolution of the same page is better than a blank.
            self.cache
                .best_by(|k| k.page == page, |k| u64::from(k.width_px))
                .map(|t| t.id())
        });
        if let Some(id) = texture {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(id, image_rect, uv, egui::Color32::WHITE);
        }

        if is_current || response.hovered() {
            let colour = if is_current { colors.accent } else { colors.text_muted };
            painter.rect_stroke(
                image_rect.expand(2.0),
                2.0,
                egui::Stroke::new(2.0, colour),
                egui::StrokeKind::Outside,
            );
        }
        painter.text(
            egui::pos2(image_rect.center().x, image_rect.max.y + LABEL_HEIGHT / 2.0 + 1.0),
            egui::Align2::CENTER_CENTER,
            (page + 1).to_string(),
            egui::FontId::proportional(13.0),
            if is_current { colors.accent } else { colors.text_muted },
        );

        response.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: f32, h: f32) -> PageSize {
        PageSize {
            width_pt: w,
            height_pt: h,
        }
    }

    #[test]
    fn landscape_pages_fill_the_width() {
        let l = ThumbnailLayout::compute(&[page(800.0, 450.0)], 160.0);
        assert!((l.sizes[0][0] - 160.0).abs() < 1e-3);
        assert!((l.sizes[0][1] - 90.0).abs() < 1e-3);
    }

    #[test]
    fn portrait_pages_fill_the_width_too() {
        // 595 x 842 is A4: height / width = 1.415, below the 1.5 cap.
        let l = ThumbnailLayout::compute(&[page(595.0, 842.0)], 150.0);
        assert!((l.sizes[0][0] - 150.0).abs() < 1e-3);
        assert!((l.sizes[0][1] - 150.0 * 842.0 / 595.0).abs() < 1e-3);
    }

    #[test]
    fn very_tall_pages_are_capped_and_keep_their_aspect() {
        let l = ThumbnailLayout::compute(&[page(100.0, 1000.0)], 150.0);
        assert!((l.sizes[0][1] - 150.0 * MAX_ASPECT).abs() < 1e-3);
        assert!((l.sizes[0][0] / l.sizes[0][1] - 0.1).abs() < 1e-4);
    }

    #[test]
    fn items_stack_with_label_and_gap() {
        let l = ThumbnailLayout::compute(&[page(100.0, 100.0), page(100.0, 50.0)], 100.0);
        assert_eq!(l.tops[0], PAD);
        // second top = PAD + 100 (image) + label + gap
        assert_eq!(l.tops[1], PAD + 100.0 + LABEL_HEIGHT + ITEM_GAP);
        assert_eq!(l.item_height(1), 50.0 + LABEL_HEIGHT);
        assert_eq!(l.total_height, l.tops[1] + 50.0 + LABEL_HEIGHT + PAD);
    }

    #[test]
    fn visible_range_includes_partly_visible_items() {
        let pages = vec![page(100.0, 100.0); 10];
        let l = ThumbnailLayout::compute(&pages, 100.0);
        let item = 100.0 + LABEL_HEIGHT + ITEM_GAP;
        assert!(l.visible_range(0.0, 10.0).is_empty()); // ends before the first item (y = 14)
        assert_eq!(l.visible_range(0.0, 20.0), 0..1);
        // Window starts inside item 2 and ends inside item 3.
        let r = l.visible_range(PAD + 2.0 * item + 20.0, item);
        assert_eq!(r, 2..4);
    }

    #[test]
    fn empty_document_has_no_items() {
        let l = ThumbnailLayout::compute(&[], 100.0);
        assert!(l.visible_range(0.0, 500.0).is_empty());
        assert_eq!(l.total_height, 2.0 * PAD);
    }
}
