//! The facts behind the "Document properties" dialog: reading them from the
//! file and the PDF's metadata, and formatting them for display.

use super::local_time;
use super::worker::PageSize;
use pdfium_render::prelude::*;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// How much of the start of the file is inspected for the version and the
/// linearization marker. Both appear at the very beginning.
const HEAD_BYTES: usize = 2048;

/// The document information dictionary. Dates are kept as the raw PDF strings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    /// The application that created the original document.
    pub creator: Option<String>,
    /// The program that produced the PDF.
    pub producer: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
}

/// What the file itself says: size, PDF version and whether it is linearized
/// ("fast web view").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileFacts {
    pub size_bytes: u64,
    pub pdf_version: Option<String>,
    pub linearized: bool,
}

pub fn read_metadata(document: &PdfDocument) -> DocumentMetadata {
    let metadata = document.metadata();
    let get = |tag: PdfDocumentMetadataTagType| {
        metadata
            .get(tag)
            .map(|t| t.value().trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    DocumentMetadata {
        title: get(PdfDocumentMetadataTagType::Title),
        author: get(PdfDocumentMetadataTagType::Author),
        subject: get(PdfDocumentMetadataTagType::Subject),
        keywords: get(PdfDocumentMetadataTagType::Keywords),
        creator: get(PdfDocumentMetadataTagType::Creator),
        producer: get(PdfDocumentMetadataTagType::Producer),
        created: get(PdfDocumentMetadataTagType::CreationDate),
        modified: get(PdfDocumentMetadataTagType::ModificationDate),
    }
}

pub fn read_file_facts(path: &Path) -> FileFacts {
    let size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut head = vec![0u8; HEAD_BYTES];
    let read = File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    head.truncate(read);
    FileFacts {
        size_bytes,
        pdf_version: pdf_version_from_header(&head),
        linearized: is_linearized(&head),
    }
}

/// The version in the `%PDF-1.7` header line, if there is one.
pub fn pdf_version_from_header(head: &[u8]) -> Option<String> {
    let marker = b"%PDF-";
    let start = head
        .windows(marker.len())
        .position(|w| w == marker)?
        + marker.len();
    let version: String = head[start..]
        .iter()
        .take_while(|b| b.is_ascii_digit() || **b == b'.')
        .map(|&b| b as char)
        .collect();
    let valid = version.len() >= 3
        && version.chars().next().is_some_and(|c| c.is_ascii_digit())
        && version.contains('.')
        && !version.starts_with('.')
        && !version.ends_with('.');
    valid.then_some(version)
}

/// True when the linearization dictionary marks the file as "fast web view".
pub fn is_linearized(head: &[u8]) -> bool {
    head.windows(b"/Linearized".len())
        .any(|w| w == b"/Linearized")
}

/// A date and time as written in the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfDate {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// Minutes east of UTC (`+07'00'` is 420, `Z` is 0). `None` when the PDF
    /// gives no time zone.
    pub offset_minutes: Option<i32>,
}

/// Days since 1970-01-01 for a calendar date (proleptic Gregorian).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date for a number of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

impl PdfDate {
    /// Minutes since 1970-01-01 00:00, treating the fields as written.
    pub fn minutes_since_epoch(&self) -> i64 {
        days_from_civil(i64::from(self.year), self.month, self.day) * 1_440
            + i64::from(self.hour) * 60
            + i64::from(self.minute)
    }

    /// The same wall-clock time moved by `minutes` (which may be negative).
    /// The result carries no time zone.
    pub fn shifted(&self, minutes: i64) -> PdfDate {
        let total = self.minutes_since_epoch() + minutes;
        let days = total.div_euclid(1_440);
        let minute_of_day = total.rem_euclid(1_440);
        let (year, month, day) = civil_from_days(days);
        PdfDate {
            year: year.max(0) as u32,
            month,
            day,
            hour: (minute_of_day / 60) as u32,
            minute: (minute_of_day % 60) as u32,
            second: self.second,
            offset_minutes: None,
        }
    }

    /// The moment in UTC, when the date carries a time zone.
    pub fn to_utc(&self) -> Option<PdfDate> {
        self.offset_minutes
            .map(|offset| self.shifted(-i64::from(offset)))
    }
}

/// `+07'00'`, `-0530`, `Z` and similar, as found after the seconds.
fn parse_offset(rest: &str) -> Option<i32> {
    let mut chars = rest.chars();
    let sign = match chars.next()? {
        'Z' | 'z' => return Some(0),
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let digits: String = chars.filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 2 {
        return None;
    }
    let hours: i32 = digits[0..2].parse().ok()?;
    let minutes: i32 = if digits.len() >= 4 { digits[2..4].parse().ok()? } else { 0 };
    (hours <= 23 && minutes <= 59).then_some(sign * (hours * 60 + minutes))
}

/// Parses `D:YYYYMMDDHHmmSS` with everything after the year optional, and an
/// optional time-zone suffix.
pub fn parse_pdf_date(text: &str) -> Option<PdfDate> {
    let body = text.trim().strip_prefix("D:").unwrap_or(text.trim());
    let digits: String = body.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() < 4 || digits.len() % 2 != 0 {
        return None;
    }
    let field = |from: usize, len: usize, default: u32| -> Option<u32> {
        if digits.len() >= from + len {
            digits[from..from + len].parse().ok()
        } else {
            Some(default)
        }
    };
    let date = PdfDate {
        year: field(0, 4, 0)?,
        month: field(4, 2, 1)?,
        day: field(6, 2, 1)?,
        hour: field(8, 2, 0)?,
        minute: field(10, 2, 0)?,
        second: field(12, 2, 0)?,
        offset_minutes: parse_offset(&body[digits.len()..]),
    };
    let valid = (1..=12).contains(&date.month)
        && (1..=31).contains(&date.day)
        && date.hour < 24
        && date.minute < 60
        && date.second < 61;
    valid.then_some(date)
}

/// `9/10/2026, 6:56:04 PM`.
pub fn format_date(date: PdfDate) -> String {
    let (hour12, suffix) = match date.hour {
        0 => (12, "AM"),
        1..=11 => (date.hour, "AM"),
        12 => (12, "PM"),
        h => (h - 12, "PM"),
    };
    format!(
        "{}/{}/{}, {}:{:02}:{:02} {}",
        date.month, date.day, date.year, hour12, date.minute, date.second, suffix
    )
}

/// A PDF date string as text for the user, in local time when the PDF gives
/// a time zone (as browsers do). Dates without a zone are shown as written, and
/// unparsable values as they are.
pub fn display_date(raw: &str) -> String {
    let Some(date) = parse_pdf_date(raw) else {
        return raw.trim().to_owned();
    };
    let shown = date
        .to_utc()
        .and_then(local_time::utc_to_local)
        .unwrap_or(date);
    format_date(shown)
}

pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.2} MB", b / (KB * KB))
    } else {
        format!("{:.2} GB", b / (KB * KB * KB))
    }
}

