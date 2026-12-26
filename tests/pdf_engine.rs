use luxview::pdf::{PdfError, probe_document, shared_pdfium};
use pdfium_render::prelude::Pdfium;
use std::fs;
use std::path::{Path, PathBuf};

/// The process-wide PDFium instance (PDFium is initialised once).
fn pdfium() -> &'static Pdfium {
    shared_pdfium().unwrap_or_else(|e| panic!("cannot load pdfium.dll: {e}"))
}

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("sample_presentation.pdf")
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn opens_sample_and_counts_pages() {
    let info = probe_document(pdfium(), &sample()).expect("sample should open");
    assert!(info.page_count >= 1, "page_count = {}", info.page_count);
}

#[test]
fn opens_pdf_under_a_unicode_path() {
    let dir = scratch_dir("unicode").join("日本語 folder");
    fs::create_dir_all(&dir).unwrap();
    let target = dir.join("dokumén ünïcödé 日本語.pdf");
    fs::copy(sample(), &target).unwrap();

    let expected = probe_document(pdfium(), &sample()).unwrap();
    let actual = probe_document(pdfium(), &target).expect("unicode path should open");
    assert_eq!(actual, expected);
}

#[test]
fn rejects_a_file_that_is_not_a_pdf() {
    let path = scratch_dir("not_pdf").join("fake.pdf");
    fs::write(&path, b"this is definitely not a pdf").unwrap();

    let err = probe_document(pdfium(), &path).unwrap_err();
    assert!(matches!(err, PdfError::Open { .. }), "got {err:?}");
}

#[test]
fn reports_a_missing_file() {
    let path = scratch_dir("missing").join("does-not-exist.pdf");
    let err = probe_document(pdfium(), &path).unwrap_err();
    assert!(matches!(err, PdfError::Open { .. }), "got {err:?}");
}
