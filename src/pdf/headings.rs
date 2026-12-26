//! Finding the sections of a PDF that has no bookmarks, from its text.
//!
//! Many PDFs (papers re-processed by a publisher, scans exported from other
//! tools) carry no outline. The headings are still visible on the page, so
//! this module reads the text line by line and picks out the lines that look
//! like headings: numbered ones (`I.`, `1.2`, `A.`), well-known names
//! (`Abstract`, `References`) and, for unnumbered documents, lines set
//! clearly larger than the body text. Only `extract_lines` talks to PDFium;
//! everything else works on plain data and is tested without a PDF.

use super::outline::OutlineNode;
use pdfium_render::prelude::*;
use std::collections::HashMap;

/// One line of text as laid out on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct TextLine {
    pub page: usize,
    pub text: String,
    /// The font size most of the line is set in, in points.
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    /// Position on the page in points, measured from the bottom-left corner.
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// Number of visible (non-space) characters.
    pub glyphs: usize,
    /// Index of the first visible character on the page, used to look up its font.
    pub first_char: usize,
}

// ---------------------------------------------------------------------------
// Reading lines from a page (PDFium)
// ---------------------------------------------------------------------------

/// Longest line that can be a heading, in characters.
const MAX_HEADING_CHARS: usize = 140;
const MAX_HEADING_WORDS: usize = 16;

#[derive(Default)]
struct LineBuilder {
    text: String,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    glyphs: usize,
    bold_glyphs: usize,
    first_char: usize,
    sizes: Vec<(i32, usize)>,
}

impl LineBuilder {
    fn is_empty(&self) -> bool {
        self.glyphs == 0
    }

    fn center_y(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }

    fn space(&mut self) {
        if !self.is_empty() && !self.text.ends_with(' ') {
            self.text.push(' ');
        }
    }

    fn push(&mut self, c: char, rect: [f32; 4], size: f32, bold: bool, index: usize) {
        let [left, bottom, right, top] = rect;
        if self.is_empty() {
            *self = LineBuilder {
                left,
                right,
                top,
                bottom,
                first_char: index,
                ..LineBuilder::default()
            };
        }
        self.text.push(c);
        self.left = self.left.min(left);
        self.right = self.right.max(right);
        self.top = self.top.max(top);
        self.bottom = self.bottom.min(bottom);
        self.glyphs += 1;
        self.bold_glyphs += usize::from(bold);
        let key = (size * 10.0).round() as i32;
        match self.sizes.iter_mut().find(|(k, _)| *k == key) {
            Some((_, count)) => *count += 1,
            None => self.sizes.push((key, 1)),
        }
    }

    /// Whether a character at `rect` continues this line.
    fn continues_with(&self, rect: [f32; 4], size: f32) -> bool {
        if self.is_empty() {
            return true;
        }
        let [left, bottom, _, top] = rect;
        let reference = size.max(1.0);
        let same_row = ((bottom + top) / 2.0 - self.center_y()).abs() <= 0.6 * reference;
        let not_backwards = left >= self.right - 3.0 * reference;
        let not_far_ahead = left <= self.right + 4.0 * reference;
        same_row && not_backwards && not_far_ahead
    }

    fn finish(&mut self, page: usize, out: &mut Vec<TextLine>) {
        if self.is_empty() {
            *self = LineBuilder::default();
            return;
        }
        let size = self
            .sizes
            .iter()
            .max_by_key(|(_, count)| *count)
            .map_or(0.0, |(key, _)| *key as f32 / 10.0);
        out.push(TextLine {
            page,
            text: self.text.trim().to_owned(),
            size,
            bold: self.bold_glyphs * 2 > self.glyphs,
            italic: false,
            left: self.left,
            right: self.right,
            top: self.top,
            bottom: self.bottom,
            glyphs: self.glyphs,
            first_char: self.first_char,
        });
        *self = LineBuilder::default();
    }
}

fn weight_value(weight: PdfFontWeight) -> u32 {
    match weight {
        PdfFontWeight::Weight100 => 100,
        PdfFontWeight::Weight200 => 200,
        PdfFontWeight::Weight300 => 300,
        PdfFontWeight::Weight400Normal => 400,
        PdfFontWeight::Weight500 => 500,
        PdfFontWeight::Weight600 => 600,
        PdfFontWeight::Weight700Bold => 700,
        PdfFontWeight::Weight800 => 800,
        PdfFontWeight::Weight900 => 900,
        PdfFontWeight::Custom(value) => value,
    }
}