/// `20 × 11.3 in (landscape)`, from a page size in points.
pub fn format_page_size(page: &PageSize) -> String {
    fn inches(points: f32) -> String {
        // Round halves up, like browsers; `{:.1}` would round them to even.
        let tenths = (points / 72.0 * 10.0).round() / 10.0;
        let text = format!("{tenths:.1}");
        text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
    }
    let orientation = if page.width_pt > page.height_pt {
        "landscape"
    } else {
        "portrait"
    };
    let detail = match paper_name(page) {
        Some(name) => format!("{name}, {orientation}"),
        None => orientation.to_owned(),
    };
    format!(
        "{} \u{d7} {} in ({detail})",
        inches(page.width_pt),
        inches(page.height_pt)
    )
}

/// The name of a standard paper size that `page` matches, in either orientation.
fn paper_name(page: &PageSize) -> Option<&'static str> {
    // (name, short side, long side) in points.
    const PAPERS: [(&str, f32, f32); 8] = [
        ("A3", 841.9, 1190.6),
        ("A4", 595.3, 841.9),
        ("A5", 419.5, 595.3),
        ("A6", 297.6, 419.5),
        ("B5", 498.9, 708.7),
        ("Letter", 612.0, 792.0),
        ("Legal", 612.0, 1008.0),
        ("Tabloid", 792.0, 1224.0),
    ];
    const TOLERANCE: f32 = 3.0;
    let (short, long) = if page.width_pt <= page.height_pt {
        (page.width_pt, page.height_pt)
    } else {
        (page.height_pt, page.width_pt)
    };
    PAPERS
        .iter()
        .find(|(_, s, l)| (short - s).abs() <= TOLERANCE && (long - l).abs() <= TOLERANCE)
        .map(|(name, _, _)| *name)
}

