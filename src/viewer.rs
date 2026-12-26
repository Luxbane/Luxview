//! Continuous vertical PDF viewer: scrolling, zoom, rotation and on-demand
//! page rendering. Layout, zoom and cache maths live in the submodules.

pub mod cache;
pub mod layout;
pub mod search;
pub mod sections;
pub mod thumbnails;
pub mod zoom;

use crate::pdf::image_ops::Rotation;
use crate::pdf::outline::OutlineNode;
use crate::pdf::worker::{JobPriority, PdfWorker, RenderJob};
use crate::presentation::audience::{AudienceView, RenderPolicy};
use crate::presentation::session::Screen;
use crate::ui::theme::palette;
use cache::LruCache;
use search::{SearchState, display_rect};
use sections::SectionsPanel;
use thumbnails::Thumbnails;
use eframe::egui;
use layout::{MARGIN, PageLayout};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use zoom::{
    ZoomMode, clamp_scale, fit_page_scale, fit_width_scale, percent_of, scale_of, step_percent,
};

/// Rendered pages kept in memory (RGBA bytes).
const CACHE_BUDGET_BYTES: usize = 384 * 1024 * 1024;
/// Renders queued in the worker at the same time.
const MAX_IN_FLIGHT: usize = 3;
/// Pages rendered ahead of and behind the visible ones.
const PREFETCH_PAGES: usize = 1;
/// Width reserved for the vertical scrollbar when fitting to the window.
const SCROLLBAR_ALLOWANCE: f32 = 16.0;
/// Highlight colours for search matches (Chrome-style yellow and orange).
const MATCH_COLOR: egui::Color32 = egui::Color32::from_rgba_premultiplied(110, 100, 25, 110);
const CURRENT_MATCH_COLOR: egui::Color32 = egui::Color32::from_rgba_premultiplied(170, 85, 0, 170);
/// Space left above a section heading when jumping to it.
const SECTION_TOP_MARGIN: f32 = 12.0;
/// Rendered widths are rounded up to a multiple of this, so small zoom
/// changes reuse the cached image.
const WIDTH_BUCKET_PX: f32 = 64.0;
/// Pages are never rendered wider than this; larger zoom levels scale the image.
const MAX_RENDER_WIDTH_PX: f32 = 4096.0;
/// While the layout keeps changing (zoom, resize), no new renders are queued;
/// the existing images are scaled instead. Renders resume this long after the
/// last change.
const ZOOM_SETTLE: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TexKey {
    page: usize,
    width_px: u32,
    rotation: Rotation,
    night: bool,
}

pub struct Viewer {
    worker: PdfWorker,
    rotation: Rotation,
    night: bool,
    zoom: ZoomMode,
    /// Screen pixels per PDF point actually used for the current layout.
    scale: f32,
    layout: PageLayout,
    layout_key: Option<(u32, Rotation)>,
    cache: LruCache<TexKey, egui::TextureHandle>,
    pending: HashSet<TexKey>,
    failed: HashSet<TexKey>,
    job_keys: HashMap<u64, TexKey>,
    next_job_id: u64,
    scroll_y: f32,
    /// Scroll offset to apply on the next frame.
    pending_scroll: Option<f32>,
    current_page: usize,
    /// When the scale or rotation last changed (not set for the first layout).
    last_layout_change: Option<Instant>,
    thumbnails: Thumbnails,
    sections: SectionsPanel,
    /// The sections shown in the sidebar: the PDF's bookmarks, or headings
    /// found from its text when it has none.
    outline: Vec<OutlineNode>,
    /// True when `outline` was detected from the text, not read from bookmarks.
    outline_detected: bool,
    audience: AudienceView,
    /// The current and next slide shown in the presenter view.
    previews: AudienceView,
    /// The cells of the presenter view's grid of all slides.
    grid: AudienceView,
    search: SearchState,
    next_search_id: u64,
    /// Height of the page area in the last frame, used to place search hits.
    viewport_h: f32,
}

