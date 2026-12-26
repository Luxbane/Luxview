//! The presenter view: what the speaker sees on their own screen while the
//! audience watches the slide show on another. Modelled on PowerPoint's:
//! the current slide with a timer and clock, the next slide, "Slide n of m"
//! with previous and next buttons, and a grid of all the slides.

use super::console_layout::{GRID_LABEL_HEIGHT, GRID_PADDING, GridLayout, SELECTION_OUTSET, layout};
use super::input;
use super::monitors::Monitor;
use super::session::{Command, Session, format_elapsed};
use super::stopwatch::Stopwatch;
use crate::pdf::local_time;
use crate::ui::icons::{self, Icon, icon_button};
use crate::ui::menu::{menu_caption, menu_item};
use crate::ui::theme::palette;
use crate::viewer::Viewer;
use eframe::egui::{
    self, Align2, Color32, FontId, Id, Popup, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::time::{Duration, Instant};

/// How often the clock and timer are redrawn while nothing else happens.
const TICK: Duration = Duration::from_millis(500);

/// What the presenter asked for in this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A step in the slide show.
    Command(Command),
    /// Move the slide show to another monitor.
    SetAudienceMonitor(usize),
}

pub struct ConsoleState {
    pub stopwatch: Stopwatch,
    grid_open: bool,
}

impl ConsoleState {
    pub fn new(now: Instant) -> Self {
        Self {
            stopwatch: Stopwatch::started(now),
            grid_open: false,
        }
    }

    pub fn is_grid_open(&self) -> bool {
        self.grid_open
    }
}

/// What the view needs to know besides the slides.
pub struct ConsoleInfo<'a> {
    pub monitors: &'a [Monitor],
    /// The monitor the slide show is on.
    pub audience_monitor: Option<usize>,
    pub now: Instant,
}

/// Draws the presenter view over the whole window and returns what was asked for.
pub fn show(
    ui: &mut Ui,
    state: &mut ConsoleState,
    session: &Session,
    viewer: &mut Viewer,
    info: &ConsoleInfo<'_>,
) -> Vec<Event> {
    let colors = palette(ui.ctx());
    let window = ui.max_rect();
    ui.painter().rect_filled(window, 0.0, colors.window);
    ui.ctx().request_repaint_after(TICK);

    let mut events = Vec::new();

    // Keys control the show. Esc first closes the grid, and only then ends the show.
    let mut commands = ui.input(input::key_commands);
    if state.grid_open && commands.contains(&Command::Stop) {
        commands.retain(|c| *c != Command::Stop);
        state.grid_open = false;
    }
    events.extend(commands.into_iter().map(Event::Command));

    let l = layout(window);
    top_bar(ui, l.top_bar, info, &mut events);
    ui.painter().line_segment(
        [l.top_bar.left_bottom(), l.top_bar.right_bottom()],
        Stroke::new(1.0, colors.divider),
    );

    if state.grid_open {
        grid(ui, state, session, viewer, window, &l.top_bar, &mut events);
        return events;
    }

    timer_row(ui, state, l.timer_row, info.now);
    let mut slides = vec![(l.slide_area, session.current_page())];
    let next_page = session.current_page() + 1;
    let has_next = next_page < session.page_count();
    if has_next {
        slides.push((l.next_area, next_page));
    }
    let covered = viewer.paint_previews(ui, &slides);
    overlay_when_hidden(ui, covered[0], session);
    ui.painter()
        .rect_stroke(covered[0], 0.0, Stroke::new(1.0, colors.divider), StrokeKind::Outside);

    tools_row(ui, state, session, l.tools_row, &mut events);
    nav_row(ui, state, session, l.nav_row, &mut events);

    // The divider and the next slide.
    ui.painter().line_segment(
        [pos2(l.divider_x, l.next_label.min.y), pos2(l.divider_x, l.nav_row.max.y)],
        Stroke::new(1.0, colors.divider),
    );
    ui.painter().text(
        l.next_label.left_center(),
        Align2::LEFT_CENTER,
        "Next slide",
        FontId::proportional(15.0),
        colors.text_muted,
    );
    if has_next {
        ui.painter().rect_stroke(
            covered[1],
            0.0,
            Stroke::new(1.0, colors.divider),
            StrokeKind::Outside,
        );
    } else {
        ui.painter()
            .rect_filled(l.next_area, 0.0, Color32::from_black_alpha(90));
        ui.painter().text(
            l.next_area.center(),
            Align2::CENTER_CENTER,
            "End of slide show",
            FontId::proportional(16.0),
            colors.text_muted,
        );
    }
    if let Some(number) = session.typed_number() {
        ui.painter().text(
            l.hint_row.left_center(),
            Align2::LEFT_CENTER,
            format!("Go to slide {number}  (press Enter)"),
            FontId::proportional(15.0),
            colors.accent,
        );
    }
    events
}

