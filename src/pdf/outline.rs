//! The document's sections: the bookmark tree stored inside the PDF.
//!
//! The tree is kept as a flat, depth-first list so it is cheap to copy between
//! threads and simple to walk. Everything except `read` is pure.

use pdfium_render::prelude::*;

/// Safety limits against huge or cyclic outlines.
const MAX_NODES: usize = 5_000;
const MAX_DEPTH: usize = 12;

#[derive(Debug, Clone, PartialEq)]
pub struct OutlineNode {
    pub title: String,
    /// 0 for top-level sections.
    pub depth: usize,
    /// Target page (zero-based). `None` for entries that do not point into
    /// this document, such as headings that only group other sections.
    pub page: Option<usize>,
    /// Target position on the page, in points measured from the page bottom.
    pub y_pt: Option<f32>,
}

/// True when the node after `index` is nested under it.
pub fn has_children(nodes: &[OutlineNode], index: usize) -> bool {
    nodes
        .get(index + 1)
        .is_some_and(|next| next.depth > nodes[index].depth)
}

/// Indices of the rows to show: every node whose ancestors are all expanded.
pub fn visible_rows(nodes: &[OutlineNode], expanded: &[bool]) -> Vec<usize> {
    let mut rows = Vec::new();
    // While set, nodes deeper than this belong to a collapsed section.
    let mut hidden_below: Option<usize> = None;
    for (index, node) in nodes.iter().enumerate() {
        if let Some(depth) = hidden_below {
            if node.depth > depth {
                continue;
            }
            hidden_below = None;
        }
        rows.push(index);
        let is_expanded = expanded.get(index).copied().unwrap_or(false);
        if has_children(nodes, index) && !is_expanded {
            hidden_below = Some(node.depth);
        }
    }
    rows
}

/// The section being read on `page`: of the sections that start on or before
/// that page, the last one on the latest page.
pub fn current_section(nodes: &[OutlineNode], page: usize) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None; // (page, index)
    for (index, node) in nodes.iter().enumerate() {
        if let Some(start) = node.page {
            if start <= page && best.is_none_or(|(best_page, _)| start >= best_page) {
                best = Some((start, index));
            }
        }
    }
    best.map(|(_, index)| index)
}

/// Indices of the sections that contain `index`, outermost first.
pub fn ancestors(nodes: &[OutlineNode], index: usize) -> Vec<usize> {
    let mut result = Vec::new();
    let mut depth = nodes.get(index).map_or(0, |n| n.depth);
    for i in (0..index).rev() {
        if depth == 0 {
            break;
        }
        if nodes[i].depth < depth {
            depth = nodes[i].depth;
            result.push(i);
        }
    }
    result.reverse();
    result
}

/// Reads the outline from an open document. Empty when the PDF has none.
pub fn read(document: &PdfDocument) -> Vec<OutlineNode> {
    let mut nodes = Vec::new();
    walk(document.bookmarks().root(), 0, &mut nodes);
    nodes
}

fn walk(first: Option<PdfBookmark>, depth: usize, out: &mut Vec<OutlineNode>) {
    let mut current = first;
    while let Some(bookmark) = current {
        if out.len() >= MAX_NODES {
            return;
        }
        let (page, y_pt) = destination_of(&bookmark);
        let title = bookmark.title().unwrap_or_default();
        let title = title.trim();
        out.push(OutlineNode {
            title: if title.is_empty() {
                "Untitled".to_owned()
            } else {
                title.to_owned()
            },
            depth,
            page,
            y_pt,
        });
        if depth < MAX_DEPTH {
            walk(bookmark.first_child(), depth + 1, out);
        }
        current = bookmark.next_sibling();
    }
}

fn destination_of(bookmark: &PdfBookmark) -> (Option<usize>, Option<f32>) {
    let Some(destination) = bookmark.destination() else {
        return (None, None);
    };
    let Ok(page) = destination.page_index() else {
        return (None, None);
    };
    let y_pt = match destination.view_settings() {
        Ok(PdfDestinationViewSettings::SpecificCoordinatesAndZoom(_, Some(y), _)) => Some(y.value),
        Ok(PdfDestinationViewSettings::FitPageHorizontallyToWindow(Some(y))) => Some(y.value),
        _ => None,
    };
    (Some(page as usize), y_pt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(title: &str, depth: usize, page: Option<usize>) -> OutlineNode {
        OutlineNode {
            title: title.to_owned(),
            depth,
            page,
            y_pt: None,
        }
    }

    /// 0 Intro (p0)
    /// 1   Background (p0)
    /// 2   Scope (p1)
    /// 3 Methods (p2)
    /// 4 Results (p3)
    /// 5   Tables (p3)
    /// 6     Table 1 (p4)
    fn sample() -> Vec<OutlineNode> {
        vec![
            node("Intro", 0, Some(0)),
            node("Background", 1, Some(0)),
            node("Scope", 1, Some(1)),
            node("Methods", 0, Some(2)),
            node("Results", 0, Some(3)),
            node("Tables", 1, Some(3)),
            node("Table 1", 2, Some(4)),
        ]
    }

    #[test]
    fn knows_which_nodes_have_children() {
        let n = sample();
        let flags: Vec<bool> = (0..n.len()).map(|i| has_children(&n, i)).collect();
        assert_eq!(flags, vec![true, false, false, false, true, true, false]);
    }

    #[test]
    fn collapsed_sections_hide_their_descendants() {
        let n = sample();
        assert_eq!(visible_rows(&n, &[false; 7]), vec![0, 3, 4]);
    }

    #[test]
    fn expanding_a_section_shows_its_children_only_one_level_down() {
        let n = sample();
        let mut expanded = [false; 7];
        expanded[4] = true; // Results
        assert_eq!(visible_rows(&n, &expanded), vec![0, 3, 4, 5]);
        expanded[5] = true; // Tables
        assert_eq!(visible_rows(&n, &expanded), vec![0, 3, 4, 5, 6]);
    }

    #[test]
    fn an_expanded_child_stays_hidden_under_a_collapsed_parent() {
        let n = sample();
        let mut expanded = [false; 7];
        expanded[5] = true; // Tables is open but Results is closed
        assert_eq!(visible_rows(&n, &expanded), vec![0, 3, 4]);
    }

    #[test]
    fn everything_expanded_shows_every_row() {
        let n = sample();
        assert_eq!(visible_rows(&n, &[true; 7]), (0..7).collect::<Vec<_>>());
    }

    #[test]
    fn current_section_is_the_last_one_started_on_or_before_the_page() {
        let n = sample();
        assert_eq!(current_section(&n, 0), Some(1)); // Background, later than Intro on p0
        assert_eq!(current_section(&n, 1), Some(2));
        assert_eq!(current_section(&n, 2), Some(3));
        assert_eq!(current_section(&n, 3), Some(5)); // Tables, later than Results on p3
        assert_eq!(current_section(&n, 99), Some(6));
    }

    #[test]
    fn no_current_section_before_the_first_one_or_without_pages() {
        let n = vec![node("Late", 0, Some(5))];
        assert_eq!(current_section(&n, 2), None);
        assert_eq!(current_section(&[], 0), None);
        assert_eq!(current_section(&[node("Group", 0, None)], 3), None);
    }

    #[test]
    fn ancestors_lists_the_enclosing_sections_outermost_first() {
        let n = sample();
        assert_eq!(ancestors(&n, 6), vec![4, 5]);
        assert_eq!(ancestors(&n, 5), vec![4]);
        assert_eq!(ancestors(&n, 4), Vec::<usize>::new());
        assert_eq!(ancestors(&n, 2), vec![0]);
    }
}
