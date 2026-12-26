use luxview::pdf::worker::PdfWorker;
use luxview::viewer::Viewer;
use std::path::Path;

fn sample_viewer() -> Viewer {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("sample_presentation.pdf");
    Viewer::new(PdfWorker::open(sample, || {}).expect("sample should open"))
}

#[test]
fn a_newly_opened_document_fits_the_whole_page() {
    let viewer = sample_viewer();
    assert!(!viewer.is_fit_width(), "default should be fit-to-page");
}

#[test]
fn fit_toggle_switches_between_page_and_width() {
    let mut viewer = sample_viewer();
    viewer.toggle_fit();
    assert!(viewer.is_fit_width());
    viewer.toggle_fit();
    assert!(!viewer.is_fit_width());
}

#[test]
fn a_document_starts_on_the_first_page() {
    let viewer = sample_viewer();
    assert_eq!(viewer.current_page(), 0);
    assert!(viewer.page_count() >= 1);
}
