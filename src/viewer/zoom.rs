//! Zoom modes and scale maths. "Scale" is screen pixels per PDF point;
//! "percent" is what the user sees (100% = 96 dpi, like browsers).

use super::layout::{MARGIN, rotated_size};
use crate::pdf::image_ops::Rotation;
use crate::pdf::worker::PageSize;

/// Screen pixels per PDF point at 100%.
pub const CSS_PX_PER_PT: f32 = 96.0 / 72.0;
pub const MIN_PERCENT: f32 = 25.0;
pub const MAX_PERCENT: f32 = 500.0;

/// Zoom levels the +/- buttons step through.
pub const STEPS: [f32; 17] = [
    25.0, 33.0, 50.0, 67.0, 75.0, 80.0, 90.0, 100.0, 110.0, 125.0, 150.0, 175.0, 200.0, 250.0,
    300.0, 400.0, 500.0,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomMode {
    /// Widest page fills the window width.
    FitWidth,
    /// Every page fits inside the window.
    FitPage,
    /// Fixed scale (pixels per point).
    Custom(f32),
}

pub fn percent_of(scale: f32) -> f32 {
    scale / CSS_PX_PER_PT * 100.0
}

pub fn scale_of(percent: f32) -> f32 {
    percent / 100.0 * CSS_PX_PER_PT
}

pub fn clamp_scale(scale: f32) -> f32 {
    scale.clamp(scale_of(MIN_PERCENT), scale_of(MAX_PERCENT))
}

/// The next zoom level above or below `current` percent.
pub fn step_percent(current: f32, zoom_in: bool) -> f32 {
    if zoom_in {
        STEPS
            .iter()
            .copied()
            .find(|&s| s > current + 0.5)
            .unwrap_or(MAX_PERCENT)
    } else {
        STEPS
            .iter()
            .rev()
            .copied()
            .find(|&s| s < current - 0.5)
            .unwrap_or(MIN_PERCENT)
    }
}

pub fn fit_width_scale(pages: &[PageSize], rotation: Rotation, viewport_w: f32) -> f32 {
    let widest = pages
        .iter()
        .map(|p| rotated_size(p, rotation).0)
        .fold(0.0f32, f32::max);
    if widest <= 0.0 {
        return scale_of(100.0);
    }
    clamp_scale((viewport_w - 2.0 * MARGIN) / widest)
}

pub fn fit_page_scale(
    pages: &[PageSize],
    rotation: Rotation,
    viewport_w: f32,
    viewport_h: f32,
) -> f32 {
    let mut scale = f32::MAX;
    for page in pages {
        let (w, h) = rotated_size(page, rotation);
        if w > 0.0 && h > 0.0 {
            scale = scale
                .min((viewport_w - 2.0 * MARGIN) / w)
                .min((viewport_h - 2.0 * MARGIN) / h);
        }
    }
    if scale == f32::MAX {
        return scale_of(100.0);
    }
    clamp_scale(scale)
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
    fn hundred_percent_is_96_dpi() {
        assert!((scale_of(100.0) - 4.0 / 3.0).abs() < 1e-6);
        assert!((percent_of(scale_of(61.0)) - 61.0).abs() < 1e-3);
    }

    #[test]
    fn steps_go_up_and_down_the_ladder() {
        assert_eq!(step_percent(100.0, true), 110.0);
        assert_eq!(step_percent(100.0, false), 90.0);
        assert_eq!(step_percent(61.0, true), 67.0);
        assert_eq!(step_percent(61.0, false), 50.0);
    }

    #[test]
    fn steps_stop_at_the_limits() {
        assert_eq!(step_percent(500.0, true), 500.0);
        assert_eq!(step_percent(25.0, false), 25.0);
        assert_eq!(step_percent(10.0, true), 25.0);
    }

    #[test]
    fn fit_width_uses_the_widest_page() {
        let pages = [page(600.0, 400.0), page(300.0, 300.0)];
        // (624 - 24) / 600 = 1.0
        let s = fit_width_scale(&pages, Rotation::Deg0, 624.0);
        assert!((s - 1.0).abs() < 1e-6, "{s}");
    }

    #[test]
    fn fit_width_accounts_for_rotation() {
        let pages = [page(600.0, 400.0)];
        // Rotated, the widest side is 400: (624 - 24) / 400 = 1.5
        let s = fit_width_scale(&pages, Rotation::Deg90, 624.0);
        assert!((s - 1.5).abs() < 1e-6, "{s}");
    }

    #[test]
    fn fit_page_is_limited_by_the_tighter_dimension() {
        let pages = [page(600.0, 400.0)];
        // width allows 1.0, height allows (424 - 24) / 400 = 1.0
        let s = fit_page_scale(&pages, Rotation::Deg0, 624.0, 424.0);
        assert!((s - 1.0).abs() < 1e-6, "{s}");
        // A shorter window makes height the limit: (224 - 24) / 400 = 0.5
        let s = fit_page_scale(&pages, Rotation::Deg0, 624.0, 224.0);
        assert!((s - 0.5).abs() < 1e-6, "{s}");
    }

    #[test]
    fn fit_results_are_clamped_to_the_zoom_range() {
        let pages = [page(10.0, 10.0)];
        assert!((percent_of(fit_width_scale(&pages, Rotation::Deg0, 5000.0)) - MAX_PERCENT).abs() < 1e-3);
        let pages = [page(10_000.0, 10_000.0)];
        assert!((percent_of(fit_width_scale(&pages, Rotation::Deg0, 100.0)) - MIN_PERCENT).abs() < 1e-3);
    }

    #[test]
    fn fit_with_no_pages_falls_back_to_100_percent() {
        assert!((percent_of(fit_width_scale(&[], Rotation::Deg0, 800.0)) - 100.0).abs() < 1e-3);
        assert!((percent_of(fit_page_scale(&[], Rotation::Deg0, 800.0, 600.0)) - 100.0).abs() < 1e-3);
    }
}
