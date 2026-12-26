mod common;

use common::{outlined_pdf, scratch};
use luxview::pdf::outline::OutlineNode;
use luxview::pdf::worker::PdfWorker;
use std::path::Path;

fn node(title: &str, depth: usize, page: Option<usize>, y_pt: Option<f32>) -> OutlineNode {
    OutlineNode {
        title: title.to_owned(),
        depth,
        page,
        y_pt,
    }
}

#[test]
fn reads_a_nested_outline_with_pages_and_positions() {
    let path = scratch("outline", "outlined.pdf", &outlined_pdf());
    let worker = PdfWorker::open(path, || {}).expect("fixture should open");

    assert_eq!(worker.page_count(), 3);
    assert_eq!(
        worker.outline(),
        &[
            node("Introduction", 0, Some(0), Some(700.0)),
            node("Background", 1, Some(0), Some(400.0)),
            node("Methods", 0, Some(1), None),
            node("Results", 0, Some(2), Some(792.0)),
            node("Tables", 1, Some(2), Some(300.0)),
        ]
    );
}

#[test]
fn a_pdf_without_bookmarks_has_an_empty_outline() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("sample_presentation.pdf");
    let worker = PdfWorker::open(sample, || {}).expect("sample should open");
    assert!(worker.outline().is_empty());
}
