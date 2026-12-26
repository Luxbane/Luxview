mod common;

use common::{build_pdf, scratch, stream};
use luxview::pdf::worker::{PdfWorker, SearchEvent};
use std::time::Duration;

/// Three pages of text:
///   page 1: "Hello World, hello again"
///   page 2: "Say HELLO once"
///   page 3: "Nothing to see"
fn text_pdf() -> Vec<u8> {
    let page = |contents: u32| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {contents} 0 R \
             /Resources << /Font << /F1 9 0 R >> >> >>"
        )
    };
    let text = |s: &str| stream(&format!("BT /F1 24 Tf 72 700 Td ({s}) Tj ET"));
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_owned(),
        page(6),
        page(7),
        page(8),
        text("Hello World, hello again"),
        text("Say HELLO once"),
        text("Nothing to see"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    build_pdf(&objects)
}

fn open() -> PdfWorker {
    let path = scratch("search", "text.pdf", &text_pdf());
    PdfWorker::open(path, || {}).expect("fixture should open")
}

/// Starts a search and collects its events up to and including `Done`.
fn run_search(worker: &PdfWorker, id: u64, query: &str) -> Vec<SearchEvent> {
    worker.request_search(id, query.to_owned());
    let mut events = Vec::new();
    loop {
        let event = worker
            .recv_search_timeout(Duration::from_secs(10))
            .expect("a search event within 10 s");
        let finished = matches!(&event, SearchEvent::Done { search_id } if *search_id == id);
        events.push(event);
        if finished {
            return events;
        }
    }
}

/// `(page, number of matches)` for every page that had matches.
fn per_page(events: &[SearchEvent], id: u64) -> Vec<(usize, usize)> {
    events
        .iter()
        .filter_map(|e| match e {
            SearchEvent::Matches {
                search_id,
                page,
                matches,
            } if *search_id == id => Some((*page, matches.len())),
            _ => None,
        })
        .collect()
}

#[test]
fn finds_matches_on_every_page_ignoring_case() {
    let worker = open();
    let events = run_search(&worker, 1, "hello");
    assert_eq!(per_page(&events, 1), vec![(0, 2), (1, 1)]);
}

#[test]
fn a_phrase_is_one_match() {
    let worker = open();
    let events = run_search(&worker, 1, "hello again");
    assert_eq!(per_page(&events, 1), vec![(0, 1)]);
}

#[test]
fn a_query_with_no_match_just_finishes() {
    let worker = open();
    let events = run_search(&worker, 7, "zzz");
    assert_eq!(events, vec![SearchEvent::Done { search_id: 7 }]);
}

#[test]
fn match_rectangles_sit_where_the_text_was_drawn() {
    let worker = open();
    let events = run_search(&worker, 1, "world");
    let rect = events
        .iter()
        .find_map(|e| match e {
            SearchEvent::Matches { matches, .. } => matches.first().and_then(|m| m.first()),
            _ => None,
        })
        .expect("one match with a rectangle");
    let [left, bottom, right, top] = *rect;
    // The text starts at x = 72, baseline y = 700, 24 pt tall.
    assert!(left > 72.0 && left < 200.0, "left = {left}");
    assert!(right > left, "right = {right}");
    assert!((690.0..705.0).contains(&bottom), "bottom = {bottom}");
    assert!(top > bottom && top < 740.0, "top = {top}");
}

#[test]
fn a_new_search_replaces_the_one_in_progress() {
    let worker = open();
    worker.request_search(1, "hello".to_owned());
    let events = run_search(&worker, 2, "world");
    // Whatever arrived for the replaced search is ignorable; the new one is complete.
    assert_eq!(per_page(&events, 2), vec![(0, 1)]);
    assert!(events.contains(&SearchEvent::Done { search_id: 2 }));
}

#[test]
fn an_empty_query_cancels_and_reports_nothing() {
    let worker = open();
    worker.request_search(1, String::new());
    assert!(worker.recv_search_timeout(Duration::from_millis(400)).is_none());
}

#[test]
fn searching_does_not_block_rendering() {
    use luxview::pdf::image_ops::Rotation;
    use luxview::pdf::worker::{JobPriority, RenderJob};

    let worker = open();
    worker.request_search(1, "hello".to_owned());
    worker.request_render(RenderJob {
        id: 9,
        page: 0,
        width_px: 200,
        rotation: Rotation::Deg0,
        night: false,
        priority: JobPriority::Page,
    });
    let result = worker
        .recv_timeout(Duration::from_secs(10))
        .expect("render result while a search runs");
    assert_eq!(result.job.id, 9);
    assert!(result.image.is_ok());
}
