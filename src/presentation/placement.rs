//! Putting an ordinary window (the presenter view) on a chosen monitor.
//!
//! A full-screen window can be sent to a monitor by number, but a normal one
//! has to be moved by position. Monitors are measured in physical pixels and
//! windows in points (physical pixels divided by the monitor's scale), so the
//! maths below goes through the scale of the monitor the window is on.

use super::monitors::Monitor;

/// How far from the monitor's top-left corner the window is put, in points.
const INSET: f32 = 40.0;
/// Share of the monitor's size the window takes when first shown.
const SIZE_SHARE: f32 = 0.92;
/// The smallest comfortable size of the presenter view, in points.
pub const MIN_SIZE: (f32, f32) = (760.0, 460.0);

/// Where to put a window so that it lands on `monitor`, in points. `ppp` is
/// the scale of the monitor the window is on now.
pub fn target_position(monitor: &Monitor, ppp: f32) -> (f32, f32) {
    (
        monitor.left as f32 / ppp + INSET,
        monitor.top as f32 / ppp + INSET,
    )
}

/// Whether a window whose top-left corner is at `outer_min` (in points, at
/// scale `ppp`) is on `monitor`.
pub fn is_on_monitor(outer_min: (f32, f32), ppp: f32, monitor: &Monitor) -> bool {
    let (x, y) = (outer_min.0 * ppp, outer_min.1 * ppp);
    let (left, top) = (monitor.left as f32, monitor.top as f32);
    let (right, bottom) = (left + monitor.width as f32, top + monitor.height as f32);
    // A little slack: a window's frame can reach slightly past its corner.
    x >= left - 2.0 && x < right && y >= top - 2.0 && y < bottom
}

/// A good first size for a window on `monitor`, in points at scale `ppp`: most
/// of the screen, never smaller than [`MIN_SIZE`].
pub fn comfortable_size(monitor: &Monitor, ppp: f32) -> (f32, f32) {
    (
        (monitor.width as f32 / ppp * SIZE_SHARE).max(MIN_SIZE.0),
        (monitor.height as f32 / ppp * SIZE_SHARE).max(MIN_SIZE.1),
    )
}

/// How far a window has got on its way to a monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// The window has not been asked to move yet.
    NeedsMove,
    /// Asked to move; waiting to see it arrive. Counts the frames waited.
    Moving(u32),
    Done,
}

/// How many frames to wait for a window to arrive before giving up.
pub const MAX_WAIT_FRAMES: u32 = 90;

/// What to do next with a window being placed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Ask the window to move to this position (points).
    MoveTo(f32, f32),
    /// It arrived (or took too long): give it its first size (points).
    Resize(f32, f32),
    /// Check again next frame.
    Wait,
    Nothing,
}

