//! A dedicated thread that owns the open document and renders pages on request,
//! so the UI thread never blocks on PDFium.

use super::image_ops::{PageImage, Rotation, invert_rgb, rotate};
use super::headings::{self, TextLine};
use super::outline::{self, OutlineNode};
use super::properties::{self, DocumentMetadata, FileFacts};
use super::{PdfError, open_error, shared_pdfium};
use pdfium_render::prelude::*;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

/// Largest bitmap side PDFium is asked to produce.
const MAX_SIDE: Pixels = 16_384;

/// Page size in PDF points (1/72 inch), before any viewer rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width_pt: f32,
    pub height_pt: f32,
}

impl PageSize {
    pub fn is_landscape(&self) -> bool {
        self.width_pt > self.height_pt
    }
}

/// How urgent a render is. Page renders always go before thumbnails, so a
/// sidebar full of thumbnails never delays the page being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum JobPriority {
    /// The slide on the audience screen: nothing may delay it.
    Presentation,
    Page,
    Thumbnail,
}

/// One render request. `width_px` is the width of the *returned* image, after
/// rotation, so callers can size a page to a layout slot directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderJob {
    /// Caller-chosen id, echoed back in the result.
    pub id: u64,
    pub page: usize,
    pub width_px: u32,
    pub rotation: Rotation,
    /// Invert colours (night mode).
    pub night: bool,
    pub priority: JobPriority,
}

/// Index of the job to run next: the most urgent, and the oldest among equals.
pub fn pick_next(jobs: &[RenderJob]) -> Option<usize> {
    jobs.iter()
        .enumerate()
        .min_by_key(|(index, job)| (job.priority, *index))
        .map(|(index, _)| index)
}

#[derive(Debug)]
pub struct RenderResult {
    pub job: RenderJob,
    pub image: Result<PageImage, String>,
}

/// What the worker learns about a document when it opens it.
struct DocumentData {
    page_sizes: Vec<PageSize>,
    outline: Vec<OutlineNode>,
    metadata: DocumentMetadata,
    file_facts: FileFacts,
}

/// A rectangle on a page in PDF points, measured from the page's bottom-left
/// corner: `[left, bottom, right, top]`.
pub type PageRect = [f32; 4];

/// Progress of a text search, sent as pages are scanned.
#[derive(Debug, Clone, PartialEq)]
pub enum SearchEvent {
    /// Matches found on one page, in reading order. A match that wraps onto
    /// several lines has several rectangles.
    Matches {
        search_id: u64,
        page: usize,
        matches: Vec<Vec<PageRect>>,
    },
    /// Every page has been scanned.
    Done { search_id: u64 },
}

enum Request {
    Render(RenderJob),
    /// Starts a search, replacing any search in progress. An empty query only
    /// cancels the running search.
    Search { id: u64, query: String },
}

struct ActiveSearch {
    id: u64,
    query: String,
    next_page: usize,
}

/// Reading the text of every page, one page at a time, to find headings in a
/// document that has no bookmarks. Skipped for very long documents.
const MAX_HEADING_SCAN_PAGES: usize = 600;

struct HeadingScan {
    next_page: usize,
    lines: Vec<TextLine>,
}

pub struct PdfWorker {
    requests: Option<Sender<Request>>,
    results: Receiver<RenderResult>,
    search_events: Receiver<SearchEvent>,
    detected_outline: Receiver<Vec<OutlineNode>>,
    page_sizes: Vec<PageSize>,
    outline: Vec<OutlineNode>,
    metadata: DocumentMetadata,
    file_facts: FileFacts,
    thread: Option<JoinHandle<()>>,
}

