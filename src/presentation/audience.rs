//! Slides drawn at the size of the space they fill: the audience's full screen,
//! the previews of the presenter view and the cells of its grid. Each user
//! has its own rendered images so that one never evicts another's.

use super::session::{Screen, fit_rect};
use crate::pdf::image_ops::{PageImage, Rotation};
use crate::pdf::worker::{JobPriority, PdfWorker, RenderJob};
use crate::viewer::cache::LruCache;
use eframe::egui;
use std::collections::{HashMap, HashSet};

/// Slide images are rendered up to this width, which covers a 4K screen.
const MAX_WIDTH_PX: f32 = 4096.0;
/// Rendered widths are rounded up to a multiple of this.
const WIDTH_BUCKET_PX: f32 = 64.0;

/// A slide and the width it was rendered at.
type Key = (usize, u32);

/// How a set of slides is rendered.
#[derive(Debug, Clone, Copy)]
pub struct RenderPolicy {
    pub priority: JobPriority,
    /// Renders queued in the worker at once.
    pub max_in_flight: usize,
    /// Rendered images kept in memory, as RGBA bytes.
    pub budget_bytes: usize,
}

impl RenderPolicy {
    /// The audience screen: nothing may delay it.
    pub const AUDIENCE: Self = Self {
        priority: JobPriority::Presentation,
        max_in_flight: 2,
        budget_bytes: 256 * 1024 * 1024,
    };
    /// The current and next slide in the presenter view.
    pub const PREVIEW: Self = Self {
        priority: JobPriority::Presentation,
        max_in_flight: 2,
        budget_bytes: 96 * 1024 * 1024,
    };
    /// The grid of all slides: many small images, rendered after the rest.
    pub const GRID: Self = Self {
        priority: JobPriority::Thumbnail,
        max_in_flight: 6,
        budget_bytes: 64 * 1024 * 1024,
    };
}

pub struct AudienceView {
    policy: RenderPolicy,
    cache: LruCache<Key, egui::TextureHandle>,
    pending: HashSet<Key>,
    failed: HashSet<Key>,
    job_keys: HashMap<u64, Key>,
}

impl AudienceView {
    pub fn new(policy: RenderPolicy) -> Self {
        Self {
            policy,
            cache: LruCache::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            job_keys: HashMap::new(),
        }
    }

    /// Forgets every rendered slide, for when the presentation ends.
    pub fn clear(&mut self) {
        self.cache.clear();
        self.pending.clear();
        self.failed.clear();
        self.job_keys.clear();
    }

    /// Starts a new frame: images used from now on are protected from eviction.
    pub fn begin_frame(&mut self) {
        self.cache.begin_frame();
    }

    /// Frees images that were not drawn in this frame, down to the budget.
    pub fn end_frame(&mut self) {
        self.cache.trim(self.policy.budget_bytes);
    }

    /// Stores a finished render if this view asked for it. Returns whether
    /// it did, so that the result can go to the right view.
    pub fn accept(
        &mut self,
        ctx: &egui::Context,
        job: &RenderJob,
        image: &Result<PageImage, String>,
    ) -> bool {
        let Some(key) = self.job_keys.remove(&job.id) else {
            return false;
        };
        self.pending.remove(&key);
        match image {
            Ok(img) => {
                let color = egui::ColorImage::from_rgba_premultiplied(
                    [img.width as usize, img.height as usize],
                    &img.rgba,
                );
                let name = format!("slide-{}-{}-{}", self.policy.max_in_flight, key.0, key.1);
                let texture = ctx.load_texture(name, color, egui::TextureOptions::LINEAR);
                let cost = img.width as usize * img.height as usize * 4;
                self.cache.insert(key, texture, cost);
            }
            Err(_) => {
                self.failed.insert(key);
            }
        }
        true
    }

    /// Draws the audience screen into all of `ui`'s space: black, with the
    /// slide (if any) fitted in the middle. `prefetch` is the slide likely to
    /// come next, rendered ahead so the change is instant.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        worker: &PdfWorker,
        next_job_id: &mut u64,
        screen: Screen,
        prefetch: Option<usize>,
    ) {
        self.begin_frame();
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, egui::Color32::BLACK);
        if let Screen::Slide(page) = screen {
            self.paint_slide(ui, worker, next_job_id, area, page);
            if let Some(next) = prefetch.filter(|&n| n != page && n < worker.page_count()) {
                self.preload(ui.ctx().pixels_per_point(), worker, next_job_id, area, next);
            }
        }
        self.end_frame();
    }

    /// Draws `page` fitted inside `area` and returns the rectangle it covers.
    /// The caller decides what is behind it. Call between `begin_frame` and
    /// `end_frame`.
    pub fn paint_slide(
        &mut self,
        ui: &egui::Ui,
        worker: &PdfWorker,
        next_job_id: &mut u64,
        area: egui::Rect,
        page: usize,
    ) -> egui::Rect {
        let pixels_per_point = ui.ctx().pixels_per_point();
        let (key, rect) = slide_geometry(worker, page, area, pixels_per_point);

        let mut texture = self.cache.get(&key).map(|t| t.id());
        if texture.is_none() {
            // Another resolution of the same slide beats a blank.
            texture = self
                .cache
                .best_by(|k| k.0 == page, |k| u64::from(k.1))
                .map(|t| t.id());
            self.request(worker, next_job_id, key);
        }
        match texture {
            Some(id) => {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(id, rect, uv, egui::Color32::WHITE);
            }
            None => {
                ui.painter().rect_filled(rect, 0.0, egui::Color32::from_gray(40));
            }
        }
        rect
    }

    /// Renders `page` ahead of time, at the size it would have in `area`.
    pub fn preload(
        &mut self,
        pixels_per_point: f32,
        worker: &PdfWorker,
        next_job_id: &mut u64,
        area: egui::Rect,
        page: usize,
    ) {
        let (key, _) = slide_geometry(worker, page, area, pixels_per_point);
        if !self.cache.contains(&key) {
            self.request(worker, next_job_id, key);
        }
    }

    fn request(&mut self, worker: &PdfWorker, next_job_id: &mut u64, key: Key) {
        if self.pending.contains(&key)
            || self.failed.contains(&key)
            || self.pending.len() >= self.policy.max_in_flight
        {
            return;
        }
        let id = *next_job_id;
        *next_job_id += 1;
        self.job_keys.insert(id, key);
        self.pending.insert(key);
        worker.request_render(RenderJob {
            id,
            page: key.0,
            width_px: key.1,
            rotation: Rotation::Deg0,
            night: false,
            priority: self.policy.priority,
        });
    }
}

/// The cache key for a slide and where it is drawn within `area`.
fn slide_geometry(
    worker: &PdfWorker,
    page: usize,
    area: egui::Rect,
    pixels_per_point: f32,
) -> (Key, egui::Rect) {
    let size = worker.page_sizes()[page];
    let [x, y, w, h] = fit_rect(
        (size.width_pt, size.height_pt),
        (area.width(), area.height()),
    );
    let rect = egui::Rect::from_min_size(area.min + egui::vec2(x, y), egui::vec2(w, h));
    let width_px = ((w * pixels_per_point) / WIDTH_BUCKET_PX).ceil().max(1.0) * WIDTH_BUCKET_PX;
    ((page, width_px.min(MAX_WIDTH_PX) as u32), rect)
}
