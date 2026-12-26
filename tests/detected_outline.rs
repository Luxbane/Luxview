mod common;

use common::{build_pdf, outlined_pdf, scratch, stream};
use luxview::pdf::worker::PdfWorker;
use std::time::Duration;

/// Two pages of text with numbered headings (in bold) but no bookmarks.
fn headed_pdf() -> Vec<u8> {
    let page = |contents: u32| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {contents} 0 R \
             /Resources << /Font << /F1 7 0 R /F2 8 0 R >> >> >>"
        )
    };
    let body = "BT /F1 10 Tf 72 640 Td (Plain running text that goes on and on for a whole line.) Tj ET\n\
                BT /F1 10 Tf 72 600 Td (More running text that goes on and on for a whole line.) Tj ET";
    let page_one = format!(
        "{body}\nBT /F2 14 Tf 72 700 Td (1 Introduction) Tj ET\nBT /F2 12 Tf 72 500 Td (1.1 Background) Tj ET"
    );
    let page_two = format!("{body}\nBT /F2 14 Tf 72 700 Td (2 Methods) Tj ET");
    build_pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
        page(5),
        page(6),
        stream(&page_one),
        stream(&page_two),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_owned(),
    ])
}

#[test]
fn headings_are_detected_for_a_pdf_without_bookmarks() {
    let path = scratch("detected", "headed.pdf", &headed_pdf());
    let worker = PdfWorker::open(path, || {}).expect("fixture opens");
    assert!(worker.outline().is_empty());

    let nodes = worker
        .recv_detected_outline_timeout(Duration::from_secs(20))
        .expect("headings detected");
    let found: Vec<(&str, usize, Option<usize>)> = nodes
        .iter()
        .map(|n| (n.title.as_str(), n.depth, n.page))
        .collect();
    assert_eq!(
        found,
        vec![
            ("1 Introduction", 0, Some(0)),
            ("1.1 Background", 1, Some(0)),
            ("2 Methods", 0, Some(1)),
        ]
    );
}

#[test]
fn a_pdf_with_bookmarks_keeps_them_and_is_not_scanned() {
    let path = scratch("detected", "bookmarked.pdf", &outlined_pdf());
    let worker = PdfWorker::open(path, || {}).expect("fixture opens");
    assert_eq!(worker.outline().len(), 5, "the bookmarks are read as usual");
    assert!(
        worker
            .recv_detected_outline_timeout(Duration::from_millis(600))
            .is_none(),
        "no text scan should replace real bookmarks"
    );
}