fn name_says_italic(font_name: &str) -> bool {
    let name = font_name.to_ascii_lowercase();
    name.contains("italic") || name.contains("oblique") || name.ends_with("-it") || name.contains(",it")
}

fn name_says_bold(font_name: &str) -> bool {
    let name = font_name.to_ascii_lowercase();
    ["bold", "black", "heavy", "semibold", "demi"]
        .iter()
        .any(|word| name.contains(word))
}

/// Reads the lines of text on one page. A page without text, or one that
/// cannot be read, gives no lines.
pub fn extract_lines(document: &PdfDocument, page_index: usize) -> Vec<TextLine> {
    let Ok(index) = PdfPageIndex::try_from(page_index) else {
        return Vec::new();
    };
    let Ok(page) = document.pages().get(index) else {
        return Vec::new();
    };
    let Ok(text) = page.text() else {
        return Vec::new();
    };
    let chars = text.chars();

    let mut lines = Vec::new();
    let mut line = LineBuilder::default();
    for ch in chars.iter() {
        let Some(c) = ch.unicode_char() else { continue };
        if c == '\r' || c == '\n' {
            line.finish(page_index, &mut lines);
            continue;
        }
        if c.is_whitespace() {
            line.space();
            continue;
        }
        let Ok(bounds) = ch.loose_bounds() else { continue };
        let rect = [
            bounds.left().value,
            bounds.bottom().value,
            bounds.right().value,
            bounds.top().value,
        ];
        let size = ch.scaled_font_size().value;
        if !line.continues_with(rect, size) {
            line.finish(page_index, &mut lines);
        }
        let bold = ch.font_weight().is_some_and(|w| weight_value(w) >= 600);
        line.push(c, rect, size, bold, ch.index());
    }
    line.finish(page_index, &mut lines);

    // Looking at a character's font is slow, so only the lines that are short
    // enough to be headings get a closer look.
    for line in &mut lines {
        if line.text.chars().count() > MAX_HEADING_CHARS {
            continue;
        }
        if let Ok(first) = chars.get(line.first_char) {
            let font = first.font_name();
            line.italic = name_says_italic(&font) || first.font_is_italic();
            line.bold = line.bold || name_says_bold(&font);
        }
    }
    lines
}

// ---------------------------------------------------------------------------
// Recognising headings (pure)
// ---------------------------------------------------------------------------

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Share of the letters in `text` that are upper case; 0 when there are
/// fewer than three letters, so that "A" or "5G" never count as capitals.
fn caps_ratio(text: &str) -> f32 {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() < 3 {
        return 0.0;
    }
    letters.iter().filter(|c| c.is_uppercase()).count() as f32 / letters.len() as f32
}

/// `II. RESEARCH METHODOLOGY` -> `RESEARCH METHODOLOGY`.
fn roman_rest(text: &str) -> Option<&str> {
    let end = text.find('.')?;
    let token = &text[..end];
    let valid = !token.is_empty() && token.len() <= 5 && token.chars().all(|c| matches!(c, 'I' | 'V' | 'X'));
    if !valid {
        return None;
    }
    rest_after_marker(&text[end + 1..])
}

/// `A. Dataset` -> `Dataset`.
fn letter_rest(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let letter = chars.next()?;
    if !letter.is_ascii_uppercase() || chars.next()? != '.' {
        return None;
    }
    rest_after_marker(&text[2..])
}

/// `1.2 Methods` -> (2, `Methods`): the depth of the number and the rest.
fn decimal_rest(text: &str) -> Option<(usize, &str)> {
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut groups = 0;
    loop {
        let start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        let digits = pos - start;
        if digits == 0 || digits > 2 {
            return None;
        }
        if groups == 0 && text[start..pos].parse::<u32>().ok()? > 60 {
            return None;
        }
        groups += 1;
        // Another ".digits" group follows, or the number ends here.
        if pos + 1 < bytes.len() && bytes[pos] == b'.' && bytes[pos + 1].is_ascii_digit() {
            pos += 1;
            continue;
        }
        break;
    }
    if pos < bytes.len() && bytes[pos] == b'.' {
        pos += 1;
    }
    rest_after_marker(&text[pos..]).map(|rest| (groups, rest))
}