/// Label and value pairs, in groups that the dialog separates with a line.
pub type PropertyGroups = Vec<Vec<(String, String)>>;

pub fn build_rows(
    file_name: &str,
    facts: &FileFacts,
    metadata: &DocumentMetadata,
    pages: &[PageSize],
) -> PropertyGroups {
    let text = |value: &Option<String>| value.clone().unwrap_or_else(|| "-".to_owned());
    let date = |value: &Option<String>| {
        value
            .as_deref()
            .map_or_else(|| "-".to_owned(), display_date)
    };
    let row = |label: &str, value: String| (label.to_owned(), value);

    vec![
        vec![
            row("File name", file_name.to_owned()),
            row("File size", format_file_size(facts.size_bytes)),
        ],
        vec![
            row("Title", text(&metadata.title)),
            row("Author", text(&metadata.author)),
            row("Subject", text(&metadata.subject)),
            row("Keywords", text(&metadata.keywords)),
            row("Created", date(&metadata.created)),
            row("Modified", date(&metadata.modified)),
            row("Application", text(&metadata.creator)),
        ],
        vec![
            row("PDF producer", text(&metadata.producer)),
            row("PDF version", text(&facts.pdf_version)),
            row("Page count", pages.len().to_string()),
            row(
                "Page size",
                pages.first().map_or_else(|| "-".to_owned(), format_page_size),
            ),
        ],
        vec![row(
            "Fast web view",
            if facts.linearized { "Yes" } else { "No" }.to_owned(),
        )],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: f32, h: f32) -> PageSize {
        PageSize {
            width_pt: w,
            height_pt: h,
        }
    }

    #[test]
    fn reads_the_version_from_the_header() {
        assert_eq!(pdf_version_from_header(b"%PDF-1.7\n%\xe2\xe3"), Some("1.7".into()));
        assert_eq!(pdf_version_from_header(b"%PDF-2.0\r\n"), Some("2.0".into()));
        // Some files have junk before the header.
        assert_eq!(pdf_version_from_header(b"\xef\xbb\xbf%PDF-1.4 x"), Some("1.4".into()));
    }

    #[test]
    fn rejects_files_without_a_valid_header() {
        assert_eq!(pdf_version_from_header(b"hello"), None);
        assert_eq!(pdf_version_from_header(b"%PDF-"), None);
        assert_eq!(pdf_version_from_header(b"%PDF-x.y"), None);
        assert_eq!(pdf_version_from_header(b"%PDF-1."), None);
        assert_eq!(pdf_version_from_header(b""), None);
    }

    #[test]
    fn detects_the_linearization_marker() {
        assert!(is_linearized(b"%PDF-1.4\n1 0 obj\n<< /Linearized 1 /L 1234 >>"));
        assert!(!is_linearized(b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>"));
        assert!(!is_linearized(b""));
    }

    #[test]
    fn parses_full_and_partial_pdf_dates() {
        let full = parse_pdf_date("D:20260910185604+07'00'").unwrap();
        assert_eq!(
            full,
            PdfDate {
                year: 2026,
                month: 9,
                day: 10,
                hour: 18,
                minute: 56,
                second: 4,
                offset_minutes: Some(420),
            }
        );
        let utc = parse_pdf_date("D:20260911090000Z").unwrap();
        assert_eq!((utc.hour, utc.minute), (9, 0));
        let date_only = parse_pdf_date("D:20240131").unwrap();
        assert_eq!((date_only.year, date_only.month, date_only.day, date_only.hour), (2024, 1, 31, 0));
        let year_only = parse_pdf_date("D:2020").unwrap();
        assert_eq!((year_only.month, year_only.day), (1, 1));
        assert!(parse_pdf_date("20260910185604").is_some()); // the "D:" prefix is optional
    }

    #[test]
    fn reads_the_time_zone_suffix_in_every_common_spelling() {
        let offset = |text: &str| parse_pdf_date(text).unwrap().offset_minutes;
        assert_eq!(offset("D:20260903063548Z"), Some(0));
        assert_eq!(offset("D:20260903063548+07'00'"), Some(420));
        assert_eq!(offset("D:20260903063548-08'00'"), Some(-480));
        assert_eq!(offset("D:20260903063548+0530"), Some(330));
        assert_eq!(offset("D:20260903063548+07"), Some(420));
        assert_eq!(offset("D:20260903063548"), None);
        assert_eq!(offset("D:20260903063548+25'00'"), None);
        assert_eq!(offset("D:20260903063548+7"), None);
    }

    #[test]
    fn converts_to_utc_across_day_month_and_year_boundaries() {
        let utc = |text: &str| {
            let d = parse_pdf_date(text).unwrap().to_utc().unwrap();
            (d.year, d.month, d.day, d.hour, d.minute, d.second)
        };
        assert_eq!(utc("D:20260903063548Z"), (2026, 9, 3, 6, 35, 48));
        assert_eq!(utc("D:20260910185604+07'00'"), (2026, 9, 10, 11, 56, 4));
        assert_eq!(utc("D:20260101010000+07'00'"), (2025, 12, 31, 18, 0, 0));
        assert_eq!(utc("D:20260101230000-05'00'"), (2026, 1, 2, 4, 0, 0));
        assert_eq!(utc("D:20240228230000-02'00'"), (2024, 2, 29, 1, 0, 0)); // leap day
        assert_eq!(utc("D:20260903063548+0530"), (2026, 9, 3, 1, 5, 48));
    }

    #[test]
    fn a_date_without_a_zone_has_no_utc_form() {
        assert_eq!(parse_pdf_date("D:20260910185604").unwrap().to_utc(), None);
    }

    #[test]
    fn calendar_arithmetic_matches_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 9, 10), 20_706);
        for days in [-1, 0, 59, 60, 11_016, 11_017, 20_706, 47_482] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days, "{y}-{m}-{d}");
        }
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn dates_with_a_zone_show_the_same_instant_in_local_time() {
        // Whatever this computer's zone is, 06:35 UTC and 13:35 at +07:00
        // are the same moment, so they must be shown identically.
        assert_eq!(
            display_date("D:20260903063548Z"),
            display_date("D:20260903133548+07'00'")
        );
        // A date without a zone is shown exactly as written.
        assert_eq!(display_date("D:20260903063548"), "9/3/2026, 6:35:48 AM");
    }

    #[test]
    fn rejects_malformed_dates() {
        for bad in ["", "D:", "D:20", "D:2026091", "D:20261310", "D:20260932", "D:20260910250000", "garbage"] {
            assert_eq!(parse_pdf_date(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn formats_dates_like_a_browser() {
        let d = |h| PdfDate {
            year: 2026,
            month: 9,
            day: 10,
            hour: h,
            minute: 56,
            second: 4,
            offset_minutes: None,
        };
        assert_eq!(format_date(d(18)), "9/10/2026, 6:56:04 PM");
        assert_eq!(format_date(d(0)), "9/10/2026, 12:56:04 AM");
        assert_eq!(format_date(d(12)), "9/10/2026, 12:56:04 PM");
        assert_eq!(format_date(d(9)), "9/10/2026, 9:56:04 AM");
    }

    #[test]
    fn unparsable_dates_are_shown_as_they_are() {
        assert_eq!(display_date("D:20260910185604"), "9/10/2026, 6:56:04 PM");
        assert_eq!(display_date("  yesterday "), "yesterday");
    }

    #[test]
    fn formats_file_sizes() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(1023), "1023 B");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(2_852_127), "2.72 MB");
        assert_eq!(format_file_size(5 * 1024 * 1024 * 1024), "5.00 GB");
    }

    #[test]
    fn formats_page_sizes_in_inches_with_orientation() {
        // 1440 x 810 pt is 20 x 11.25 in.
        assert_eq!(format_page_size(&page(1440.0, 810.0)), "20 \u{d7} 11.3 in (landscape)");
        assert_eq!(format_page_size(&page(100.0, 100.0)), "1.4 \u{d7} 1.4 in (portrait)");
    }

    #[test]
    fn names_standard_paper_sizes_like_chrome() {
        assert_eq!(format_page_size(&page(595.0, 842.0)), "8.3 \u{d7} 11.7 in (A4, portrait)");
        assert_eq!(format_page_size(&page(841.9, 595.3)), "11.7 \u{d7} 8.3 in (A4, landscape)");
        assert_eq!(format_page_size(&page(612.0, 792.0)), "8.5 \u{d7} 11 in (Letter, portrait)");
        assert_eq!(format_page_size(&page(612.0, 1008.0)), "8.5 \u{d7} 14 in (Legal, portrait)");
        assert_eq!(format_page_size(&page(842.0, 1191.0)), "11.7 \u{d7} 16.5 in (A3, portrait)");
    }

    #[test]
    fn sizes_that_are_not_standard_have_no_paper_name() {
        // 20 x 11.25 in slides, and a page a little off A4.
        assert_eq!(format_page_size(&page(1440.0, 810.0)), "20 \u{d7} 11.3 in (landscape)");
        assert_eq!(format_page_size(&page(600.0, 842.0)), "8.3 \u{d7} 11.7 in (portrait)");
    }

    #[test]
    fn builds_the_dialog_rows_in_the_chrome_order() {
        let facts = FileFacts {
            size_bytes: 2_852_127,
            pdf_version: Some("1.7".into()),
            linearized: false,
        };
        let metadata = DocumentMetadata {
            title: Some("Report".into()),
            author: Some("Jane".into()),
            created: Some("D:20260910185604".into()),
            ..DocumentMetadata::default()
        };
        let groups = build_rows("a.pdf", &facts, &metadata, &[page(1440.0, 810.0); 29]);

        let labels: Vec<Vec<&str>> = groups
            .iter()
            .map(|g| g.iter().map(|(l, _)| l.as_str()).collect())
            .collect();
        assert_eq!(
            labels,
            vec![
                vec!["File name", "File size"],
                vec!["Title", "Author", "Subject", "Keywords", "Created", "Modified", "Application"],
                vec!["PDF producer", "PDF version", "Page count", "Page size"],
                vec!["Fast web view"],
            ]
        );
        let value = |g: usize, label: &str| {
            groups[g].iter().find(|(l, _)| l == label).unwrap().1.clone()
        };
        assert_eq!(value(0, "File size"), "2.72 MB");
        assert_eq!(value(1, "Title"), "Report");
        assert_eq!(value(1, "Subject"), "-"); // missing values show a dash
        assert_eq!(value(1, "Created"), "9/10/2026, 6:56:04 PM");
        assert_eq!(value(2, "Page count"), "29");
        assert_eq!(value(2, "PDF version"), "1.7");
        assert_eq!(value(3, "Fast web view"), "No");
    }

    #[test]
    fn a_document_without_pages_shows_a_dash_for_the_page_size() {
        let groups = build_rows("a.pdf", &FileFacts::default(), &DocumentMetadata::default(), &[]);
        let size = groups[2].iter().find(|(l, _)| l == "Page size").unwrap();
        assert_eq!(size.1, "-");
    }
}
