//! Checks against real documents kept in `samples/` (not part of the
//! repository). A test is skipped when its document is missing.

use luxview::pdf::worker::PdfWorker;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn sample(name: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples").join(name);
    path.is_file().then_some(path)
}

/// The IEEE paper that Chrome shows these sections for.
const PAPER_166_SECTIONS: [(&str, usize); 14] = [
    ("Abstract", 0),
    ("I. INTRODUCTION", 0),
    ("II. RESEARCH METHODOLOGY", 0),
    ("A. Dataset", 1),
    ("B. Machine Learning Modeling and Parameter Tuning", 1),
    ("C. LLM Configuration", 1),
    ("D. Evaluation", 1),
    ("III. RESULT AND DISCUSSION", 0),
    ("A. Result", 1),
    (
        "B. Qualitative Study Evaluation of LLM Security Analysis (Case Study: https://global.jd.com/)",
        1,
    ),
    ("C. Discussion", 1),
    ("IV. CONCLUSION", 0),
    ("AUTHOR CONTRIBUTORSHIP STATEMENT", 0),
    ("REFERENCES", 0),
];

#[test]
fn paper_166_has_no_bookmarks_but_its_sections_are_found_from_the_text() {
    let Some(path) = sample("paper_166.pdf") else {
        eprintln!("samples/paper_166.pdf is missing; skipping");
        return;
    };
    let worker = PdfWorker::open(path, || {}).expect("sample opens");
    assert!(worker.outline().is_empty(), "the file has no embedded bookmarks");

    let detected = worker
        .recv_detected_outline_timeout(Duration::from_secs(30))
        .expect("sections detected from the text");
    let found: Vec<(&str, usize)> = detected.iter().map(|n| (n.title.as_str(), n.depth)).collect();
    assert_eq!(found, PAPER_166_SECTIONS.to_vec());
    assert!(detected.iter().all(|n| n.page.is_some() && n.y_pt.is_some()));
}
