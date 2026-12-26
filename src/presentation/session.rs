//! The rules of a presentation: which slide is on screen, the black screen,
//! the end of the show and jumping to a slide by typing its number. These
//! follow the behaviour of the original Lite PDF Presentation app. No UI types.

/// Something the presenter asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Next,
    Previous,
    First,
    Last,
    /// Black screen on or off.
    ToggleBlack,
    /// A digit of the slide number being typed.
    Digit(u8),
    /// Go to the slide whose number was typed.
    JumpToTyped,
    /// Go straight to a slide (zero-based), as when it is picked from the grid.
    GoTo(usize),
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Running,
    /// The presentation is over.
    Finished,
}

/// What the audience sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// A slide (zero-based page).
    Slide(usize),
    Black,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    page_count: usize,
    current: usize,
    /// Black screen switched on by the presenter.
    black: bool,
    /// Advanced past the last slide: a black screen before the show ends.
    past_end: bool,
    /// The slide number typed so far (0 when nothing is typed).
    typed: usize,
}

impl Session {
    /// Starts at `start_page`, clamped to the document.
    ///
    /// # Panics
    /// If the document has no pages: there is nothing to present.
    pub fn new(page_count: usize, start_page: usize) -> Self {
        assert!(page_count > 0, "a presentation needs at least one page");
        Self {
            page_count,
            current: start_page.min(page_count - 1),
            black: false,
            past_end: false,
            typed: 0,
        }
    }

    pub fn current_page(&self) -> usize {
        self.current
    }

    pub fn page_count(&self) -> usize {
        self.page_count
    }

    pub fn is_black(&self) -> bool {
        self.black
    }

    pub fn is_past_end(&self) -> bool {
        self.past_end
    }

    /// The slide number being typed, if any digits were entered.
    pub fn typed_number(&self) -> Option<usize> {
        (self.typed > 0).then_some(self.typed)
    }

    /// What the audience sees now.
    pub fn screen(&self) -> Screen {
        if self.black || self.past_end {
            Screen::Black
        } else {
            Screen::Slide(self.current)
        }
    }

    /// `Slide: 3 / 12`, with `(End)` once past the last slide.
    pub fn status_text(&self) -> String {
        let end = if self.past_end { " (End)" } else { "" };
        format!("Slide: {} / {}{end}", self.current + 1, self.page_count)
    }

    pub fn apply(&mut self, command: Command) -> Outcome {
        match command {
            Command::Digit(digit) => {
                self.typed = (self.typed * 10 + usize::from(digit.min(9))).min(self.page_count);
                return Outcome::Running;
            }
            Command::JumpToTyped => {
                if self.typed > 0 {
                    self.current = self.typed - 1;
                    self.past_end = false;
                    self.black = false;
                }
                self.typed = 0;
                return Outcome::Running;
            }
            _ => self.typed = 0,
        }

        match command {
            Command::Next => {
                if self.past_end {
                    return Outcome::Finished;
                }
                if self.current + 1 < self.page_count {
                    self.current += 1;
                    self.black = false;
                } else {
                    self.past_end = true;
                }
            }
            Command::Previous => {
                if self.past_end {
                    self.past_end = false;
                } else if self.current > 0 {
                    self.current -= 1;
                    self.black = false;
                }
            }
            Command::First => {
                self.current = 0;
                self.past_end = false;
            }
            Command::Last => {
                self.current = self.page_count - 1;
                self.past_end = false;
            }
            Command::ToggleBlack => {
                if !self.past_end {
                    self.black = !self.black;
                }
            }
            Command::GoTo(page) => {
                self.current = page.min(self.page_count - 1);
                self.past_end = false;
                self.black = false;
            }
            Command::Stop => return Outcome::Finished,
            Command::Digit(_) | Command::JumpToTyped => {}
        }
        Outcome::Running
    }
}