/// A button made of an icon and a label, laid out from `at` to the right.
/// Returns the button's response and the x where the next one may start.
fn bar_button(ui: &mut Ui, id: &str, at: egui::Pos2, icon: Icon, label: &str, caret: bool) -> (egui::Response, f32) {
    let colors = palette(ui.ctx());
    let font = FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, colors.text);
    let width = 14.0 + 22.0 + galley.size().x + if caret { 22.0 } else { 0.0 } + 14.0;
    let rect = Rect::from_min_size(at, vec2(width, 36.0));
    let response = ui.interact(rect, Id::unique(("luxview-console", id)), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, colors.hover);
    }
    icons::paint(ui.painter(), icon, pos2(rect.min.x + 14.0 + 9.0, rect.center().y), colors.icon);
    let text_pos = pos2(rect.min.x + 14.0 + 26.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(text_pos, galley, colors.text);
    if caret {
        icons::paint(
            ui.painter(),
            Icon::ChevronDown,
            pos2(rect.max.x - 14.0 - 6.0, rect.center().y),
            colors.icon,
        );
    }
    let next_x = rect.max.x + 8.0;
    (response.on_hover_cursor(egui::CursorIcon::PointingHand), next_x)
}

fn top_bar(ui: &mut Ui, bar: Rect, info: &ConsoleInfo<'_>, events: &mut Vec<Event>) {
    let mut x = bar.min.x + 20.0;
    let y = bar.center().y - 18.0;

    let (settings, next_x) = bar_button(ui, "settings", pos2(x, y), Icon::Monitor, "DISPLAY SETTINGS", true);
    Popup::menu(&settings).show(|ui| {
        ui.set_min_width(280.0);
        menu_caption(ui, "Show slide show on");
        for monitor in info.monitors {
            let label = monitor.label();
            if menu_item(ui, &label, info.audience_monitor == Some(monitor.index), true).clicked() {
                events.push(Event::SetAudienceMonitor(monitor.index));
            }
        }
    });
    x = next_x + 12.0;

    let (end, _) = bar_button(ui, "end", pos2(x, y), Icon::Close, "END SLIDE SHOW", false);
    if end.clicked() {
        events.push(Event::Command(Command::Stop));
    }
}