/// Decides the next step. `outer_min` is the window's current top-left corner
/// in points, if known, and `ppp` its current scale.
pub fn next_step(
    placement: Placement,
    monitor: &Monitor,
    outer_min: Option<(f32, f32)>,
    ppp: f32,
) -> (Placement, Step) {
    match placement {
        Placement::NeedsMove => {
            let (x, y) = target_position(monitor, ppp);
            (Placement::Moving(0), Step::MoveTo(x, y))
        }
        Placement::Moving(frames) => {
            let arrived = outer_min.is_some_and(|min| is_on_monitor(min, ppp, monitor));
            if arrived || frames >= MAX_WAIT_FRAMES {
                let (w, h) = comfortable_size(monitor, ppp);
                (Placement::Done, Step::Resize(w, h))
            } else {
                (Placement::Moving(frames + 1), Step::Wait)
            }
        }
        Placement::Done => (Placement::Done, Step::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(left: i32, top: i32, width: u32, height: u32) -> Monitor {
        Monitor {
            index: 0,
            left,
            top,
            width,
            height,
            primary: false,
        }
    }

    #[test]
    fn the_target_is_the_monitors_corner_plus_a_small_inset() {
        let second = monitor(1920, 0, 1280, 720);
        assert_eq!(target_position(&second, 1.0), (1960.0, 40.0));
    }

    #[test]
    fn the_target_is_converted_to_points_with_the_scale_of_the_current_monitor() {
        // The window is on a 125% screen: 1920 physical pixels are 1536 points.
        let second = monitor(1920, 0, 1280, 720);
        let (x, y) = target_position(&second, 1.25);
        assert!((x - 1576.0).abs() < 0.01, "{x}");
        assert_eq!(y, 40.0);
    }

    #[test]
    fn a_monitor_to_the_left_of_the_primary_has_a_negative_target() {
        let left = monitor(-1280, 0, 1280, 720);
        assert_eq!(target_position(&left, 1.0), (-1240.0, 40.0));
    }

    #[test]
    fn a_window_inside_the_monitor_is_on_it() {
        let second = monitor(1920, 0, 1280, 720);
        assert!(is_on_monitor((1960.0, 40.0), 1.0, &second));
        assert!(is_on_monitor((1920.0, 0.0), 1.0, &second));
        // The same spot seen at 150%: points times the scale are physical pixels.
        assert!(is_on_monitor((1400.0, 30.0), 1.5, &second));
    }

    #[test]
    fn a_window_elsewhere_is_not_on_the_monitor() {
        let second = monitor(1920, 0, 1280, 720);
        assert!(!is_on_monitor((100.0, 100.0), 1.0, &second), "on the primary screen");
        assert!(!is_on_monitor((3300.0, 100.0), 1.0, &second), "beyond its right edge");
        assert!(!is_on_monitor((2000.0, 800.0), 1.0, &second), "below it");
    }

    #[test]
    fn a_window_a_hair_outside_the_corner_still_counts() {
        let second = monitor(1920, 0, 1280, 720);
        assert!(is_on_monitor((1919.0, -1.0), 1.0, &second));
        assert!(!is_on_monitor((1900.0, 0.0), 1.0, &second));
    }

    #[test]
    fn the_first_size_is_most_of_the_screen_but_never_tiny() {
        let (w, h) = comfortable_size(&monitor(0, 0, 1920, 1080), 1.0);
        assert!((w - 1766.4).abs() < 0.1 && (h - 993.6).abs() < 0.1, "{w} x {h}");
        let (w, h) = comfortable_size(&monitor(0, 0, 640, 360), 1.0);
        assert_eq!((w, h), MIN_SIZE);
        let (w, _) = comfortable_size(&monitor(0, 0, 1920, 1080), 1.5);
        assert!((w - 1177.6).abs() < 0.1, "{w}");
    }

    #[test]
    fn a_window_that_has_not_moved_is_asked_to_move_first() {
        let second = monitor(1920, 0, 1280, 720);
        let (next, step) = next_step(Placement::NeedsMove, &second, None, 1.0);
        assert_eq!(next, Placement::Moving(0));
        assert_eq!(step, Step::MoveTo(1960.0, 40.0));
    }

    #[test]
    fn it_waits_until_the_window_arrives_and_then_resizes_it() {
        let second = monitor(1920, 0, 1280, 720);
        let (next, step) = next_step(Placement::Moving(0), &second, Some((50.0, 50.0)), 1.0);
        assert_eq!((next, step), (Placement::Moving(1), Step::Wait));

        let (next, step) = next_step(Placement::Moving(7), &second, Some((1960.0, 40.0)), 1.0);
        assert_eq!(next, Placement::Done);
        assert!(matches!(step, Step::Resize(w, h) if w > 1000.0 && h > 600.0), "{step:?}");
    }

    #[test]
    fn a_window_whose_position_is_unknown_is_waited_for_a_while() {
        let second = monitor(1920, 0, 1280, 720);
        let (next, step) = next_step(Placement::Moving(3), &second, None, 1.0);
        assert_eq!((next, step), (Placement::Moving(4), Step::Wait));
    }

    #[test]
    fn it_gives_up_waiting_and_resizes_anyway() {
        let second = monitor(1920, 0, 1280, 720);
        let (next, step) = next_step(Placement::Moving(MAX_WAIT_FRAMES), &second, None, 1.0);
        assert_eq!(next, Placement::Done);
        assert!(matches!(step, Step::Resize(_, _)));
    }

    #[test]
    fn a_placed_window_is_left_alone() {
        let second = monitor(1920, 0, 1280, 720);
        let (next, step) = next_step(Placement::Done, &second, Some((0.0, 0.0)), 1.0);
        assert_eq!((next, step), (Placement::Done, Step::Nothing));
    }
}
