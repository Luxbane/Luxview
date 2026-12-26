use luxview::pdf::image_ops::Rotation;
use luxview::pdf::worker::{JobPriority, PdfWorker, RenderJob, RenderResult};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("sample_presentation.pdf")
}

fn open() -> PdfWorker {
    PdfWorker::open(sample(), || {}).expect("sample should open")
}

fn job(page: usize, width_px: u32, rotation: Rotation, night: bool) -> RenderJob {
    RenderJob {
        id: 1,
        page,
        width_px,
        rotation,
        night,
        priority: JobPriority::Page,
    }
}

fn render(worker: &PdfWorker, job: RenderJob) -> RenderResult {
    worker.request_render(job);
    worker
        .recv_timeout(Duration::from_secs(30))
        .expect("render result in time")
}

#[test]
fn reports_one_positive_size_per_page() {
    let worker = open();
    assert!(worker.page_count() >= 1);
    assert_eq!(worker.page_sizes().len(), worker.page_count());
    for size in worker.page_sizes() {
        assert!(size.width_pt > 0.0 && size.height_pt > 0.0, "{size:?}");
    }
}

#[test]
fn renders_the_requested_width_with_matching_buffer_size() {
    let worker = open();
    let result = render(&worker, job(0, 400, Rotation::Deg0, false));
    let image = result.image.expect("page 0 renders");
    assert_eq!(result.job.id, 1);
    assert_eq!(image.width, 400);
    assert!(image.height > 0);
    assert_eq!(image.rgba.len(), image.width as usize * image.height as usize * 4);
}

#[test]
fn rendered_pages_are_not_blank() {
    let worker = open();
    let pages = worker.page_count().min(3);
    let any_ink = (0..pages).any(|page| {
        let image = render(&worker, job(page, 300, Rotation::Deg0, false))
            .image
            .expect("page renders");
        image.rgba.chunks_exact(4).any(|px| px[..3] != [255, 255, 255])
    });
    assert!(any_ink, "the first pages rendered as pure white");
}

#[test]
fn rotation_90_keeps_the_requested_width_and_swaps_the_aspect() {
    let worker = open();
    let flat = render(&worker, job(0, 300, Rotation::Deg0, false)).image.unwrap();
    let turned = render(&worker, job(0, 300, Rotation::Deg90, false)).image.unwrap();

    assert_eq!(turned.width, 300);
    // flat is 300 x H; the turned page is 300 wide and 300 * (300 / H) high.
    let expected = (300.0 * 300.0 / flat.height as f32).round() as i64;
    assert!(
        (turned.height as i64 - expected).abs() <= 2,
        "turned height {} vs expected {expected} (flat height {})",
        turned.height,
        flat.height
    );
}

#[test]
fn night_mode_inverts_the_colours() {
    let worker = open();
    let normal = render(&worker, job(0, 200, Rotation::Deg0, false)).image.unwrap();
    let night = render(&worker, job(0, 200, Rotation::Deg0, true)).image.unwrap();

    assert_eq!(normal.rgba.len(), night.rgba.len());
    for (a, b) in normal.rgba.chunks_exact(4).zip(night.rgba.chunks_exact(4)).take(2000) {
        assert_eq!(a[0] as u16 + b[0] as u16, 255);
        assert_eq!(a[1] as u16 + b[1] as u16, 255);
        assert_eq!(a[2] as u16 + b[2] as u16, 255);
    }
}

#[test]
fn out_of_range_page_is_an_error_not_a_panic() {
    let worker = open();
    let result = render(&worker, job(99_999, 200, Rotation::Deg0, false));
    assert!(result.image.is_err());
    // The worker is still usable afterwards.
    assert!(render(&worker, job(0, 200, Rotation::Deg0, false)).image.is_ok());
}

#[test]
fn opening_a_missing_file_fails_cleanly() {
    let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("no-such-file.pdf");
    assert!(PdfWorker::open(missing, || {}).is_err());
}