/// The text after a numbering marker: separated by space and starting with a
/// capital letter or digit, as headings do.
fn rest_after_marker(after: &str) -> Option<&str> {
    let rest = after.trim_start();
    if rest.len() == after.len() {
        return None; // no space after the marker
    }
    let first = rest.chars().next()?;
    (first.is_uppercase() || first.is_ascii_digit()).then_some(rest)
}

const KNOWN_HEADINGS: [&str; 26] = [
    "abstract",
    "introduction",
    "background",
    "related work",
    "related works",
    "literature review",
    "methodology",
    "methods",
    "materials and methods",
    "results",
    "results and discussion",
    "discussion",
    "conclusion",
    "conclusions",
    "conclusion and future work",
    "future work",
    "references",
    "bibliography",
    "acknowledgment",
    "acknowledgments",
    "acknowledgement",
    "acknowledgements",
    "appendix",
    "executive summary",
    "summary",
    "author contributorship statement",
];

fn is_known_heading(text: &str) -> bool {
    let cleaned = text.trim().trim_end_matches([':', '.']).to_lowercase();
    KNOWN_HEADINGS.contains(&cleaned.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Roman,
    Decimal(usize),
    Letter,
    /// A well-known heading such as "References".
    Named,
    /// An unnumbered line in capitals, like "AUTHOR CONTRIBUTORSHIP STATEMENT".
    /// Needs a paragraph to end just above it, or it may be a wrapped line.
    Shout,
    /// Unnumbered text set larger than the body.
    Larger,
}

impl Kind {
    fn is_numbered(self) -> bool {
        matches!(self, Kind::Roman | Kind::Decimal(_) | Kind::Letter)
    }
}

#[derive(Debug, Clone)]
struct Candidate {
    kind: Kind,
    title: String,
    page: usize,
    top: f32,
    size: f32,
}

/// The size most body text is set in: the most common size among lines long
/// enough to be running text.
fn body_size(lines: &[TextLine]) -> f32 {
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for line in lines.iter().filter(|l| l.glyphs >= 30) {
        *counts.entry((line.size * 10.0).round() as i32).or_default() += line.glyphs;
    }
    if counts.is_empty() {
        for line in lines {
            *counts.entry((line.size * 10.0).round() as i32).or_default() += line.glyphs;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(size, count)| (count, size))
        .map_or(0.0, |(size, _)| size as f32 / 10.0)
}

/// Text that appears on many pages is a running header or footer.
fn repeated_texts(lines: &[TextLine], page_count: usize) -> Vec<String> {
    if page_count < 4 {
        return Vec::new();
    }
    let key = |line: &TextLine| -> String {
        line.text
            .chars()
            .filter(|c| c.is_alphabetic())
            .collect::<String>()
            .to_lowercase()
    };
    let mut pages: HashMap<String, Vec<usize>> = HashMap::new();
    for line in lines {
        let k = key(line);
        if k.len() >= 3 {
            let list = pages.entry(k).or_default();
            if !list.contains(&line.page) {
                list.push(line.page);
            }
        }
    }
    let needed = (page_count * 2 / 5).max(3);
    pages
        .into_iter()
        .filter(|(_, list)| list.len() >= needed)
        .map(|(k, _)| k)
        .collect()
}

fn looks_like_caption(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["fig.", "fig ", "figure", "table", "tab.", "algorithm", "listing"]
        .iter()
        .any(|p| lower.starts_with(p))
}

fn classify(line: &TextLine, body: f32) -> Option<(Kind, String)> {
    let text = line.text.trim();
    let chars = text.chars().count();
    if chars < 3 || chars > MAX_HEADING_CHARS || word_count(text) > MAX_HEADING_WORDS {
        return None;
    }
    if text.ends_with(',') || text.ends_with(';') || looks_like_caption(text) {
        return None;
    }
    if text.starts_with('[') || !text.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    let larger = body > 0.0 && line.size >= body * 1.08;
    let emphasis = line.bold || line.italic || larger || caps_ratio(text) >= 0.7;

    // "Abstract-" or "Abstract." running into its paragraph.
    if line.page <= 1 && (line.italic || line.bold) {
        let lower = text.to_lowercase();
        if let Some(rest) = lower.strip_prefix("abstract") {
            if rest.starts_with(['\u{2014}', '\u{2013}', '-', ':', '.']) {
                return Some((Kind::Named, "Abstract".to_owned()));
            }
        }
    }

    if let Some(rest) = roman_rest(text) {
        let shout = caps_ratio(rest) >= 0.6;
        if word_count(rest) <= 12 && (shout || emphasis) && !text.ends_with('.') {
            return Some((Kind::Roman, text.to_owned()));
        }
    }
    if let Some((depth, rest)) = decimal_rest(text) {
        if word_count(rest) <= 14 && emphasis && !text.ends_with('.') {
            return Some((Kind::Decimal(depth), text.to_owned()));
        }
    }
    if let Some(rest) = letter_rest(text) {
        let styled = line.italic || line.bold || larger;
        if word_count(rest) <= 14 && styled && !text.ends_with('.') {
            return Some((Kind::Letter, text.to_owned()));
        }
    }
    // A plain word like "Summary" inside a table is not a heading, so a name
    // only counts when the line is also set apart from the body text.
    let at_body_size = body <= 0.0 || line.size >= body * 0.95;
    if is_known_heading(text) && emphasis && (at_body_size || caps_ratio(text) >= 0.7) {
        return Some((Kind::Named, text.trim_end_matches([':', '.']).to_owned()));
    }
    let words = word_count(text);
    if (2..=7).contains(&words)
        && chars >= 10
        && caps_ratio(text) >= 0.9
        && !text.chars().any(|c| c.is_ascii_digit())
        && !text.ends_with('.')
        && (body <= 0.0 || line.size >= body * 0.75)
    {
        return Some((Kind::Shout, text.to_owned()));
    }
    if body > 0.0 && line.size >= body * 1.2 && words <= 12 && !text.ends_with('.') {
        return Some((Kind::Larger, text.to_owned()));
    }
    None
}

/// Whether `next` is the second line of a heading that wrapped.
fn continues_heading(first: &Candidate, last: &TextLine, next: &TextLine) -> bool {
    first.kind.is_numbered()
        && next.page == last.page
        && (next.size - last.size).abs() < 0.6
        && next.bold == last.bold
        && next.italic == last.italic
        && last.bottom - next.top >= -1.0
        && last.bottom - next.top <= last.size * 0.9
        && (next.left - last.left).abs() < last.size * 2.0
        && word_count(&next.text) <= 10
        && !next.text.trim().ends_with('.')
        && roman_rest(next.text.trim()).is_none()
        && letter_rest(next.text.trim()).is_none()
        && decimal_rest(next.text.trim()).is_none()
}

/// The width of a full line of running text: a high percentile of the widths
/// of long lines, so one wide title line does not set it.
fn full_line_width(lines: &[TextLine]) -> f32 {
    let mut widths: Vec<f32> = lines
        .iter()
        .filter(|l| l.glyphs >= 30)
        .map(|l| l.right - l.left)
        .collect();
    if widths.is_empty() {
        return 0.0;
    }
    widths.sort_by(f32::total_cmp);
    widths[(widths.len() - 1) * 9 / 10]
}

/// Whether `line` closes a paragraph: it ends in sentence punctuation, or it
/// is clearly shorter than a full line.
fn ends_paragraph(line: &TextLine, full_width: f32) -> bool {
    let text = line.text.trim_end();
    let ends_sentence = text.ends_with(['.', ':', '?', '!', ')', ']']);
    let short = full_width > 0.0 && (line.right - line.left) < 0.7 * full_width;
    ends_sentence || short
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Picks the headings out of a document's lines, in reading order. Returns an
/// empty list when fewer than two are found, since one heading is no outline.
pub fn detect_headings(lines: &[TextLine], page_count: usize) -> Vec<OutlineNode> {
    let body = body_size(lines);
    let full_width = full_line_width(lines);
    let repeated = repeated_texts(lines, page_count);
    let letters_only = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphabetic())
            .collect::<String>()
            .to_lowercase()
    };

    // 1. Candidates, merging headings that wrapped onto a second line.
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        i += 1;
        if repeated.contains(&letters_only(&line.text)) {
            continue;
        }
        let Some((kind, title)) = classify(line, body) else {
            continue;
        };
        if kind == Kind::Shout {
            let index = i - 1;
            let after_paragraph = index == 0
                || lines[index - 1].page != line.page
                || ends_paragraph(&lines[index - 1], full_width);
            if !after_paragraph {
                continue;
            }
        }
        let mut candidate = Candidate {
            kind,
            title: collapse_spaces(&title),
            page: line.page,
            top: line.top,
            size: line.size,
        };
        let mut last = line;
        while i < lines.len()
            && continues_heading(&candidate, last, &lines[i])
            && classify(&lines[i], body).is_none()
        {
            candidate.title = format!("{} {}", candidate.title, collapse_spaces(&lines[i].text));
            last = &lines[i];
            i += 1;
        }
        candidates.push(candidate);
    }

    // 2. A paper with numbered sections keeps only those and the named
    //    headings; otherwise headings are told apart by size.
    let numbered = candidates.iter().filter(|c| c.kind.is_numbered()).count();
    if numbered >= 2 {
        candidates.retain(|c| c.kind != Kind::Larger);
    } else {
        candidates.retain(|c| !c.kind.is_numbered());
        drop_title(&mut candidates, body);
    }

    // 3. Levels.
    let sizes = distinct_sizes(&candidates);
    let mut nodes: Vec<OutlineNode> = Vec::new();
    let mut seen_top_level = false;
    for candidate in &candidates {
        let wanted = match candidate.kind {
            Kind::Roman => 0,
            Kind::Decimal(depth) => depth.saturating_sub(1),
            Kind::Letter => usize::from(seen_top_level),
            Kind::Named | Kind::Shout => 0,
            Kind::Larger => sizes.iter().position(|&s| s == size_key(candidate.size)).unwrap_or(0),
        };
        if wanted == 0 {
            seen_top_level = true;
        }
        let depth = wanted.min(nodes.last().map_or(0, |n| n.depth + 1));
        if nodes
            .last()
            .is_some_and(|n| n.title == candidate.title && n.page == Some(candidate.page))
        {
            continue;
        }
        nodes.push(OutlineNode {
            title: candidate.title.clone(),
            depth,
            page: Some(candidate.page),
            y_pt: Some(candidate.top),
        });
    }

    if nodes.len() < 2 { Vec::new() } else { nodes }
}