/// `01:05:09`.
pub fn format_elapsed(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Where a slide of `content` size lands inside `target`, scaled to fit and
/// centred (black bars on the sides): `[x, y, width, height]`.
pub fn fit_rect(content: (f32, f32), target: (f32, f32)) -> [f32; 4] {
    let (cw, ch) = content;
    let (tw, th) = target;
    if cw <= 0.0 || ch <= 0.0 || tw <= 0.0 || th <= 0.0 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let scale = (tw / cw).min(th / ch);
    let (w, h) = (cw * scale, ch * scale);
    [(tw - w) / 2.0, (th - h) / 2.0, w, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pages: usize, start: usize) -> Session {
        Session::new(pages, start)
    }

    fn apply_all(s: &mut Session, commands: &[Command]) -> Outcome {
        let mut outcome = Outcome::Running;
        for &c in commands {
            outcome = s.apply(c);
        }
        outcome
    }

    #[test]
    fn starts_on_the_requested_page_clamped_to_the_document() {
        assert_eq!(session(10, 3).current_page(), 3);
        assert_eq!(session(10, 99).current_page(), 9);
        assert_eq!(session(10, 0).screen(), Screen::Slide(0));
    }

    #[test]
    #[should_panic(expected = "at least one page")]
    fn an_empty_document_cannot_be_presented() {
        let _ = session(0, 0);
    }

    #[test]
    fn next_and_previous_move_one_slide() {
        let mut s = session(5, 0);
        s.apply(Command::Next);
        s.apply(Command::Next);
        assert_eq!(s.current_page(), 2);
        s.apply(Command::Previous);
        assert_eq!(s.current_page(), 1);
    }

    #[test]
    fn previous_stops_at_the_first_slide() {
        let mut s = session(5, 0);
        assert_eq!(s.apply(Command::Previous), Outcome::Running);
        assert_eq!(s.current_page(), 0);
    }

    #[test]
    fn going_past_the_last_slide_shows_a_black_screen_and_one_more_ends_the_show() {
        let mut s = session(3, 2);
        assert_eq!(s.apply(Command::Next), Outcome::Running);
        assert!(s.is_past_end());
        assert_eq!(s.screen(), Screen::Black);
        assert_eq!(s.current_page(), 2, "still on the last slide underneath");
        assert_eq!(s.apply(Command::Next), Outcome::Finished);
    }

    #[test]
    fn previous_from_the_end_screen_returns_to_the_last_slide() {
        let mut s = session(3, 2);
        s.apply(Command::Next);
        assert_eq!(s.apply(Command::Previous), Outcome::Running);
        assert!(!s.is_past_end());
        assert_eq!(s.screen(), Screen::Slide(2));
    }

    #[test]
    fn a_one_slide_show_ends_after_two_nexts() {
        let mut s = session(1, 0);
        assert_eq!(s.apply(Command::Next), Outcome::Running);
        assert_eq!(s.apply(Command::Next), Outcome::Finished);
    }

    #[test]
    fn the_black_screen_toggles_and_a_slide_change_brings_the_slides_back() {
        let mut s = session(5, 0);
        s.apply(Command::ToggleBlack);
        assert_eq!(s.screen(), Screen::Black);
        s.apply(Command::ToggleBlack);
        assert_eq!(s.screen(), Screen::Slide(0));

        s.apply(Command::ToggleBlack);
        s.apply(Command::Next);
        assert!(!s.is_black(), "moving on lifts the black screen");
        s.apply(Command::ToggleBlack);
        s.apply(Command::Previous);
        assert!(!s.is_black());
    }

    #[test]
    fn the_black_screen_cannot_be_toggled_on_the_end_screen() {
        let mut s = session(2, 1);
        s.apply(Command::Next);
        s.apply(Command::ToggleBlack);
        assert!(!s.is_black());
    }

    #[test]
    fn first_and_last_jump_and_leave_the_end_screen() {
        let mut s = session(6, 3);
        s.apply(Command::Last);
        assert_eq!(s.current_page(), 5);
        s.apply(Command::Next); // end screen
        s.apply(Command::First);
        assert_eq!((s.current_page(), s.is_past_end()), (0, false));
        s.apply(Command::Next);
        s.apply(Command::Last);
        assert_eq!((s.current_page(), s.is_past_end()), (5, false));
    }

    #[test]
    fn first_and_last_keep_the_black_screen_like_the_original() {
        let mut s = session(6, 3);
        s.apply(Command::ToggleBlack);
        s.apply(Command::Last);
        assert!(s.is_black());
    }

    #[test]
    fn typing_a_number_and_confirming_jumps_to_that_slide() {
        let mut s = session(30, 0);
        apply_all(&mut s, &[Command::Digit(1), Command::Digit(2)]);
        assert_eq!(s.typed_number(), Some(12));
        s.apply(Command::JumpToTyped);
        assert_eq!(s.current_page(), 11);
        assert_eq!(s.typed_number(), None);
    }

    #[test]
    fn a_typed_number_beyond_the_last_slide_stops_at_the_last_slide() {
        let mut s = session(12, 0);
        apply_all(&mut s, &[Command::Digit(9), Command::Digit(9), Command::JumpToTyped]);
        assert_eq!(s.current_page(), 11);
    }

    #[test]
    fn jumping_by_number_lifts_the_black_screen_and_the_end_screen() {
        let mut s = session(5, 4);
        s.apply(Command::Next); // end screen
        apply_all(&mut s, &[Command::Digit(2), Command::JumpToTyped]);
        assert_eq!((s.current_page(), s.is_past_end(), s.is_black()), (1, false, false));
        s.apply(Command::ToggleBlack);
        apply_all(&mut s, &[Command::Digit(3), Command::JumpToTyped]);
        assert!(!s.is_black());
    }

    #[test]
    fn going_to_a_slide_picked_from_the_grid_lifts_the_black_and_end_screens() {
        let mut s = session(8, 7);
        s.apply(Command::Next); // end screen
        s.apply(Command::GoTo(2));
        assert_eq!((s.current_page(), s.is_past_end(), s.is_black()), (2, false, false));
        s.apply(Command::ToggleBlack);
        s.apply(Command::GoTo(5));
        assert_eq!((s.current_page(), s.is_black()), (5, false));
    }

    #[test]
    fn going_to_a_slide_beyond_the_end_stops_at_the_last_one() {
        let mut s = session(8, 0);
        s.apply(Command::GoTo(500));
        assert_eq!(s.current_page(), 7);
    }

    #[test]
    fn going_to_a_slide_forgets_a_half_typed_number() {
        let mut s = session(30, 0);
        s.apply(Command::Digit(2));
        s.apply(Command::GoTo(10));
        assert_eq!(s.typed_number(), None);
    }

    #[test]
    fn confirming_with_nothing_typed_does_nothing() {
        let mut s = session(5, 2);
        s.apply(Command::JumpToTyped);
        assert_eq!(s.current_page(), 2);
    }

    #[test]
    fn typing_zero_alone_does_not_jump() {
        let mut s = session(5, 2);
        apply_all(&mut s, &[Command::Digit(0), Command::JumpToTyped]);
        assert_eq!(s.current_page(), 2);
    }

    #[test]
    fn any_other_command_forgets_a_half_typed_number() {
        let mut s = session(30, 0);
        apply_all(&mut s, &[Command::Digit(2), Command::Next, Command::Digit(5), Command::JumpToTyped]);
        assert_eq!(s.current_page(), 4, "only the 5 counts, not 25");
        apply_all(&mut s, &[Command::Digit(1), Command::ToggleBlack]);
        assert_eq!(s.typed_number(), None);
    }

    #[test]
    fn stop_ends_the_show_from_anywhere() {
        let mut s = session(5, 2);
        assert_eq!(s.apply(Command::Stop), Outcome::Finished);
        s.apply(Command::ToggleBlack);
        assert_eq!(s.apply(Command::Stop), Outcome::Finished);
    }

    #[test]
    fn the_status_text_counts_from_one_and_marks_the_end() {
        let mut s = session(12, 2);
        assert_eq!(s.status_text(), "Slide: 3 / 12");
        let mut last = session(12, 11);
        last.apply(Command::Next);
        assert_eq!(last.status_text(), "Slide: 12 / 12 (End)");
        s.apply(Command::Next);
        assert_eq!(s.status_text(), "Slide: 4 / 12");
    }

    #[test]
    fn formats_the_elapsed_time_with_hours() {
        assert_eq!(format_elapsed(0), "00:00:00");
        assert_eq!(format_elapsed(59), "00:00:59");
        assert_eq!(format_elapsed(65), "00:01:05");
        assert_eq!(format_elapsed(3_661), "01:01:01");
        assert_eq!(format_elapsed(36_000), "10:00:00");
    }

    fn assert_close(actual: [f32; 4], expected: [f32; 4]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 0.01, "{actual:?} vs {expected:?}");
        }
    }

    #[test]
    fn a_wide_slide_on_a_wide_screen_fills_it() {
        assert_close(
            fit_rect((1600.0, 900.0), (1920.0, 1080.0)),
            [0.0, 0.0, 1920.0, 1080.0],
        );
    }

    #[test]
    fn a_tall_page_gets_black_bars_on_the_sides() {
        let [x, y, w, h] = fit_rect((600.0, 800.0), (1920.0, 1080.0));
        assert_eq!((y, h), (0.0, 1080.0));
        assert!((w - 810.0).abs() < 1e-3);
        assert!((x - 555.0).abs() < 1e-3);
    }

    #[test]
    fn a_wide_slide_on_a_tall_window_gets_bars_above_and_below() {
        let [x, y, w, h] = fit_rect((1600.0, 900.0), (900.0, 1000.0));
        assert_eq!((x, w), (0.0, 900.0));
        assert!((h - 506.25).abs() < 1e-3);
        assert!((y - 246.875).abs() < 1e-3);
    }

    #[test]
    fn degenerate_sizes_give_an_empty_rectangle() {
        assert_eq!(fit_rect((0.0, 900.0), (100.0, 100.0)), [0.0; 4]);
        assert_eq!(fit_rect((100.0, 100.0), (0.0, 0.0)), [0.0; 4]);
    }
}