fn timer_row(ui: &mut Ui, state: &mut ConsoleState, row: Rect, now: Instant) {
    let colors = palette(ui.ctx());
    let elapsed = format_elapsed(state.stopwatch.elapsed(now).as_secs());
    let font = FontId::proportional(18.0);
    let width = ui
        .painter()
        .layout_no_wrap(elapsed.clone(), font.clone(), colors.text)
        .size()
        .x;
    ui.painter().text(
        row.left_center(),
        Align2::LEFT_CENTER,
        elapsed,
        font,
        colors.text,
    );

    let buttons = Rect::from_min_size(
        pos2(row.min.x + width + 16.0, row.center().y - 16.0),
        vec2(80.0, 32.0),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("luxview-console-timer-buttons")
            .max_rect(buttons)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            let (icon, tip) = if state.stopwatch.is_running() {
                (Icon::Pause, "Pause the timer")
            } else {
                (Icon::Play, "Resume the timer")
            };
            if icon_button(ui, icon, tip, true).clicked() {
                state.stopwatch.toggle(now);
            }
            if icon_button(ui, Icon::Rotate, "Restart the timer", true).clicked() {
                state.stopwatch.reset(now);
            }
        },
    );

    ui.painter().text(
        row.right_center(),
        Align2::RIGHT_CENTER,
        local_time::format_clock(local_time::now_hour_minute()),
        FontId::proportional(18.0),
        colors.text_muted,
    );
}

/// Dims the current slide and says why when the audience is not seeing it.
fn overlay_when_hidden(ui: &Ui, slide: Rect, session: &Session) {
    let message = if session.is_past_end() {
        Some(("End of slide show", "Advance once more to exit"))
    } else if session.is_black() {
        Some(("Black screen", "Press B to bring the slide back"))
    } else {
        None
    };
    let Some((title, hint)) = message else { return };
    let colors = palette(ui.ctx());
    let painter = ui.painter();
    painter.rect_filled(slide, 0.0, Color32::from_black_alpha(200));
    painter.text(
        slide.center() - vec2(0.0, 12.0),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(24.0),
        Color32::WHITE,
    );
    painter.text(
        slide.center() + vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        hint,
        FontId::proportional(15.0),
        colors.text_muted,
    );
}

fn tools_row(ui: &mut Ui, state: &mut ConsoleState, session: &Session, row: Rect, events: &mut Vec<Event>) {
    let colors = palette(ui.ctx());
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("luxview-console-tools")
            .max_rect(row)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            if icon_button(ui, Icon::Grid, "See all slides", true).clicked() {
                state.grid_open = true;
            }
            let black = icon_button(
                ui,
                Icon::BlackScreen,
                if session.is_black() { "Show the slide again (B)" } else { "Black screen (B)" },
                !session.is_past_end(),
            );
            if session.is_black() {
                ui.painter()
                    .circle_stroke(black.rect.center(), 16.0, Stroke::new(2.0, colors.accent));
            }
            if black.clicked() {
                events.push(Event::Command(Command::ToggleBlack));
            }
        },
    );
}

/// A round button with a ring around its icon, like PowerPoint's arrows.
fn ring_button(ui: &mut Ui, id: &str, center: egui::Pos2, icon: Icon, tip: &str) -> egui::Response {
    let colors = palette(ui.ctx());
    let rect = Rect::from_center_size(center, vec2(40.0, 40.0));
    let response = ui
        .interact(rect, Id::unique(("luxview-console", id)), Sense::click())
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().circle_filled(center, 20.0, colors.hover);
    }
    ui.painter()
        .circle_stroke(center, 19.0, Stroke::new(1.5, colors.icon));
    icons::paint(ui.painter(), icon, center, colors.icon);
    response
}

fn nav_row(ui: &mut Ui, state: &mut ConsoleState, session: &Session, row: Rect, events: &mut Vec<Event>) {
    let colors = palette(ui.ctx());
    let centre = row.center();

    if ring_button(ui, "previous", pos2(centre.x - 110.0, centre.y), Icon::ChevronLeft, "Previous slide").clicked() {
        events.push(Event::Command(Command::Previous));
    }
    if ring_button(ui, "next", pos2(centre.x + 110.0, centre.y), Icon::ChevronRight, "Next slide").clicked() {
        events.push(Event::Command(Command::Next));
    }

    // "Slide 1 of 2" opens the grid of all slides, as in PowerPoint.
    let label = format!(
        "Slide {} of {}",
        session.current_page() + 1,
        session.page_count()
    );
    let label_rect = Rect::from_center_size(pos2(centre.x, centre.y - 4.0), vec2(150.0, 34.0));
    let response = ui
        .interact(label_rect, Id::unique(("luxview-console", "slide-label")), Sense::click())
        .on_hover_text("See all slides")
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(label_rect, 6.0, colors.hover);
    }
    ui.painter().text(
        label_rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(17.0),
        colors.text,
    );
    if response.clicked() {
        state.grid_open = true;
    }

    // Progress through the show.
    let track = Rect::from_center_size(pos2(centre.x, centre.y + 20.0), vec2(72.0, 3.0));
    ui.painter().rect_filled(track, 1.5, colors.divider);
    let share = (session.current_page() + 1) as f32 / session.page_count() as f32;
    let filled = Rect::from_min_size(track.min, vec2(track.width() * share, track.height()));
    ui.painter().rect_filled(filled, 1.5, colors.text);
}

