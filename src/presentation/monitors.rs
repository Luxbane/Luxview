//! The screens connected to the computer, and which one the audience window
//! should use by default.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Position in the system's list. The windowing library numbers monitors
    /// in this same order, so it can be passed to it as is.
    pub index: usize,
    /// Position and size in physical pixels.
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

impl Monitor {
    /// `Monitor 2 (External) - 1920x1080`.
    pub fn label(&self) -> String {
        let kind = if self.primary { "Primary" } else { "External" };
        format!(
            "Monitor {} ({kind}) - {}x{}",
            self.index + 1,
            self.width,
            self.height
        )
    }
}

/// The monitor for the slide show: the one the user picked if it still
/// exists, otherwise the default (see [`default_monitor`]).
pub fn choose_audience_monitor(monitors: &[Monitor], preferred: Option<usize>) -> Option<usize> {
    match preferred {
        Some(index) if index < monitors.len() => Some(index),
        _ => default_monitor(monitors),
    }
}

/// The monitor for the presenter view: it must differ from the audience's, so
/// the presenter can see it. The primary screen is preferred. `None` when
/// there is only one monitor.
pub fn choose_console_monitor(monitors: &[Monitor], audience: usize) -> Option<usize> {
    let others = || monitors.iter().filter(|m| m.index != audience);
    others()
        .find(|m| m.primary)
        .or_else(|| others().next())
        .map(|m| m.index)
}

/// Whether a presenter view can be shown at all: it needs a second screen.
pub fn can_use_presenter_view(monitors: &[Monitor]) -> bool {
    monitors.len() >= 2
}

/// The monitor to present on by default: the first one that is not the
/// primary screen (normally the projector), or the only screen there is.
/// Returns an index into `monitors`.
pub fn default_monitor(monitors: &[Monitor]) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }
    Some(monitors.iter().position(|m| !m.primary).unwrap_or(0))
}

/// Lists the monitors, in the system's order.
#[cfg(windows)]
pub fn enumerate() -> Vec<Monitor> {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: Rect,
        work: Rect,
        flags: u32,
    }

    type EnumProc = unsafe extern "system" fn(isize, isize, *mut Rect, isize) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayMonitors(hdc: isize, clip: *const Rect, callback: EnumProc, data: isize) -> i32;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    }

    const PRIMARY_FLAG: u32 = 1;

    unsafe extern "system" fn collect(monitor: isize, _hdc: isize, _rect: *mut Rect, data: isize) -> i32 {
        // SAFETY: `data` is the address of the `Vec` passed to `EnumDisplayMonitors`
        // below, which outlives the enumeration and is not used elsewhere meanwhile.
        let list = unsafe { &mut *(data as *mut Vec<Monitor>) };
        let mut info = MonitorInfo {
            size: size_of::<MonitorInfo>() as u32,
            monitor: Rect::default(),
            work: Rect::default(),
            flags: 0,
        };
        // SAFETY: `info` is a valid struct with its size field set, as required.
        let ok = unsafe { GetMonitorInfoW(monitor, &mut info) } != 0;
        // A monitor that cannot be queried still takes its place in the list,
        // so that indices keep matching the windowing library's.
        list.push(Monitor {
            index: list.len(),
            left: info.monitor.left,
            top: info.monitor.top,
            width: if ok { (info.monitor.right - info.monitor.left).max(0) as u32 } else { 0 },
            height: if ok { (info.monitor.bottom - info.monitor.top).max(0) as u32 } else { 0 },
            primary: ok && info.flags & PRIMARY_FLAG != 0,
        });
        1
    }

    let mut monitors: Vec<Monitor> = Vec::new();
    // SAFETY: the callback only touches the `Vec` whose address is passed as data.
    unsafe {
        EnumDisplayMonitors(0, core::ptr::null(), collect, &mut monitors as *mut _ as isize);
    }
    monitors
}

