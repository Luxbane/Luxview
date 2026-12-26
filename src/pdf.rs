//! Thin layer over `pdfium-render`: locating and binding `pdfium.dll`,
//! and opening documents from any filesystem path (Unicode-safe).

pub mod headings;
pub mod image_ops;
pub mod local_time;
pub mod outline;
pub mod properties;
pub mod worker;

use pdfium_render::prelude::*;
use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub enum PdfError {
    /// `pdfium.dll` was not usable in any searched location. Each entry is a
    /// location with the reason it was skipped.
    LibraryNotFound(Vec<(PathBuf, String)>),
    /// `pdfium.dll` was found but could not be loaded.
    Library(String),
    /// The document could not be opened (missing file, not a PDF, corrupt, ...).
    Open { path: PathBuf, reason: String },
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdfError::LibraryNotFound(paths) => {
                writeln!(f, "pdfium.dll was not found. Searched:")?;
                for (path, reason) in paths {
                    writeln!(f, "  {}  ({reason})", path.display())?;
                }
                Ok(())
            }
            PdfError::Library(msg) => write!(f, "Could not load pdfium.dll: {msg}"),
            PdfError::Open { path, reason } => {
                write!(f, "Could not open {}: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for PdfError {}

/// Where `pdfium.dll` is looked for, in priority order:
/// 1. next to the executable (release layout),
/// 2. `third_party/pdfium/pdfium.dll` in the executable's ancestor folders
///    (so `target/debug/...` and `target/debug/deps/...` find the dev copy),
/// 3. `pdfium.dll` and `third_party/pdfium/pdfium.dll` in the working directory.
pub fn candidate_dll_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("pdfium.dll"));
        }
        for ancestor in exe.ancestors().skip(1).take(5) {
            out.push(ancestor.join("third_party").join("pdfium").join("pdfium.dll"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join("pdfium.dll"));
        out.push(cwd.join("third_party").join("pdfium").join("pdfium.dll"));
    }
    out
}

/// Loads `pdfium.dll` from the first candidate that exists and loads.
pub fn bind_pdfium() -> Result<Pdfium, PdfError> {
    let mut skipped = Vec::new();
    let mut last_error = None;
    for path in candidate_dll_paths() {
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                skipped.push((path, "not a file".to_owned()));
                continue;
            }
            Err(e) => {
                skipped.push((path, e.to_string()));
                continue;
            }
        }
        match Pdfium::bind_to_library(&path) {
            Ok(bindings) => return Ok(Pdfium::new(bindings)),
            Err(e) => last_error = Some(format!("{}: {e:?}", path.display())),
        }
    }
    Err(match last_error {
        Some(msg) => PdfError::Library(msg),
        None => PdfError::LibraryNotFound(skipped),
    })
}

/// The process-wide PDFium instance.
///
/// PDFium is initialised once and never torn down, so every document, worker
/// and test shares one library instance (creating and dropping several
/// `Pdfium` values would destroy the library under the others).
pub fn shared_pdfium() -> Result<&'static Pdfium, &'static PdfError> {
    static CELL: OnceLock<Result<Pdfium, PdfError>> = OnceLock::new();
    CELL.get_or_init(bind_pdfium).as_ref()
}

pub(crate) fn open_error(path: &Path, reason: String) -> PdfError {
    PdfError::Open {
        path: path.to_path_buf(),
        reason,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentInfo {
    pub page_count: usize,
}

/// Opens the document at `path` and reports basic information.
///
/// The file is opened with `std::fs` and streamed into PDFium, so paths with
/// any Unicode characters work (no conversion to a narrow string is involved).
pub fn probe_document(pdfium: &Pdfium, path: &Path) -> Result<DocumentInfo, PdfError> {
    let file = File::open(path).map_err(|e| open_error(path, e.to_string()))?;
    let document = pdfium
        .load_pdf_from_reader(file, None)
        .map_err(|e| open_error(path, format!("{e:?}")))?;
    Ok(DocumentInfo {
        page_count: document.pages().len() as usize,
    })
}