/// The grid of all slides. Picking one jumps there and returns to the normal view.
fn grid(
    ui: &mut Ui,
    state: &mut ConsoleState,
    session: &Session,
    viewer: &mut Viewer,
    window: Rect,
    top_bar: &Rect,
    events: &mut Vec<Event>,
) {
    let colors = palette(ui.ctx());
    let back = pos2(window.min.x + 44.0, top_bar.max.y + 36.0);
    if ring_button(ui, "back", back, Icon::ArrowLeft, "Back (Esc)").clicked() {
        state.grid_open = false;
    }

    let area = Rect::from_min_max(
        pos2(window.min.x + 28.0, top_bar.max.y + 76.0),
        pos2(window.max.x - 28.0, window.max.y - 12.0),
    );
    let aspect = viewer
        .page_size_pt(0)
        .map_or(16.0 / 9.0, |(w, h)| if h > 0.0 { w / h } else { 16.0 / 9.0 });
    // Room for the scrollbar, and padding on both sides.
    let grid = GridLayout::new(area.width() - 14.0 - 2.0 * GRID_PADDING, aspect, session.page_count());
    let current = session.current_page();

    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("luxview-console-grid")
            .max_rect(area),
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("luxview-console-grid-scroll")
                .auto_shrink([false, false])
                .show_viewport(ui, |ui, viewport| {
                    let (content, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), grid.total_height() + 2.0 * GRID_PADDING),
                        Sense::hover(),
                    );
                    let origin = content.min + vec2(GRID_PADDING, GRID_PADDING);
                    let visible =
                        grid.visible((viewport.min.y - GRID_PADDING).max(0.0), viewport.height());
                    let cells: Vec<(Rect, usize)> = visible
                        .clone()
                        .map(|i| (grid.cell_rect(i).translate(origin.to_vec2()), i))
                        .collect();
                    let covered = viewer.paint_grid(ui, &cells);
                    for ((cell, page), slide) in cells.iter().zip(covered) {
                        let hit = Rect::from_min_size(
                            cell.min,
                            vec2(cell.width(), cell.height() + GRID_LABEL_HEIGHT),
                        );
                        let response = ui
                            .interact(hit, Id::unique(("luxview-console-cell", *page)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let is_current = *page == current;
                        if is_current || response.hovered() {
                            let colour = if is_current { colors.accent } else { colors.text_muted };
                            ui.painter().rect_stroke(
                                slide.expand(SELECTION_OUTSET),
                                2.0,
                                Stroke::new(2.0, colour),
                                StrokeKind::Outside,
                            );
                        }
                        ui.painter().text(
                            pos2(cell.min.x + 2.0, cell.max.y + GRID_LABEL_HEIGHT / 2.0 + 2.0),
                            Align2::LEFT_CENTER,
                            (page + 1).to_string(),
                            FontId::proportional(14.0),
                            if is_current { colors.accent } else { colors.text_muted },
                        );
                        if response.clicked() {
                            events.push(Event::Command(Command::GoTo(*page)));
                            state.grid_open = false;
                        }
                    }
                });
        },
    );
}