#[cfg(not(windows))]
pub fn enumerate() -> Vec<Monitor> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(index: usize, primary: bool, width: u32, height: u32) -> Monitor {
        Monitor {
            index,
            left: 0,
            top: 0,
            width,
            height,
            primary,
        }
    }

    #[test]
    fn the_projector_is_chosen_over_the_laptop_screen() {
        let monitors = [monitor(0, true, 1920, 1080), monitor(1, false, 1280, 720)];
        assert_eq!(default_monitor(&monitors), Some(1));
    }

    #[test]
    fn the_first_external_monitor_wins_when_there_are_several() {
        let monitors = [
            monitor(0, true, 1920, 1080),
            monitor(1, false, 1280, 720),
            monitor(2, false, 3840, 2160),
        ];
        assert_eq!(default_monitor(&monitors), Some(1));
    }

    #[test]
    fn an_external_monitor_listed_first_is_still_preferred() {
        let monitors = [monitor(0, false, 1280, 720), monitor(1, true, 1920, 1080)];
        assert_eq!(default_monitor(&monitors), Some(0));
    }

    #[test]
    fn a_single_screen_is_used_as_it_is() {
        assert_eq!(default_monitor(&[monitor(0, true, 1920, 1080)]), Some(0));
    }

    #[test]
    fn no_monitors_gives_no_choice() {
        assert_eq!(default_monitor(&[]), None);
    }

    #[test]
    fn labels_describe_the_screen_like_powerpoint() {
        assert_eq!(
            monitor(0, true, 1920, 1080).label(),
            "Monitor 1 (Primary) - 1920x1080"
        );
        assert_eq!(
            monitor(1, false, 1280, 720).label(),
            "Monitor 2 (External) - 1280x720"
        );
    }

    #[test]
    fn a_chosen_monitor_is_used_while_it_exists() {
        let monitors = [monitor(0, true, 1920, 1080), monitor(1, false, 1280, 720)];
        assert_eq!(choose_audience_monitor(&monitors, Some(0)), Some(0));
        assert_eq!(choose_audience_monitor(&monitors, Some(1)), Some(1));
    }

    #[test]
    fn a_chosen_monitor_that_was_unplugged_falls_back_to_the_default() {
        let monitors = [monitor(0, true, 1920, 1080), monitor(1, false, 1280, 720)];
        assert_eq!(choose_audience_monitor(&monitors, Some(5)), Some(1));
        let alone = [monitor(0, true, 1920, 1080)];
        assert_eq!(choose_audience_monitor(&alone, Some(1)), Some(0));
        assert_eq!(choose_audience_monitor(&[], Some(0)), None);
    }

    #[test]
    fn no_choice_means_the_default() {
        let monitors = [monitor(0, true, 1920, 1080), monitor(1, false, 1280, 720)];
        assert_eq!(choose_audience_monitor(&monitors, None), Some(1));
    }

    #[test]
    fn the_presenter_view_goes_to_the_primary_screen_when_the_audience_is_elsewhere() {
        let monitors = [monitor(0, true, 1920, 1080), monitor(1, false, 1280, 720)];
        assert_eq!(choose_console_monitor(&monitors, 1), Some(0));
    }

    #[test]
    fn the_presenter_view_moves_away_when_the_audience_takes_the_primary_screen() {
        let monitors = [monitor(0, true, 1920, 1080), monitor(1, false, 1280, 720)];
        assert_eq!(choose_console_monitor(&monitors, 0), Some(1));
    }

    #[test]
    fn with_three_screens_the_presenter_view_prefers_the_primary_one() {
        let monitors = [
            monitor(0, false, 1280, 720),
            monitor(1, true, 1920, 1080),
            monitor(2, false, 3840, 2160),
        ];
        assert_eq!(choose_console_monitor(&monitors, 2), Some(1));
        assert_eq!(choose_console_monitor(&monitors, 1), Some(0));
    }

    #[test]
    fn a_single_screen_has_no_room_for_a_presenter_view() {
        let alone = [monitor(0, true, 1920, 1080)];
        assert_eq!(choose_console_monitor(&alone, 0), None);
        assert!(!can_use_presenter_view(&alone));
        assert!(!can_use_presenter_view(&[]));
        assert!(can_use_presenter_view(&[
            monitor(0, true, 1920, 1080),
            monitor(1, false, 1280, 720)
        ]));
    }

    #[cfg(windows)]
    #[test]
    fn this_computer_has_at_least_one_monitor_and_one_primary() {
        let monitors = enumerate();
        assert!(!monitors.is_empty(), "no monitors found");
        assert_eq!(monitors.iter().filter(|m| m.primary).count(), 1);
        for (i, m) in monitors.iter().enumerate() {
            assert_eq!(m.index, i);
            assert!(m.width > 0 && m.height > 0, "{m:?}");
        }
    }
}