fn size_key(size: f32) -> i32 {
    (size * 10.0).round() as i32
}

/// The distinct sizes of size-based headings, largest first, at most three.
fn distinct_sizes(candidates: &[Candidate]) -> Vec<i32> {
    let mut sizes: Vec<i32> = candidates
        .iter()
        .filter(|c| c.kind == Kind::Larger)
        .map(|c| size_key(c.size))
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    sizes.truncate(3);
    sizes
}

/// Removes the document title: the largest text, found only on the first
/// page and only once or twice.
fn drop_title(candidates: &mut Vec<Candidate>, body: f32) {
    let Some(largest) = candidates.iter().map(|c| size_key(c.size)).max() else {
        return;
    };
    if (largest as f32 / 10.0) < body * 1.5 {
        return;
    }
    let with_size: Vec<usize> = (0..candidates.len())
        .filter(|&i| size_key(candidates[i].size) == largest)
        .collect();
    if with_size.len() <= 3 && with_size.iter().all(|&i| candidates[i].page == 0) {
        let mut index = 0;
        candidates.retain(|_| {
            let keep = !with_size.contains(&index);
            index += 1;
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: f32 = 10.0;

    fn line(page: usize, y: f32, text: &str, size: f32, bold: bool, italic: bool) -> TextLine {
        TextLine {
            page,
            text: text.to_owned(),
            size,
            bold,
            italic,
            left: 50.0,
            right: 50.0 + text.chars().count() as f32 * size * 0.5,
            top: y + size,
            bottom: y,
            glyphs: text.chars().filter(|c| !c.is_whitespace()).count(),
            first_char: 0,
        }
    }

    fn body(page: usize, y: f32) -> TextLine {
        line(
            page,
            y,
            "The quick brown fox jumps over the lazy dog while reading a paper.",
            BODY,
            false,
            false,
        )
    }

    /// Body text filler so the body size is well defined.
    fn filler(page: usize, count: usize, from_y: f32) -> Vec<TextLine> {
        (0..count).map(|i| body(page, from_y - 12.0 * i as f32)).collect()
    }

    fn titles(nodes: &[OutlineNode]) -> Vec<(&str, usize)> {
        nodes.iter().map(|n| (n.title.as_str(), n.depth)).collect()
    }

    /// A two-page IEEE-style paper, the layout of the file this was built for.
    fn ieee_paper() -> Vec<TextLine> {
        let mut lines = vec![
            // The title is much larger than the body text.
            line(0, 740.0, "LLM Comparison For Phishing Detection Using Machine Learning", 24.0, true, false),
            line(0, 700.0, "Jeremy Nicholas Dhilan Lagito", 11.0, false, false),
            line(0, 640.0, "Abstract\u{2014} Phishing is one of the most widely used and", 10.0, true, true),
        ];
        lines.extend(filler(0, 8, 620.0));
        lines.push(line(0, 500.0, "I. INTRODUCTION", 8.0, false, false));
        lines.extend(filler(0, 6, 480.0));
        lines.push(line(1, 700.0, "II. RESEARCH METHODOLOGY", 8.0, false, false));
        lines.push(line(1, 680.0, "A. Dataset", 10.0, false, true));
        lines.extend(filler(1, 4, 660.0));
        lines.push(line(1, 600.0, "B. Machine Learning Modeling and Parameter Tuning", 10.0, false, true));
        lines.extend(filler(1, 4, 580.0));
        lines.push(line(1, 520.0, "III. RESULT AND DISCUSSION", 8.0, false, false));
        lines.push(line(1, 500.0, "A. Result", 10.0, false, true));
        lines.extend(filler(1, 3, 480.0));
        lines.push(line(1, 440.0, "IV. CONCLUSION", 8.0, false, false));
        lines.extend(filler(1, 3, 420.0));
        lines.push(line(1, 380.0, "AUTHOR CONTRIBUTORSHIP STATEMENT", 8.0, false, false));
        lines.extend(filler(1, 2, 360.0));
        lines.push(line(1, 320.0, "REFERENCES", 8.0, false, false));
        lines.push(line(1, 300.0, "[1] J. Smith, \"A paper,\" in Proc. IEEE, 2024.", 8.0, false, false));
        lines
    }

    #[test]
    fn finds_the_sections_of_an_ieee_paper_like_chrome_does() {
        let nodes = detect_headings(&ieee_paper(), 2);
        assert_eq!(
            titles(&nodes),
            vec![
                ("Abstract", 0),
                ("I. INTRODUCTION", 0),
                ("II. RESEARCH METHODOLOGY", 0),
                ("A. Dataset", 1),
                ("B. Machine Learning Modeling and Parameter Tuning", 1),
                ("III. RESULT AND DISCUSSION", 0),
                ("A. Result", 1),
                ("IV. CONCLUSION", 0),
                ("AUTHOR CONTRIBUTORSHIP STATEMENT", 0),
                ("REFERENCES", 0),
            ]
        );
    }

    #[test]
    fn each_section_points_to_its_page_and_position() {
        let nodes = detect_headings(&ieee_paper(), 2);
        let intro = nodes.iter().find(|n| n.title == "I. INTRODUCTION").unwrap();
        assert_eq!(intro.page, Some(0));
        assert_eq!(intro.y_pt, Some(508.0)); // top of the line: bottom 500 + size 8
        let method = nodes.iter().find(|n| n.title == "II. RESEARCH METHODOLOGY").unwrap();
        assert_eq!(method.page, Some(1));
    }

    #[test]
    fn the_document_title_and_author_names_are_not_sections() {
        let nodes = detect_headings(&ieee_paper(), 2);
        assert!(nodes.iter().all(|n| !n.title.contains("Phishing Detection")));
        assert!(nodes.iter().all(|n| !n.title.contains("Jeremy")));
    }

    #[test]
    fn a_heading_that_wraps_onto_two_lines_is_one_section() {
        let mut lines = ieee_paper();
        // Replace "B. Machine ..." by a wrapped version.
        lines.retain(|l| !l.text.starts_with("B. Machine"));
        lines.push(line(1, 600.0, "B. Qualitative Study Evaluation of LLM Security Analysis", 10.0, false, true));
        lines.push(line(1, 589.0, "(Case Study: https://global.jd.com/)", 10.0, false, true));
        lines.sort_by(|a, b| a.page.cmp(&b.page).then(b.top.total_cmp(&a.top)));
        let nodes = detect_headings(&lines, 2);
        assert!(
            nodes.iter().any(|n| n.title
                == "B. Qualitative Study Evaluation of LLM Security Analysis (Case Study: https://global.jd.com/)"),
            "{:?}",
            titles(&nodes)
        );
    }

    #[test]
    fn numbered_decimal_headings_nest_by_the_dots() {
        let mut lines = filler(0, 5, 700.0);
        lines.push(line(0, 600.0, "1 Introduction", 14.0, true, false));
        lines.extend(filler(0, 3, 580.0));
        lines.push(line(0, 520.0, "1.1 Motivation", 12.0, true, false));
        lines.extend(filler(0, 3, 500.0));
        lines.push(line(0, 440.0, "1.1.1 Prior work", 11.0, true, false));
        lines.push(line(0, 400.0, "2 Methods", 14.0, true, false));
        let nodes = detect_headings(&lines, 1);
        assert_eq!(
            titles(&nodes),
            vec![("1 Introduction", 0), ("1.1 Motivation", 1), ("1.1.1 Prior work", 2), ("2 Methods", 0)]
        );
    }

    #[test]
    fn unnumbered_reports_are_split_by_font_size() {
        let mut lines = vec![line(0, 740.0, "Quarterly Business Report", 28.0, true, false)];
        lines.extend(filler(0, 4, 700.0));
        lines.push(line(0, 600.0, "Executive Summary", 18.0, true, false));
        lines.extend(filler(0, 4, 580.0));
        lines.push(line(0, 500.0, "Revenue", 14.0, true, false));
        lines.extend(filler(0, 4, 480.0));
        lines.push(line(1, 700.0, "Costs", 18.0, true, false));
        lines.extend(filler(1, 4, 680.0));
        lines.push(line(1, 600.0, "Staffing", 14.0, true, false));
        let nodes = detect_headings(&lines, 2);
        assert_eq!(
            titles(&nodes),
            vec![("Executive Summary", 0), ("Revenue", 1), ("Costs", 0), ("Staffing", 1)]
        );
    }

    #[test]
    fn running_headers_and_footers_are_ignored() {
        let mut lines = Vec::new();
        for page in 0..6 {
            lines.push(line(page, 780.0, "Journal of Applied Testing 2026", 12.0, true, false));
            lines.extend(filler(page, 3, 700.0));
        }
        lines.push(line(1, 600.0, "I. INTRODUCTION", 8.0, false, false));
        lines.push(line(3, 600.0, "II. METHODS", 8.0, false, false));
        let nodes = detect_headings(&lines, 6);
        assert_eq!(titles(&nodes), vec![("I. INTRODUCTION", 0), ("II. METHODS", 0)]);
    }

    #[test]
    fn body_text_list_items_and_captions_are_not_headings() {
        let mut lines = filler(0, 6, 700.0);
        lines.push(line(0, 600.0, "1. install the package first", 10.0, false, false));
        lines.push(line(0, 580.0, "2. Install the package", 10.0, false, false)); // plain, no emphasis
        lines.push(line(0, 560.0, "Fig. 3. Accuracy of the models", 10.0, true, false));
        lines.push(line(0, 540.0, "TABLE I", 9.0, false, false));
        lines.push(line(0, 520.0, "[4] A. Author, A Study of Things, 2021.", 8.0, false, false));
        lines.push(line(0, 500.0, "5", 10.0, false, false));
        assert!(detect_headings(&lines, 1).is_empty());
    }

    #[test]
    fn a_plain_word_inside_a_table_is_not_a_heading() {
        let mut lines = ieee_paper();
        // "Summary" as a table column title: bold italic but smaller than the body.
        lines.push(line(1, 450.0, "Summary", 7.6, true, true));
        // And as plain body text.
        lines.push(line(1, 430.0, "Summary", 10.0, false, false));
        lines.sort_by(|a, b| a.page.cmp(&b.page).then(b.top.total_cmp(&a.top)));
        let nodes = detect_headings(&lines, 2);
        assert!(nodes.iter().all(|n| n.title != "Summary"), "{:?}", titles(&nodes));
    }

    #[test]
    fn a_wrapped_capitals_line_inside_a_reference_is_not_a_heading() {
        let mut lines = ieee_paper();
        // The reference title wraps: its second line is in capitals and the
        // line above runs on to it.
        let mut above = line(
            1,
            290.0,
            "[6] O. K. Sahingoz, S. Baykal, and D. Bulut, \u{201c}PHISHING",
            8.0,
            false,
            false,
        );
        above.right = above.left + 250.0; // a full line
        let below = line(1, 280.0, "DETECTION FROM URLS BY USING NEURAL", 8.0, false, false);
        lines.push(above);
        lines.push(below);
        lines.sort_by(|a, b| a.page.cmp(&b.page).then(b.top.total_cmp(&a.top)));
        let nodes = detect_headings(&lines, 2);
        assert!(
            nodes.iter().all(|n| !n.title.starts_with("DETECTION")),
            "{:?}",
            titles(&nodes)
        );
        // The real capitals heading, after a finished paragraph, is still found.
        assert!(nodes.iter().any(|n| n.title == "AUTHOR CONTRIBUTORSHIP STATEMENT"));
    }

    #[test]
    fn a_capitals_heading_after_a_short_last_line_is_found() {
        let mut lines = filler(0, 5, 700.0);
        let mut last = line(0, 640.0, "and that is all we found here", 10.0, false, false);
        last.right = last.left + 60.0; // clearly shorter than a full line, no full stop
        lines.push(last);
        lines.push(line(0, 620.0, "RELATED TECHNOLOGY OVERVIEW", 10.0, false, false));
        lines.push(line(0, 600.0, "I. INTRODUCTION", 8.0, false, false));
        lines.push(line(0, 500.0, "II. METHODS", 8.0, false, false));
        let nodes = detect_headings(&lines, 1);
        assert!(nodes.iter().any(|n| n.title == "RELATED TECHNOLOGY OVERVIEW"), "{:?}", titles(&nodes));
    }

    #[test]
    fn a_document_with_a_single_heading_has_no_outline() {
        let mut lines = filler(0, 5, 700.0);
        lines.push(line(0, 600.0, "REFERENCES", 10.0, true, false));
        assert!(detect_headings(&lines, 1).is_empty());
    }

    #[test]
    fn a_document_without_headings_has_no_outline() {
        assert!(detect_headings(&filler(0, 20, 700.0), 1).is_empty());
        assert!(detect_headings(&[], 0).is_empty());
    }

    #[test]
    fn levels_never_skip_a_step() {
        let mut lines = filler(0, 5, 700.0);
        lines.push(line(0, 600.0, "1.1.1 Deep first", 11.0, true, false));
        lines.push(line(0, 570.0, "2 Next", 14.0, true, false));
        lines.push(line(0, 540.0, "2.1.1 Deep again", 11.0, true, false));
        let nodes = detect_headings(&lines, 1);
        let depths: Vec<usize> = nodes.iter().map(|n| n.depth).collect();
        assert_eq!(depths, vec![0, 0, 1]);
    }

    #[test]
    fn recognises_numbering_markers() {
        assert_eq!(roman_rest("II. RESEARCH METHODS"), Some("RESEARCH METHODS"));
        assert_eq!(roman_rest("IV. CONCLUSION"), Some("CONCLUSION"));
        assert_eq!(roman_rest("C. Dataset"), None);
        assert_eq!(roman_rest("II.NOSPACE"), None);
        assert_eq!(letter_rest("A. Dataset"), Some("Dataset"));
        assert_eq!(letter_rest("a. dataset"), None);
        assert_eq!(letter_rest("AB. Dataset"), None);
        assert_eq!(decimal_rest("3 Results"), Some((1, "Results")));
        assert_eq!(decimal_rest("3.2 Results"), Some((2, "Results")));
        assert_eq!(decimal_rest("3.2.1. Results"), Some((3, "Results")));
        assert_eq!(decimal_rest("2022 Annual report"), None);
        assert_eq!(decimal_rest("3 results are in"), None);
        assert_eq!(decimal_rest("3.Results"), None);
    }

    #[test]
    fn caps_ratio_needs_enough_letters() {
        assert_eq!(caps_ratio("A"), 0.0);
        assert_eq!(caps_ratio("5G"), 0.0);
        assert_eq!(caps_ratio("REFERENCES"), 1.0);
        assert!(caps_ratio("Mostly lower") < 0.3);
    }

    #[test]
    fn font_names_tell_italic_and_bold() {
        assert!(name_says_italic("TimesNewRomanPS-ItalicMT"));
        assert!(name_says_italic("Arial,Italic"));
        assert!(!name_says_italic("TimesNewRomanPSMT"));
        assert!(name_says_bold("Arial-BoldMT"));
        assert!(name_says_bold("Calibri-Semibold"));
        assert!(!name_says_bold("Calibri"));
    }
}
