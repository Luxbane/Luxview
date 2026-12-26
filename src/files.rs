//! Small helpers about files the app is asked to open.

use std::path::Path;

/// True for paths that end in `.pdf` (any letter case).
pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_pdf_extensions_in_any_case() {
        assert!(is_pdf(Path::new("a.pdf")));
        assert!(is_pdf(Path::new(r"C:\docs\Report Final.PDF")));
        assert!(is_pdf(Path::new("mixed.PdF")));
    }

    #[test]
    fn rejects_other_files() {
        assert!(!is_pdf(Path::new("a.txt")));
        assert!(!is_pdf(Path::new("pdf")));
        assert!(!is_pdf(Path::new("a.pdf.exe")));
        assert!(!is_pdf(Path::new("")));
    }

    #[test]
    fn accepts_unicode_names() {
        assert!(is_pdf(Path::new("日本語 ünïcödé.pdf")));
    }
}
