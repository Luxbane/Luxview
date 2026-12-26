//! Parsing of the page-number box in the toolbar.

/// Turns what the user typed into a zero-based page index.
///
/// Numbers outside `1..=page_count` are clamped to the nearest page, as
/// browsers do. Anything that is not a plain number, or an empty document,
/// gives `None` so the caller can restore the previous text.
pub fn parse_page_input(text: &str, page_count: usize) -> Option<usize> {
    if page_count == 0 {
        return None;
    }
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // More digits than fit in a u64 simply means "past the end".
    let number = text.parse::<u64>().unwrap_or(u64::MAX);
    let page = number.clamp(1, page_count as u64);
    Some(page as usize - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_one_based_input_to_a_zero_based_index() {
        assert_eq!(parse_page_input("1", 29), Some(0));
        assert_eq!(parse_page_input("2", 29), Some(1));
        assert_eq!(parse_page_input("29", 29), Some(28));
    }

    #[test]
    fn ignores_surrounding_spaces() {
        assert_eq!(parse_page_input("  7 ", 29), Some(6));
    }

    #[test]
    fn clamps_out_of_range_numbers() {
        assert_eq!(parse_page_input("0", 29), Some(0));
        assert_eq!(parse_page_input("30", 29), Some(28));
        assert_eq!(parse_page_input("99999999999999999999999", 29), Some(28));
    }

    #[test]
    fn rejects_text_that_is_not_a_number() {
        assert_eq!(parse_page_input("", 29), None);
        assert_eq!(parse_page_input("   ", 29), None);
        assert_eq!(parse_page_input("abc", 29), None);
        assert_eq!(parse_page_input("-3", 29), None);
        assert_eq!(parse_page_input("3.5", 29), None);
        assert_eq!(parse_page_input("1e2", 29), None);
    }

    #[test]
    fn an_empty_document_has_no_pages_to_go_to() {
        assert_eq!(parse_page_input("1", 0), None);
    }
}
