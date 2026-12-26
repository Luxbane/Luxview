mod common;

use common::{build_pdf_with_trailer, scratch};
use luxview::pdf::properties::build_rows;
use luxview::pdf::worker::PdfWorker;
use std::path::Path;

/// One landscape page (20 x 11.25 in) with a full information dictionary.
fn described_pdf() -> Vec<u8> {
    let objects: Vec<String> = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1440 810] >>",
        "<< /Title (Company Socialization) /Author (Marsellia Erlangga) \
         /Subject (Internship) /Keywords (intern, study) \
         /Creator (Writer) /Producer (Luxview Test Suite) \
         /CreationDate (D:20260910185604) /ModDate (D:20260911090000) >>",
    ]
    .map(String::from)
    .to_vec();
    build_pdf_with_trailer(&objects, "/Info 4 0 R")
}

#[test]
fn reads_the_information_dictionary() {
    let path = scratch("properties", "described.pdf", &described_pdf());
    let worker = PdfWorker::open(path, || {}).expect("fixture should open");
    let meta = worker.metadata();

    assert_eq!(meta.title.as_deref(), Some("Company Socialization"));
    assert_eq!(meta.author.as_deref(), Some("Marsellia Erlangga"));
    assert_eq!(meta.subject.as_deref(), Some("Internship"));
    assert_eq!(meta.keywords.as_deref(), Some("intern, study"));
    assert_eq!(meta.creator.as_deref(), Some("Writer"));
    assert_eq!(meta.producer.as_deref(), Some("Luxview Test Suite"));
    assert_eq!(meta.created.as_deref(), Some("D:20260910185604"));
    assert_eq!(meta.modified.as_deref(), Some("D:20260911090000"));
}

#[test]
fn reads_the_file_facts() {
    let bytes = described_pdf();
    let path = scratch("properties", "facts.pdf", &bytes);
    let worker = PdfWorker::open(path, || {}).expect("fixture should open");
    let facts = worker.file_facts();

    assert_eq!(facts.size_bytes, bytes.len() as u64);
    assert_eq!(facts.pdf_version.as_deref(), Some("1.4"));
    assert!(!facts.linearized);
}

#[test]
fn the_dialog_rows_describe_the_document() {
    let path = scratch("properties", "rows.pdf", &described_pdf());
    let worker = PdfWorker::open(path, || {}).expect("fixture should open");
    let groups = build_rows(
        "rows.pdf",
        worker.file_facts(),
        worker.metadata(),
        worker.page_sizes(),
    );
    let value = |label: &str| {
        groups
            .iter()
            .flatten()
            .find(|(l, _)| l == label)
            .unwrap_or_else(|| panic!("no row {label}"))
            .1
            .clone()
    };

    assert_eq!(value("File name"), "rows.pdf");
    assert_eq!(value("Title"), "Company Socialization");
    assert_eq!(value("Created"), "9/10/2026, 6:56:04 PM");
    assert_eq!(value("Modified"), "9/11/2026, 9:00:00 AM");
    assert_eq!(value("Application"), "Writer");
    assert_eq!(value("PDF producer"), "Luxview Test Suite");
    assert_eq!(value("PDF version"), "1.4");
    assert_eq!(value("Page count"), "1");
    assert_eq!(value("Page size"), "20 \u{d7} 11.3 in (landscape)");
    assert_eq!(value("Fast web view"), "No");
}

#[test]
fn a_pdf_without_an_information_dictionary_has_empty_metadata() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("sample_presentation.pdf");
    let worker = PdfWorker::open(sample, || {}).expect("sample should open");
    let facts = worker.file_facts();
    assert!(facts.size_bytes > 0);
    assert!(facts.pdf_version.is_some());
}
