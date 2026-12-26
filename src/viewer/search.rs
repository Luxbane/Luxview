//! State of a text search in the viewer: the matches found so far, which one
//! is current, and where to draw their highlights. No UI types.

use crate::pdf::image_ops::Rotation;
use crate::pdf::worker::{PageRect, PageSize, SearchEvent};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub page: usize,
    /// One rectangle per line the match covers.
    pub rects: Vec<PageRect>,
}

#[derive(Debug, Default)]
pub struct SearchState {
    id: u64,
    query: String,
    matches: Vec<Match>,
    /// Indices into `matches` for each page that has any.
    page_ranges: HashMap<usize, Range<usize>>,
    done: bool,
    current: Option<usize>,
    /// The page the user was reading when the search started.
    start_page: usize,
    /// Set when the viewer should scroll to the current match.
    jump: bool,
}

impl SearchState {
    /// Starts tracking a new search, forgetting the previous results.
    pub fn begin(&mut self, id: u64, query: &str, start_page: usize) {
        *self = Self {
            id,
            query: query.to_owned(),
            start_page,
            ..Self::default()
        };
    }

    /// Forgets everything; nothing is highlighted afterwards.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn is_active(&self) -> bool {
        !self.query.is_empty()
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn total(&self) -> usize {
        self.matches.len()
    }

    /// Index of the current match.
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// One-based position of the current match, 0 when there is none.
    pub fn current_number(&self) -> usize {
        self.current.map_or(0, |i| i + 1)
    }

    pub fn get(&self, index: usize) -> Option<&Match> {
        self.matches.get(index)
    }

    /// Matches on `page`, with their index among all matches.
    pub fn matches_on(&self, page: usize) -> impl Iterator<Item = (usize, &Match)> {
        let range = self.page_ranges.get(&page).cloned().unwrap_or(0..0);
        range.map(|i| (i, &self.matches[i]))
    }

    /// Takes in progress from the worker. Events of older searches are ignored.
    pub fn accept(&mut self, event: SearchEvent) {
        match event {
            SearchEvent::Matches {
                search_id,
                page,
                matches,
            } if search_id == self.id => {
                let start = self.matches.len();
                self.matches
                    .extend(matches.into_iter().map(|rects| Match { page, rects }));
                self.page_ranges.insert(page, start..self.matches.len());
                self.pick_first();
            }
            SearchEvent::Done { search_id } if search_id == self.id => {
                self.done = true;
                self.pick_first();
            }
            _ => {}
        }
    }

    /// Chooses the first match at or after the page the user was on. If there
    /// is none, wraps to the very first match once the search has finished.
    fn pick_first(&mut self) {
        if self.current.is_some() {
            return;
        }
        let from_here = self.matches.iter().position(|m| m.page >= self.start_page);
        let chosen = from_here.or(if self.done && !self.matches.is_empty() {
            Some(0)
        } else {
            None
        });
        if chosen.is_some() {
            self.current = chosen;
            self.jump = true;
        }
    }

    /// Moves to the next match, wrapping around. False when there are none.
    pub fn next(&mut self) -> bool {
        self.step(1)
    }

    pub fn previous(&mut self) -> bool {
        self.step(-1)
    }

    fn step(&mut self, delta: isize) -> bool {
        let total = self.matches.len() as isize;
        if total == 0 {
            return false;
        }
        let from = self.current.map_or(if delta > 0 { -1 } else { 0 }, |i| i as isize);
        self.current = Some((from + delta).rem_euclid(total) as usize);
        self.jump = true;
        true
    }

    /// The current match, once, when the viewer still has to scroll to it.
    pub fn take_jump(&mut self) -> Option<usize> {
        if self.jump {
            self.jump = false;
            self.current
        } else {
            None
        }
    }
}

