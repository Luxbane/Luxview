//! Helpers shared by the integration tests: building small PDFs by hand.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

/// Builds a PDF from object bodies; object `n` is `objects[n - 1]` and
/// object 1 must be the catalog.
pub fn build_pdf(objects: &[String]) -> Vec<u8> {
    build_pdf_with_trailer(objects, "")
}

/// Like [`build_pdf`], with extra entries for the trailer dictionary
/// (for example `/Info 5 0 R`).
pub fn build_pdf_with_trailer(objects: &[String], trailer_extra: &str) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, body).as_bytes());
    }
    let xref_at = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R {trailer_extra} >>\nstartxref\n{xref_at}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// A content-stream object body.
pub fn stream(content: &str) -> String {
    format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len())
}

/// Writes `bytes` to a scratch file under the test target directory.
pub fn scratch(folder: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(folder);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

/// Three pages and this outline of bookmarks:
///   Introduction (page 1, y 700)
///     Background (page 1, y 400)
///   Methods (page 2, fit)
///   Results (page 3, y 792)
///     Tables (page 3, y 300)
pub fn outlined_pdf() -> Vec<u8> {
    let objects: Vec<String> = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
        "<< /Type /Outlines /First 7 0 R /Last 10 0 R /Count 5 >>",
        "<< /Title (Introduction) /Parent 6 0 R /Next 9 0 R /First 8 0 R /Last 8 0 R /Count 1 \
         /Dest [3 0 R /XYZ 0 700 0] >>",
        "<< /Title (Background) /Parent 7 0 R /Dest [3 0 R /XYZ 0 400 0] >>",
        "<< /Title (Methods) /Parent 6 0 R /Prev 7 0 R /Next 10 0 R /Dest [4 0 R /Fit] >>",
        "<< /Title (Results) /Parent 6 0 R /Prev 9 0 R /First 11 0 R /Last 11 0 R /Count 1 \
         /Dest [5 0 R /XYZ 0 792 0] >>",
        "<< /Title (Tables) /Parent 10 0 R /Dest [5 0 R /XYZ 0 300 0] >>",
    ]
    .map(String::from)
    .to_vec();
    build_pdf(&objects)
}