impl PdfWorker {
    /// Opens `path` on a new worker thread. `on_result` is called (on the worker
    /// thread) after each finished render, e.g. to request a UI repaint.
    pub fn open(
        path: PathBuf,
        on_result: impl Fn() + Send + 'static,
    ) -> Result<Self, PdfError> {
        let (req_tx, req_rx) = mpsc::channel::<Request>();
        let (res_tx, res_rx) = mpsc::channel::<RenderResult>();
        let (search_tx, search_rx) = mpsc::channel::<SearchEvent>();
        let (detected_tx, detected_rx) = mpsc::channel::<Vec<OutlineNode>>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<DocumentData, PdfError>>();

        let thread = std::thread::Builder::new()
            .name("luxview-pdf".into())
            .spawn(move || {
                run(
                    path,
                    req_rx,
                    res_tx,
                    search_tx,
                    detected_tx,
                    ready_tx,
                    on_result,
                )
            })
            .map_err(|e| PdfError::Library(format!("cannot start PDF thread: {e}")))?;

        match ready_rx.recv() {
            Ok(Ok(data)) => Ok(Self {
                requests: Some(req_tx),
                results: res_rx,
                search_events: search_rx,
                detected_outline: detected_rx,
                page_sizes: data.page_sizes,
                outline: data.outline,
                metadata: data.metadata,
                file_facts: data.file_facts,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(PdfError::Library(
                "the PDF thread stopped unexpectedly".into(),
            )),
        }
    }

    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    pub fn page_sizes(&self) -> &[PageSize] {
        &self.page_sizes
    }

    /// The document's sections, depth first. Empty when the PDF has none.
    pub fn outline(&self) -> &[OutlineNode] {
        &self.outline
    }

    /// Title, author and the other entries of the document information dictionary.
    pub fn metadata(&self) -> &DocumentMetadata {
        &self.metadata
    }

    /// File size, PDF version and linearization.
    pub fn file_facts(&self) -> &FileFacts {
        &self.file_facts
    }

    /// Queues a render. The result arrives via [`try_recv`](Self::try_recv).
    pub fn request_render(&self, job: RenderJob) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(Request::Render(job));
        }
    }

    /// Starts searching all pages for `query` (case-insensitive), replacing a
    /// search in progress. Results arrive via [`try_recv_search`](Self::try_recv_search).
    /// An empty query just cancels the running search.
    pub fn request_search(&self, id: u64, query: String) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(Request::Search { id, query });
        }
    }

    pub fn try_recv_search(&self) -> Option<SearchEvent> {
        self.search_events.try_recv().ok()
    }

    /// Sections found from the page text, for a PDF without bookmarks. They
    /// arrive some time after the document opens, and only when headings were
    /// found.
    pub fn try_recv_detected_outline(&self) -> Option<Vec<OutlineNode>> {
        self.detected_outline.try_recv().ok()
    }

    pub fn recv_detected_outline_timeout(&self, timeout: Duration) -> Option<Vec<OutlineNode>> {
        self.detected_outline.recv_timeout(timeout).ok()
    }

    pub fn recv_search_timeout(&self, timeout: Duration) -> Option<SearchEvent> {
        self.search_events.recv_timeout(timeout).ok()
    }

    pub fn try_recv(&self) -> Option<RenderResult> {
        self.results.try_recv().ok()
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Option<RenderResult> {
        self.results.recv_timeout(timeout).ok()
    }
}