/// Where a match rectangle lands on the displayed page: `[x0, y0, x1, y1]` in
/// screen pixels from the page's top-left corner, for the given view rotation
/// (clockwise) and scale (pixels per point).
pub fn display_rect(rect: PageRect, page: &PageSize, rotation: Rotation, scale: f32) -> [f32; 4] {
    let [left, bottom, right, top] = rect;
    let (width, height) = (page.width_pt, page.height_pt);
    // Unrotated page coordinates with the origin at the top-left, y pointing down.
    let (u0, v0) = (left, height - top);
    let (u1, v1) = (right, height - bottom);
    let map = |u: f32, v: f32| match rotation {
        Rotation::Deg0 => (u, v),
        Rotation::Deg90 => (height - v, u),
        Rotation::Deg180 => (width - u, height - v),
        Rotation::Deg270 => (v, width - u),
    };
    let (ax, ay) = map(u0, v0);
    let (bx, by) = map(u1, v1);
    [
        ax.min(bx) * scale,
        ay.min(by) * scale,
        ax.max(bx) * scale,
        ay.max(by) * scale,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(n: f32) -> PageRect {
        [n, n, n + 10.0, n + 10.0]
    }

    fn found(id: u64, page: usize, count: usize) -> SearchEvent {
        SearchEvent::Matches {
            search_id: id,
            page,
            matches: (0..count).map(|i| vec![rect(i as f32)]).collect(),
        }
    }

    fn started(start_page: usize) -> SearchState {
        let mut s = SearchState::default();
        s.begin(5, "word", start_page);
        s
    }

    #[test]
    fn a_fresh_search_has_no_results() {
        let s = started(0);
        assert!(s.is_active());
        assert_eq!((s.total(), s.current(), s.current_number()), (0, None, 0));
        assert!(!s.is_done());
    }

    #[test]
    fn matches_are_grouped_by_page_in_arrival_order() {
        let mut s = started(0);
        s.accept(found(5, 0, 2));
        s.accept(found(5, 3, 1));
        assert_eq!(s.total(), 3);
        let on_zero: Vec<usize> = s.matches_on(0).map(|(i, _)| i).collect();
        let on_three: Vec<usize> = s.matches_on(3).map(|(i, _)| i).collect();
        assert_eq!((on_zero, on_three), (vec![0, 1], vec![2]));
        assert_eq!(s.matches_on(1).count(), 0);
    }

    #[test]
    fn events_from_an_older_search_are_ignored() {
        let mut s = started(0);
        s.accept(found(4, 0, 3));
        s.accept(SearchEvent::Done { search_id: 4 });
        assert_eq!(s.total(), 0);
        assert!(!s.is_done());
    }

    #[test]
    fn the_first_match_from_the_current_page_on_becomes_current() {
        let mut s = started(2);
        s.accept(found(5, 0, 1)); // before the page the user was on
        assert_eq!(s.current(), None);
        s.accept(found(5, 3, 2));
        assert_eq!(s.current(), Some(1));
        assert_eq!(s.take_jump(), Some(1));
        assert_eq!(s.take_jump(), None); // only once
    }

    #[test]
    fn it_wraps_to_the_first_match_when_none_come_after_the_start_page() {
        let mut s = started(4);
        s.accept(found(5, 0, 1));
        assert_eq!(s.current(), None);
        s.accept(SearchEvent::Done { search_id: 5 });
        assert_eq!(s.current(), Some(0));
        assert!(s.is_done());
    }

    #[test]
    fn a_search_without_results_has_no_current_match() {
        let mut s = started(0);
        s.accept(SearchEvent::Done { search_id: 5 });
        assert_eq!(s.current(), None);
        assert!(!s.next());
        assert!(!s.previous());
    }

    #[test]
    fn next_and_previous_wrap_around() {
        let mut s = started(0);
        s.accept(found(5, 0, 3));
        s.accept(SearchEvent::Done { search_id: 5 });
        assert_eq!(s.current_number(), 1);
        assert!(s.next());
        assert!(s.next());
        assert_eq!(s.current_number(), 3);
        assert!(s.next());
        assert_eq!(s.current_number(), 1); // wrapped
        assert!(s.previous());
        assert_eq!(s.current_number(), 3); // wrapped back
    }

    #[test]
    fn beginning_a_new_search_forgets_the_old_results() {
        let mut s = started(0);
        s.accept(found(5, 0, 2));
        s.begin(6, "other", 1);
        assert_eq!((s.total(), s.current(), s.query()), (0, None, "other"));
        s.clear();
        assert!(!s.is_active());
    }

    fn page() -> PageSize {
        PageSize {
            width_pt: 600.0,
            height_pt: 800.0,
        }
    }

    // left 100, bottom 700, right 200, top 750 on a 600 x 800 page.
    const SAMPLE: PageRect = [100.0, 700.0, 200.0, 750.0];

    #[test]
    fn display_rect_flips_y_and_scales() {
        assert_eq!(
            display_rect(SAMPLE, &page(), Rotation::Deg0, 1.0),
            [100.0, 50.0, 200.0, 100.0]
        );
        assert_eq!(
            display_rect(SAMPLE, &page(), Rotation::Deg0, 2.0),
            [200.0, 100.0, 400.0, 200.0]
        );
    }

    #[test]
    fn display_rect_follows_the_view_rotation() {
        let p = page();
        assert_eq!(display_rect(SAMPLE, &p, Rotation::Deg90, 1.0), [700.0, 100.0, 750.0, 200.0]);
        assert_eq!(display_rect(SAMPLE, &p, Rotation::Deg180, 1.0), [400.0, 700.0, 500.0, 750.0]);
        assert_eq!(display_rect(SAMPLE, &p, Rotation::Deg270, 1.0), [50.0, 400.0, 100.0, 500.0]);
    }
}