/// Distance one mouse-wheel notch scrolls, in points. Chrome scrolls about 100
/// per notch; egui's default of 40 feels sluggish next to it.
pub const WHEEL_NOTCH_SCROLL: f32 = 100.0;

/// How much one wheel notch zooms with Ctrl held: 15% of the current size.
pub const WHEEL_NOTCH_ZOOM_FACTOR: f32 = 1.15;

/// egui zooms by `exp(speed * scroll)`, so a notch that scrolls `notch_scroll`
/// points zooms by `factor` when `speed = ln(factor) / notch_scroll`.
pub fn zoom_speed_for_notch(factor: f32, notch_scroll: f32) -> f32 {
    factor.ln() / notch_scroll
}

/// Applies viewer-wide input settings. Call once at start-up.
pub fn configure(ctx: &egui::Context) {
    ctx.options_mut(|options| {
        options.input_options.line_scroll_speed = WHEEL_NOTCH_SCROLL;
        // The scroll speed above also feeds Ctrl+wheel zoom, which would then
        // zoom by about 65% per notch. Bring it back to a gentle step.
        options.input_options.scroll_zoom_speed =
            zoom_speed_for_notch(WHEEL_NOTCH_ZOOM_FACTOR, WHEEL_NOTCH_SCROLL);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_notch_zooms_by_the_chosen_factor() {
        let speed = zoom_speed_for_notch(WHEEL_NOTCH_ZOOM_FACTOR, WHEEL_NOTCH_SCROLL);
        let zoom = (speed * WHEEL_NOTCH_SCROLL).exp();
        assert!((zoom - WHEEL_NOTCH_ZOOM_FACTOR).abs() < 1e-5, "{zoom}");
    }

    #[test]
    fn zooming_out_one_notch_undoes_zooming_in_one_notch() {
        let speed = zoom_speed_for_notch(WHEEL_NOTCH_ZOOM_FACTOR, WHEEL_NOTCH_SCROLL);
        let there_and_back = (speed * WHEEL_NOTCH_SCROLL).exp() * (-speed * WHEEL_NOTCH_SCROLL).exp();
        assert!((there_and_back - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_notch_is_a_gentle_step_not_a_jump() {
        // Between 5% and 25% per notch: noticeable, never overwhelming.
        assert!((1.05..=1.25).contains(&WHEEL_NOTCH_ZOOM_FACTOR));
        // Egui's own default scroll speed would zoom this much per notch here.
        let default_speed = 1.0f32 / 200.0;
        assert!((default_speed * WHEEL_NOTCH_SCROLL).exp() > 1.5);
    }
}

impl Viewer {
    pub fn new(worker: PdfWorker) -> Self {
        let scale = scale_of(100.0);
        let layout = PageLayout::compute(worker.page_sizes(), Rotation::Deg0, scale);
        let outline = worker.outline().to_vec();
        let sections = SectionsPanel::new(outline.len());
        Self {
            worker,
            rotation: Rotation::Deg0,
            night: false,
            zoom: ZoomMode::FitPage,
            scale,
            layout,
            layout_key: None,
            cache: LruCache::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            job_keys: HashMap::new(),
            next_job_id: 1,
            scroll_y: 0.0,
            pending_scroll: None,
            current_page: 0,
            last_layout_change: None,
            thumbnails: Thumbnails::new(),
            sections,
            outline,
            outline_detected: false,
            audience: AudienceView::new(RenderPolicy::AUDIENCE),
            previews: AudienceView::new(RenderPolicy::PREVIEW),
            grid: AudienceView::new(RenderPolicy::GRID),
            search: SearchState::default(),
            next_search_id: 1,
            viewport_h: 600.0,
        }
    }

    /// Searches the whole document for `query` and highlights the matches.
    /// A blank query clears the search.
    pub fn start_search(&mut self, query: &str) {
        let id = self.next_search_id;
        self.next_search_id += 1;
        if query.trim().is_empty() {
            self.search.clear();
            self.worker.request_search(id, String::new());
        } else {
            self.search.begin(id, query, self.current_page);
            self.worker.request_search(id, query.to_owned());
        }
    }

    pub fn clear_search(&mut self) {
        self.start_search("");
    }

    pub fn search_next(&mut self) {
        self.search.next();
    }

    pub fn search_previous(&mut self) {
        self.search.previous();
    }

    /// `(one-based current match or 0, total matches so far)`.
    pub fn search_progress(&self) -> (usize, usize) {
        (self.search.current_number(), self.search.total())
    }

    pub fn search_is_done(&self) -> bool {
        self.search.is_done()
    }

    /// Scrolls so the match at `index` is about a third of the way down the window.
    fn scroll_to_match(&mut self, index: usize) {
        let Some(found) = self.search.get(index) else {
            return;
        };
        let (page, Some(&first)) = (found.page, found.rects.first()) else {
            return;
        };
        let size = self.worker.page_sizes()[page];
        let rect = display_rect(first, &size, self.rotation, self.scale);
        let y = self.layout.tops[page] + rect[1] - self.viewport_h / 3.0;
        self.pending_scroll = Some(y.max(0.0));
    }

    /// Draws what the audience sees, filling `ui`. `prefetch` is the slide
    /// likely to come next, rendered ahead of time.
    pub fn audience_ui(&mut self, ui: &mut egui::Ui, screen: Screen, prefetch: Option<usize>) {
        self.poll_results(ui.ctx());
        self.audience
            .ui(ui, &self.worker, &mut self.next_job_id, screen, prefetch);
    }

    /// Frees the slides rendered for the audience, once the show is over.
    pub fn clear_audience(&mut self) {
        self.audience.clear();
        self.previews.clear();
        self.grid.clear();
    }

    /// Draws slides for the presenter view. Each entry is the space a slide
    /// should fit in, and its page. Returns the rectangle each one covers.
    pub fn paint_previews(
        &mut self,
        ui: &egui::Ui,
        slides: &[(egui::Rect, usize)],
    ) -> Vec<egui::Rect> {
        self.poll_results(ui.ctx());
        self.previews.begin_frame();
        let covered = slides
            .iter()
            .map(|&(area, page)| {
                self.previews
                    .paint_slide(ui, &self.worker, &mut self.next_job_id, area, page)
            })
            .collect();
        self.previews.end_frame();
        covered
    }

    /// Draws the cells of the grid of all slides, like [`Self::paint_previews`].
    pub fn paint_grid(&mut self, ui: &egui::Ui, cells: &[(egui::Rect, usize)]) -> Vec<egui::Rect> {
        self.poll_results(ui.ctx());
        self.grid.begin_frame();
        let covered = cells
            .iter()
            .map(|&(area, page)| {
                self.grid
                    .paint_slide(ui, &self.worker, &mut self.next_job_id, area, page)
            })
            .collect();
        self.grid.end_frame();
        covered
    }

    /// The size of a page in points, for laying out slides in the presenter view.
    pub fn page_size_pt(&self, page: usize) -> Option<(f32, f32)> {
        self.worker
            .page_sizes()
            .get(page)
            .map(|size| (size.width_pt, size.height_pt))
    }

    /// True when the PDF has an outline to show in the Sections tab.
    pub fn has_sections(&self) -> bool {
        !self.outline.is_empty()
    }

    pub fn sections_all_expanded(&self) -> bool {
        self.sections.all_expanded(&self.outline)
    }

    pub fn toggle_all_sections(&mut self) {
        self.sections.toggle_all(&self.outline);
    }

    /// Draws the Sections list into the available space of `ui`.
    /// Clicking a section scrolls the viewer to it.
    pub fn sections_ui(&mut self, ui: &mut egui::Ui) {
        let hit = self
            .sections
            .ui(ui, &self.outline, self.outline_detected, self.current_page);
        if let Some((page, y_pt)) = hit {
            self.go_to_destination(page, y_pt);
        }
    }

    /// Scrolls to `page`, and to `y_pt` on it (points from the page bottom)
    /// when known. The position is only used for unrotated views.
    pub fn go_to_destination(&mut self, page: usize, y_pt: Option<f32>) {
        if self.page_count() == 0 {
            return;
        }
        let page = page.min(self.page_count() - 1);
        let mut offset = self.layout.offset_of_page(page);
        if let (Some(y_pt), Rotation::Deg0) = (y_pt, self.rotation) {
            let page_height = self.worker.page_sizes()[page].height_pt;
            let from_top = (page_height - y_pt).clamp(0.0, page_height) * self.scale;
            offset = (self.layout.tops[page] + from_top - SECTION_TOP_MARGIN).max(0.0);
        }
        self.pending_scroll = Some(offset);
    }

    /// Draws the thumbnail list into the available space of `ui` (the sidebar).
    /// Clicking a thumbnail scrolls the viewer to that page.
    pub fn sidebar_ui(&mut self, ui: &mut egui::Ui) {
        let clicked = self.thumbnails.ui(
            ui,
            &self.worker,
            &mut self.next_job_id,
            self.current_page,
        );
        if let Some(page) = clicked {
            self.go_to_page(page);
        }
    }

    /// True while the layout is still changing, so renders should wait.
    fn is_settling(&self) -> bool {
        self.last_layout_change
            .is_some_and(|t| t.elapsed() < ZOOM_SETTLE)
    }

    pub fn page_count(&self) -> usize {
        self.worker.page_count()
    }

    /// Zero-based index of the page that fills most of the window.
    pub fn current_page(&self) -> usize {
        self.current_page
    }

    pub fn zoom_percent(&self) -> f32 {
        percent_of(self.scale)
    }

    pub fn go_to_page(&mut self, page: usize) {
        if self.page_count() == 0 {
            return;
        }
        let page = page.min(self.page_count() - 1);
        self.pending_scroll = Some(self.layout.offset_of_page(page));
    }

    pub fn zoom_in(&mut self) {
        self.step_zoom(true);
    }

    pub fn zoom_out(&mut self) {
        self.step_zoom(false);
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        self.zoom = ZoomMode::Custom(clamp_scale(scale_of(percent)));
    }

    pub fn fit_width(&mut self) {
        self.zoom = ZoomMode::FitWidth;
    }

    /// Switches between fitting the width and fitting the whole page.
    pub fn toggle_fit(&mut self) {
        self.zoom = match self.zoom {
            ZoomMode::FitWidth => ZoomMode::FitPage,
            _ => ZoomMode::FitWidth,
        };
    }

    pub fn is_fit_width(&self) -> bool {
        self.zoom == ZoomMode::FitWidth
    }

    pub fn fit_page(&mut self) {
        self.zoom = ZoomMode::FitPage;
    }

    pub fn rotate_clockwise(&mut self) {
        self.rotation = self.rotation.clockwise();
    }

    pub fn set_night(&mut self, night: bool) {
        self.night = night;
    }

    fn step_zoom(&mut self, zoom_in: bool) {
        let next = step_percent(self.zoom_percent(), zoom_in);
        self.set_zoom_percent(next);
    }

    /// Draws the viewer into the available space of `ui`.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.cache.begin_frame();
        self.poll_results(ui.ctx());

        let avail = ui.available_size();
        self.viewport_h = avail.y;

        // Ctrl + mouse wheel and pinch gestures.
        let zoom_delta = ui.input(|i| i.zoom_delta());
        if (zoom_delta - 1.0).abs() > 1e-4 && self.layout_key.is_some() {
            self.zoom = ZoomMode::Custom(clamp_scale(self.scale * zoom_delta));
        }

        let scale = self.resolve_scale(avail);
        self.relayout(scale, avail.y);
        if self.is_settling() {
            // Come back once the zoom has settled so sharp pages get requested.
            ui.ctx().request_repaint_after(ZOOM_SETTLE);
        }

        if self.page_count() == 0 {
            ui.label("This document has no pages.");
            return;
        }

        let mut area = egui::ScrollArea::both()
            .id_salt("luxview-page-scroll")
            .auto_shrink([false, false]);
        if let Some(y) = self.pending_scroll.take() {
            area = area.vertical_scroll_offset(y);
        }
        let pixels_per_point = ui.ctx().pixels_per_point();
        area.show_viewport(ui, |ui, viewport| {
            self.paint_pages(ui, viewport, pixels_per_point);
        });

        self.cache.trim(CACHE_BUDGET_BYTES);
    }

    fn resolve_scale(&self, avail: egui::Vec2) -> f32 {
        let pages = self.worker.page_sizes();
        let width = avail.x - SCROLLBAR_ALLOWANCE;
        match self.zoom {
            ZoomMode::FitWidth => fit_width_scale(pages, self.rotation, width),
            ZoomMode::FitPage => fit_page_scale(pages, self.rotation, width, avail.y),
            ZoomMode::Custom(scale) => clamp_scale(scale),
        }
    }

    /// Recomputes the page layout when the scale or rotation changed, keeping
    /// the middle of the window on the same part of the document.
    fn relayout(&mut self, scale: f32, viewport_h: f32) {
        let key = (scale.to_bits(), self.rotation);
        if self.layout_key == Some(key) {
            return;
        }
        let old_total = self.layout.total_height;
        let centre = (self.scroll_y + viewport_h / 2.0) / old_total.max(1.0);

        self.layout = PageLayout::compute(self.worker.page_sizes(), self.rotation, scale);
        self.scale = scale;
        if self.layout_key.is_some() {
            self.last_layout_change = Some(Instant::now());
            if self.pending_scroll.is_none() {
                let y = centre * self.layout.total_height - viewport_h / 2.0;
                self.pending_scroll = Some(y.max(0.0));
            }
        }
        self.layout_key = Some(key);
    }

    fn poll_results(&mut self, ctx: &egui::Context) {
        // Headings found from the page text, for a PDF without bookmarks.
        if let Some(nodes) = self.worker.try_recv_detected_outline() {
            if self.outline.is_empty() {
                self.sections = SectionsPanel::new(nodes.len());
                self.outline = nodes;
                self.outline_detected = true;
            }
        }
        while let Some(event) = self.worker.try_recv_search() {
            self.search.accept(event);
        }
        if let Some(index) = self.search.take_jump() {
            self.scroll_to_match(index);
        }

        while let Some(result) = self.worker.try_recv() {
            match result.job.priority {
                JobPriority::Thumbnail => {
                    // The slide grid and the sidebar both ask at this priority.
                    if !self.grid.accept(ctx, &result.job, &result.image) {
                        self.thumbnails.accept(ctx, &result.job, result.image);
                    }
                    continue;
                }
                JobPriority::Presentation => {
                    // The audience screen and the presenter view both ask here.
                    if !self.audience.accept(ctx, &result.job, &result.image) {
                        self.previews.accept(ctx, &result.job, &result.image);
                    }
                    continue;
                }
                JobPriority::Page => {}
            }
            let Some(key) = self.job_keys.remove(&result.job.id) else {
                continue;
            };
            self.pending.remove(&key);
            match result.image {
                Ok(img) => {
                    // Pages are fully opaque, so premultiplied and straight
                    // alpha are identical and no per-pixel maths is needed.
                    let color = egui::ColorImage::from_rgba_premultiplied(
                        [img.width as usize, img.height as usize],
                        &img.rgba,
                    );
                    let name = format!("page-{}-{}", key.page, key.width_px);
                    let texture = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
                    let cost = img.width as usize * img.height as usize * 4;
                    self.cache.insert(key, texture, cost);
                }
                Err(_) => {
                    self.failed.insert(key);
                }
            }
        }
    }

    fn key_for(&self, page: usize, page_width: f32, pixels_per_point: f32) -> TexKey {
        let px = page_width * pixels_per_point;
        let bucketed = (px / WIDTH_BUCKET_PX).ceil().max(1.0) * WIDTH_BUCKET_PX;
        TexKey {
            page,
            width_px: bucketed.min(MAX_RENDER_WIDTH_PX) as u32,
            rotation: self.rotation,
            night: self.night,
        }
    }

    fn request(&mut self, key: TexKey) {
        if self.is_settling()
            || self.pending.len() >= MAX_IN_FLIGHT
            || self.pending.contains(&key)
            || self.failed.contains(&key)
        {
            return;
        }
        let id = self.next_job_id;
        self.next_job_id += 1;
        self.job_keys.insert(id, key);
        self.pending.insert(key);
        self.worker.request_render(RenderJob {
            id,
            page: key.page,
            width_px: key.width_px,
            rotation: key.rotation,
            night: key.night,
            priority: JobPriority::Page,
        });
    }

    fn paint_pages(&mut self, ui: &mut egui::Ui, viewport: egui::Rect, pixels_per_point: f32) {
        let content_w = (self.layout.content_width + 2.0 * MARGIN).max(viewport.width());
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(content_w, self.layout.total_height),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(ui.clip_rect());
        painter.rect_filled(ui.clip_rect(), 0.0, palette(ui.ctx()).page_area);

        self.scroll_y = viewport.min.y;
        let visible = self.layout.visible_range(viewport.min.y, viewport.height());
        self.current_page = self.layout.current_page(viewport.min.y, viewport.height());

        for page in visible.clone() {
            self.paint_page(&painter, rect, content_w, page, pixels_per_point);
        }

        // Queue renders just outside the window, nearest pages first.
        let before = visible.start.saturating_sub(PREFETCH_PAGES)..visible.start;
        let after = visible.end..(visible.end + PREFETCH_PAGES).min(self.layout.page_count());
        for page in before.rev().chain(after) {
            let key = self.key_for(page, self.layout.sizes[page][0], pixels_per_point);
            if !self.cache.contains(&key) {
                self.request(key);
            }
        }
    }

    /// Highlights the search matches on `page`; the current one stands out.
    fn paint_matches(&self, painter: &egui::Painter, page_rect: egui::Rect, page: usize) {
        let size = self.worker.page_sizes()[page];
        let current = self.search.current();
        for (index, found) in self.search.matches_on(page) {
            let color = if Some(index) == current {
                CURRENT_MATCH_COLOR
            } else {
                MATCH_COLOR
            };
            for &rect in &found.rects {
                let r = display_rect(rect, &size, self.rotation, self.scale);
                let area = egui::Rect::from_min_max(
                    page_rect.min + egui::vec2(r[0], r[1]),
                    page_rect.min + egui::vec2(r[2], r[3]),
                );
                painter.rect_filled(area.expand(1.0), 2.0, color);
            }
        }
    }

    fn paint_page(
        &mut self,
        painter: &egui::Painter,
        content: egui::Rect,
        content_w: f32,
        page: usize,
        pixels_per_point: f32,
    ) {
        let [w, h] = self.layout.sizes[page];
        let top = self.layout.tops[page];
        let x = content.min.x + (content_w - w) / 2.0;
        let page_rect =
            egui::Rect::from_min_size(egui::pos2(x, content.min.y + top), egui::vec2(w, h));
        painter.rect_filled(page_rect, 0.0, egui::Color32::WHITE);

        let key = self.key_for(page, w, pixels_per_point);
        let mut texture = self.cache.get(&key).map(|t| t.id());
        if texture.is_none() {
            // Show another resolution of the same page while the right one renders.
            let (rotation, night) = (key.rotation, key.night);
            texture = self
                .cache
                .best_by(
                    |k| k.page == page && k.rotation == rotation && k.night == night,
                    |k| u64::from(k.width_px),
                )
                .map(|t| t.id());
            self.request(key);
        }
        if let Some(id) = texture {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(id, page_rect, uv, egui::Color32::WHITE);
        }
        self.paint_matches(painter, page_rect, page);
    }
}