impl Drop for PdfWorker {
    fn drop(&mut self) {
        // Closing the request channel ends the worker loop.
        self.requests.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    path: PathBuf,
    requests: Receiver<Request>,
    results: Sender<RenderResult>,
    search_events: Sender<SearchEvent>,
    detected: Sender<Vec<OutlineNode>>,
    ready: Sender<Result<DocumentData, PdfError>>,
    on_result: impl Fn(),
) {
    let pdfium = match shared_pdfium() {
        Ok(p) => p,
        Err(e) => {
            let _ = ready.send(Err(e.clone()));
            return;
        }
    };
    let file = match File::open(&path) {
        Ok(f) => f,
        Err(e) => {
            let _ = ready.send(Err(open_error(&path, e.to_string())));
            return;
        }
    };
    let document = match pdfium.load_pdf_from_reader(file, None) {
        Ok(d) => d,
        Err(e) => {
            let _ = ready.send(Err(open_error(&path, format!("{e:?}"))));
            return;
        }
    };

    let pages = document.pages();
    let mut sizes = Vec::with_capacity(pages.len() as usize);
    for index in 0..pages.len() {
        match pages.page_size(index) {
            Ok(rect) => sizes.push(PageSize {
                width_pt: rect.width().value,
                height_pt: rect.height().value,
            }),
            Err(e) => {
                let _ = ready.send(Err(open_error(&path, format!("page {index}: {e:?}"))));
                return;
            }
        }
    }
    let outline = outline::read(&document);
    let needs_heading_scan = outline.is_empty() && (1..=MAX_HEADING_SCAN_PAGES).contains(&sizes.len());
    let _ = ready.send(Ok(DocumentData {
        page_sizes: sizes,
        outline,
        metadata: properties::read_metadata(&document),
        file_facts: properties::read_file_facts(&path),
    }));

    let page_count = document.pages().len() as usize;
    let mut backlog: Vec<RenderJob> = Vec::new();
    let mut search: Option<ActiveSearch> = None;
    let mut scan = needs_heading_scan.then(|| HeadingScan {
        next_page: 0,
        lines: Vec::new(),
    });
    loop {
        if backlog.is_empty() && search.is_none() && scan.is_none() {
            match requests.recv() {
                Ok(request) => accept(request, &mut backlog, &mut search),
                Err(_) => break,
            }
        }
        while let Ok(request) = requests.try_recv() {
            accept(request, &mut backlog, &mut search);
        }

        // Page renders come first, then the search one page at a time, then
        // thumbnails. Searching page by page lets new requests cut in.
        let next = pick_next(&backlog);
        let urgent = next.filter(|&i| backlog[i].priority != JobPriority::Thumbnail);
        let render_now = urgent.or(if search.is_none() { next } else { None });
        if let Some(index) = render_now {
            let job = backlog.remove(index);
            let image = render(&document, &job);
            if results.send(RenderResult { job, image }).is_err() {
                break;
            }
            on_result();
        } else if let Some(active) = &mut search {
            let (id, page) = (active.id, active.next_page);
            if page >= page_count {
                search = None;
                let _ = search_events.send(SearchEvent::Done { search_id: id });
                on_result();
            } else {
                active.next_page += 1;
                // A page that cannot be read is skipped, not fatal.
                let matches = search_page(&document, page, &active.query).unwrap_or_default();
                if !matches.is_empty() {
                    let event = SearchEvent::Matches {
                        search_id: id,
                        page,
                        matches,
                    };
                    if search_events.send(event).is_err() {
                        break;
                    }
                    on_result();
                }
            }
        } else if let Some(active) = &mut scan {
            // Idle time: read one more page of text for the heading detector.
            if active.next_page >= page_count {
                let nodes = headings::detect_headings(&active.lines, page_count);
                scan = None;
                if !nodes.is_empty() {
                    if detected.send(nodes).is_err() {
                        break;
                    }
                    on_result();
                }
            } else {
                let page = active.next_page;
                active.next_page += 1;
                active.lines.extend(headings::extract_lines(&document, page));
            }
        }
    }
}

fn accept(request: Request, backlog: &mut Vec<RenderJob>, search: &mut Option<ActiveSearch>) {
    match request {
        Request::Render(job) => backlog.push(job),
        Request::Search { id, query } => {
            *search = if query.trim().is_empty() {
                None
            } else {
                Some(ActiveSearch {
                    id,
                    query,
                    next_page: 0,
                })
            };
        }
    }
}

/// Finds `query` on one page. Each match is the list of rectangles it covers.
fn search_page(
    document: &PdfDocument,
    page_index: usize,
    query: &str,
) -> Result<Vec<Vec<PageRect>>, String> {
    let index = PdfPageIndex::try_from(page_index)
        .map_err(|_| format!("page {page_index} is out of range"))?;
    let page = document
        .pages()
        .get(index)
        .map_err(|e| format!("page {page_index}: {e:?}"))?;
    let text = page
        .text()
        .map_err(|e| format!("text of page {page_index}: {e:?}"))?;
    let search = text
        .search(query, &PdfSearchOptions::new())
        .map_err(|e| format!("search page {page_index}: {e:?}"))?;

    let mut matches = Vec::new();
    for segments in search.iter(PdfSearchDirection::SearchForward) {
        let rects: Vec<PageRect> = segments
            .iter()
            .map(|segment| {
                let b = segment.bounds();
                [b.left().value, b.bottom().value, b.right().value, b.top().value]
            })
            .collect();
        if !rects.is_empty() {
            matches.push(rects);
        }
    }
    Ok(matches)
}

fn render(document: &PdfDocument, job: &RenderJob) -> Result<PageImage, String> {
    let index = PdfPageIndex::try_from(job.page)
        .map_err(|_| format!("page {} is out of range", job.page))?;
    let page = document
        .pages()
        .get(index)
        .map_err(|e| format!("page {}: {e:?}", job.page))?;

    // For 90/270 degree views the final width is the unrotated height, so the
    // page is rendered with that side fixed and rotated afterwards.
    let side = job.width_px.clamp(8, MAX_SIDE as u32) as Pixels;
    let config = PdfRenderConfig::new()
        .set_maximum_width(MAX_SIDE)
        .set_maximum_height(MAX_SIDE);
    let config = if job.rotation.swaps_axes() {
        config.set_target_height(side)
    } else {
        config.set_target_width(side)
    };

    let bitmap = page
        .render_with_config(&config)
        .map_err(|e| format!("render page {}: {e:?}", job.page))?;
    let (width, height) = (bitmap.width() as u32, bitmap.height() as u32);
    let mut rgba = bitmap.as_rgba_bytes();
    if rgba.len() != width as usize * height as usize * 4 {
        return Err(format!(
            "unexpected bitmap size for page {}: {} bytes for {width}x{height}",
            job.page,
            rgba.len()
        ));
    }
    if job.night {
        invert_rgb(&mut rgba);
    }
    Ok(rotate(PageImage { width, height, rgba }, job.rotation))
}

/// Convenience for tests and tools: open, render one page, close.
pub fn render_once(path: &Path, job: RenderJob) -> Result<PageImage, String> {
    let worker = PdfWorker::open(path.to_path_buf(), || {}).map_err(|e| e.to_string())?;
    worker.request_render(job);
    worker
        .recv_timeout(Duration::from_secs(30))
        .ok_or_else(|| "render timed out".to_owned())?
        .image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: u64, priority: JobPriority) -> RenderJob {
        RenderJob {
            id,
            page: 0,
            width_px: 100,
            rotation: Rotation::Deg0,
            night: false,
            priority,
        }
    }

    #[test]
    fn nothing_to_pick_from_an_empty_backlog() {
        assert_eq!(pick_next(&[]), None);
    }

    #[test]
    fn page_renders_go_before_thumbnails() {
        let jobs = [
            job(1, JobPriority::Thumbnail),
            job(2, JobPriority::Thumbnail),
            job(3, JobPriority::Page),
            job(4, JobPriority::Page),
        ];
        assert_eq!(pick_next(&jobs), Some(2));
    }

    #[test]
    fn the_audience_slide_goes_before_everything_else() {
        let jobs = [
            job(1, JobPriority::Thumbnail),
            job(2, JobPriority::Page),
            job(3, JobPriority::Presentation),
            job(4, JobPriority::Page),
        ];
        assert_eq!(pick_next(&jobs), Some(2));
    }

    #[test]
    fn equal_priorities_keep_their_arrival_order() {
        let jobs = [job(1, JobPriority::Thumbnail), job(2, JobPriority::Thumbnail)];
        assert_eq!(pick_next(&jobs), Some(0));
        let jobs = [job(1, JobPriority::Page), job(2, JobPriority::Page)];
        assert_eq!(pick_next(&jobs), Some(0));
    }
}
