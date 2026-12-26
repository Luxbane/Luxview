//! The application window: toolbar on top, viewer below, file opening.

use crate::files::is_pdf;

/// The icon for Luxview's windows (title bar, taskbar, Alt+Tab). Without it
/// the windows show eframe's default icon instead of Luxview's.
pub fn window_icon() -> std::sync::Arc<egui::IconData> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../resources/app_icon.png"))
        .unwrap_or_default();
    std::sync::Arc::new(icon)
}
use crate::pdf::properties::{PropertyGroups, build_rows};
use crate::pdf::worker::PdfWorker;
use crate::presentation::console::{self, ConsoleInfo, ConsoleState};
use crate::presentation::input as presentation_input;
use crate::presentation::monitors::{self, Monitor};
use crate::presentation::placement::{self, Placement, Step};
use crate::presentation::session::{Command, Outcome, Session};
use crate::settings::{GraphicsBackend, Settings, ThemeMode};
use crate::ui::find_bar::FindBar;
use crate::ui::sidebar::{self, SidebarTab};
use crate::ui::theme::{self, Look, palette};
use crate::ui::toolbar::{Action, PresentationOptions, ToolbarInfo, ToolbarState};
use crate::viewer::{self, Viewer};
use eframe::egui;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How often the list of screens is read again.
const MONITOR_REFRESH: Duration = Duration::from_secs(1);

struct OpenDocument {
    name: String,
    viewer: Viewer,
    /// Whether the Sections tab has already been brought forward for this
    /// document; sections found later from the text do it once.
    sections_shown: bool,
    /// What the "Document properties" dialog shows.
    properties: PropertyGroups,
}

/// The presenter view's window: an ordinary window the speaker can move and
/// resize, opened on a screen other than the audience's.
struct ConsoleWindow {
    /// The screen it opens on, by index in the system's list.
    monitor: usize,
    placement: Placement,
    state: ConsoleState,
}

/// A presentation in progress.
struct Presentation {
    session: Session,
    /// The screens, as listed when the presentation started.
    monitors: Vec<Monitor>,
    /// Screen for the audience window, by index in the system's list. `None`
    /// when no screen could be listed: the window then goes full screen
    /// wherever it opens.
    audience_monitor: Option<usize>,
    /// Whether the audience window has been sent to its screen yet.
    audience_placed: bool,
    /// The presenter view; absent on a single screen or when switched off.
    console: Option<ConsoleWindow>,
}

pub struct LuxviewApp {
    document: Option<OpenDocument>,
    presentation: Option<Presentation>,
    audience_viewport: egui::ViewportId,
    console_viewport: egui::ViewportId,
    /// The screens as last listed, refreshed about once a second so that a
    /// projector plugged in shows up in the menu.
    monitors: Vec<Monitor>,
    monitor_labels: Vec<String>,
    monitors_checked: Instant,
    error: Option<String>,
    toolbar: ToolbarState,
    find_bar: FindBar,
    sidebar_tab: SidebarTab,
    /// Layer the "drop a PDF" hint is painted on.
    drop_layer: egui::LayerId,
    sidebar_open: bool,
    sidebar_handle_id: egui::Id,
    settings: Settings,
    settings_path: Option<PathBuf>,
    /// The look currently applied, to notice when it must change.
    applied_look: Option<Look>,
    show_properties: bool,
    /// A message waiting for the user to dismiss it.
    notice: Option<String>,
}

impl LuxviewApp {
    pub fn new(cc: &eframe::CreationContext<'_>, file: Option<PathBuf>) -> Self {
        viewer::configure(&cc.egui_ctx);

        let settings_path = Settings::default_path();
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();

        let mut app = Self {
            document: None,
            presentation: None,
            audience_viewport: egui::ViewportId::from_hash_of("luxview-audience"),
            console_viewport: egui::ViewportId::from_hash_of("luxview-console"),
            monitors: Vec::new(),
            monitor_labels: Vec::new(),
            monitors_checked: Instant::now(),
            error: None,
            toolbar: ToolbarState::default(),
            find_bar: FindBar::new(),
            sidebar_tab: SidebarTab::Thumbnails,
            drop_layer: egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("luxview-drop-hint"),
            ),
            sidebar_open: true,
            sidebar_handle_id: egui::Id::unique("luxview-sidebar-handle"),
            settings,
            settings_path,
            applied_look: None,
            show_properties: false,
            notice: None,
        };
        app.apply_look(&cc.egui_ctx);
        if let Some(path) = file {
            app.open(&cc.egui_ctx, path);
        }
        app
    }

    /// Applies the look for the chosen theme mode. Called every frame so that
    /// "Device mode" follows the system when it switches between light and dark.
    fn apply_look(&mut self, ctx: &egui::Context) {
        let look = theme::look_for(self.settings.theme, ctx.system_theme());
        if self.applied_look == Some(look) {
            return;
        }
        theme::apply(ctx, &look);
        self.applied_look = Some(look);
        if let Some(doc) = &mut self.document {
            doc.viewer.set_night(look.invert_pages);
        }
    }

    fn save_settings(&self) {
        if let Some(path) = &self.settings_path {
            // A failure to save only means the choices are not remembered.
            let _ = self.settings.save(path);
        }
    }

    /// Saves the graphics choice. The backend is picked at start-up, so the
    /// user is told to restart.
    fn set_graphics(&mut self, backend: GraphicsBackend) {
        if self.settings.graphics == backend {
            return;
        }
        self.settings.graphics = backend;
        self.save_settings();
        self.notice = Some(format!(
            "Graphics set to {}. Close and reopen Luxview for it to take effect.",
            backend.label()
        ));
    }

    fn set_theme(&mut self, mode: ThemeMode) {
        self.settings.theme = mode;
        self.save_settings();
    }

    /// Reads the list of screens again, at most once a second.
    fn refresh_monitors(&mut self) {
        if !self.monitors.is_empty() && self.monitors_checked.elapsed() < MONITOR_REFRESH {
            return;
        }
        self.monitors = monitors::enumerate();
        self.monitor_labels = self.monitors.iter().map(Monitor::label).collect();
        self.monitors_checked = Instant::now();
    }

    /// Chooses the screen for the slide show; `None` chooses automatically.
    /// A presentation in progress moves there at once.
    fn set_presentation_monitor(&mut self, monitor: Option<usize>) {
        self.settings.presentation_monitor = monitor;
        self.save_settings();
        if let Some(index) = monitor {
            self.move_audience(index);
        }
    }

    fn set_presenter_view(&mut self, on: bool) {
        self.settings.presenter_view = on;
        self.save_settings();
    }

    /// Moves the slide show to another screen during a presentation. The
    /// presenter view steps aside if it was on that screen.
    fn move_audience(&mut self, index: usize) {
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        if presentation.audience_monitor == Some(index) || index >= presentation.monitors.len() {
            return;
        }
        presentation.audience_monitor = Some(index);
        presentation.audience_placed = false;
        let console_monitor = monitors::choose_console_monitor(&presentation.monitors, index);
        match (&mut presentation.console, console_monitor) {
            (Some(console), Some(monitor)) if console.monitor != monitor => {
                console.monitor = monitor;
                console.placement = Placement::NeedsMove;
            }
            (Some(_), None) => presentation.console = None,
            _ => {}
        }
    }

    /// Opens `path`. On failure the current document stays and an error shows.
    fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // The worker repaints the UI whenever a page finishes rendering.
        let repaint = ctx.clone();
        match PdfWorker::open(path, move || repaint.request_repaint()) {
            Ok(worker) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{name} - Luxview")));
                let properties = build_rows(
                    &name,
                    worker.file_facts(),
                    worker.metadata(),
                    worker.page_sizes(),
                );
                let mut viewer = Viewer::new(worker);
                viewer.set_night(self.applied_look.is_some_and(|look| look.invert_pages));
                // Documents with sections open on that tab, like the Chrome viewer.
                self.sidebar_tab = if viewer.has_sections() {
                    SidebarTab::Sections
                } else {
                    SidebarTab::Thumbnails
                };
                self.find_bar.reset();
                self.show_properties = false;
                let sections_shown = viewer.has_sections();
                self.document = Some(OpenDocument {
                    name,
                    viewer,
                    sections_shown,
                    properties,
                });
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Starts the presentation at the page being read, on the projector if
    /// there is one, otherwise on the only screen.
    fn start_presentation(&mut self) {
        if self.presentation.is_some() {
            return;
        }
        let Some(doc) = &self.document else { return };
        if doc.viewer.page_count() == 0 {
            return;
        }
        let monitors = monitors::enumerate();
        let audience_monitor =
            monitors::choose_audience_monitor(&monitors, self.settings.presentation_monitor);
        // The presenter view needs a screen of its own, different from the audience's.
        let console = audience_monitor
            .filter(|_| self.settings.presenter_view)
            .and_then(|audience| monitors::choose_console_monitor(&monitors, audience))
            .map(|monitor| ConsoleWindow {
                monitor,
                placement: Placement::NeedsMove,
                state: ConsoleState::new(Instant::now()),
            });
        self.presentation = Some(Presentation {
            session: Session::new(doc.viewer.page_count(), doc.viewer.current_page()),
            monitors,
            audience_monitor,
            audience_placed: false,
            console,
        });
    }

    /// Ends the presentation and shows the slide it stopped on in the reader.
    fn stop_presentation(&mut self) {
        let Some(presentation) = self.presentation.take() else {
            return;
        };
        if let Some(doc) = &mut self.document {
            doc.viewer.go_to_page(presentation.session.current_page());
            doc.viewer.clear_audience();
        }
    }

    fn run_presentation_commands(&mut self, commands: Vec<Command>) {
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        let finished = commands
            .into_iter()
            .any(|command| presentation.session.apply(command) == Outcome::Finished);
        if finished {
            self.stop_presentation();
        }
    }

    /// The full-screen window the audience watches, in its own native window.
    fn show_audience(&mut self, ctx: &egui::Context) {
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        let Some(doc) = &mut self.document else { return };

        let mut builder = egui::ViewportBuilder::default()
            .with_title("Luxview - Audience")
            .with_icon(window_icon())
            .with_decorations(false)
            .with_inner_size([1280.0, 720.0]);
        if presentation.audience_monitor.is_none() {
            builder = builder.with_fullscreen(true);
        }

        let mut commands = Vec::new();
        let mut closed = false;
        let next_slide = presentation.session.current_page() + 1;
        ctx.show_viewport_immediate(self.audience_viewport, builder, |ui, _class| {
            if !presentation.audience_placed {
                presentation.audience_placed = true;
                if let Some(index) = presentation.audience_monitor {
                    // Full screen on the chosen monitor, without borders.
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::SetMonitor(index));
                }
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            let (keys, clicks, close) = ui.input(|i| {
                (
                    presentation_input::key_commands(i),
                    presentation_input::click_commands(i),
                    i.viewport().close_requested(),
                )
            });
            commands.extend(keys);
            commands.extend(clicks);
            closed = close;
            doc.viewer
                .audience_ui(ui, presentation.session.screen(), Some(next_slide));
        });

        if closed {
            self.stop_presentation();
        } else {
            self.run_presentation_commands(commands);
        }
    }

    /// The presenter view, in its own full-screen window on the speaker's screen.
    fn show_console(&mut self, ctx: &egui::Context) {
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        let Some(doc) = &mut self.document else { return };
        let Some(console) = &mut presentation.console else {
            return;
        };

        // An ordinary window, like PowerPoint's presenter view: title bar with
        // minimize, maximize and close, movable and resizable.
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("{} - Luxview Presenter View", doc.name))
            .with_icon(window_icon())
            .with_decorations(true)
            .with_resizable(true)
            .with_min_inner_size([placement::MIN_SIZE.0, placement::MIN_SIZE.1])
            .with_inner_size([1100.0, 680.0]);

        let mut events = Vec::new();
        let mut closed = false;
        ctx.show_viewport_immediate(self.console_viewport, builder, |ui, _class| {
            if console.placement != Placement::Done {
                // Move to the right screen first, then size to fit that screen.
                if let Some(monitor) = presentation.monitors.get(console.monitor) {
                    let ppp = ui.ctx().pixels_per_point();
                    let outer_min = ui
                        .input(|i| i.viewport().outer_rect)
                        .map(|rect| (rect.min.x, rect.min.y));
                    let (next, step) = placement::next_step(console.placement, monitor, outer_min, ppp);
                    console.placement = next;
                    match step {
                        Step::MoveTo(x, y) => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y))),
                        Step::Resize(w, h) => ui
                            .ctx()
                            .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h))),
                        Step::Wait | Step::Nothing => {}
                    }
                    ui.ctx().request_repaint();
                } else {
                    console.placement = Placement::Done;
                }
            }
            closed = ui.input(|i| i.viewport().close_requested());
            let info = ConsoleInfo {
                monitors: &presentation.monitors,
                audience_monitor: presentation.audience_monitor,
                now: Instant::now(),
            };
            events = console::show(ui, &mut console.state, &presentation.session, &mut doc.viewer, &info);
        });

        if closed {
            self.stop_presentation();
            return;
        }
        let mut commands = Vec::new();
        for event in events {
            match event {
                console::Event::Command(command) => commands.push(command),
                console::Event::SetAudienceMonitor(index) => self.set_presentation_monitor(Some(index)),
            }
        }
        self.run_presentation_commands(commands);
    }

    fn open_find(&mut self) {
        if let Some(doc) = &mut self.document {
            self.find_bar.open(&mut doc.viewer);
        }
    }

    fn close_find(&mut self) {
        if let Some(doc) = &mut self.document {
            self.find_bar.close(&mut doc.viewer);
        }
    }

    fn pick_and_open(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .pick_file();
        if let Some(path) = picked {
            self.open(ctx, path);
        }
    }

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Open => return self.pick_and_open(ctx),
            Action::Present => return self.start_presentation(),
            Action::SetPresentationMonitor(monitor) => return self.set_presentation_monitor(monitor),
            Action::SetPresenterView(on) => return self.set_presenter_view(on),
            Action::Search => {
                if self.find_bar.is_open() {
                    self.close_find();
                } else {
                    self.open_find();
                }
                return;
            }
            Action::SetTheme(mode) => return self.set_theme(mode),
            Action::SetAsDefault => return self.set_as_default(),
            Action::SetGraphics(backend) => return self.set_graphics(backend),
            Action::ShowProperties => {
                self.show_properties = self.document.is_some();
                return;
            }
            _ => {}
        }
        let Some(doc) = &mut self.document else { return };
        let viewer = &mut doc.viewer;
        let page = viewer.current_page();
        match action {
            Action::PrevPage => viewer.go_to_page(page.saturating_sub(1)),
            Action::NextPage => viewer.go_to_page(page + 1),
            Action::GoToPage(p) => viewer.go_to_page(p),
            Action::ZoomIn => viewer.zoom_in(),
            Action::ZoomOut => viewer.zoom_out(),
            Action::ToggleFit => viewer.toggle_fit(),
            Action::Rotate => viewer.rotate_clockwise(),
            Action::Open
            | Action::Search
            | Action::SetTheme(_)
            | Action::ShowProperties
            | Action::Present
            | Action::SetPresentationMonitor(_)
            | Action::SetPresenterView(_)
            | Action::SetAsDefault
            | Action::SetGraphics(_) => {}
        }
    }

    /// Registers Luxview for PDF files, then opens Windows' default apps page,
    /// where the user makes the final choice (Windows does not allow a program
    /// to claim the default by itself).
    fn set_as_default(&mut self) {
        #[cfg(windows)]
        {
            let result = std::env::current_exe()
                .and_then(|exe| crate::registration::register(&exe))
                .and_then(|()| crate::registration::open_default_apps_settings());
            self.notice = Some(match result {
                Ok(()) => "Luxview is registered. In the Settings window that just opened, choose Luxview for .pdf files.".to_owned(),
                Err(error) => format!("Could not register Luxview: {error}"),
            });
        }
    }

    /// A short message from the last action, shown until dismissed.
    fn notice_window(&mut self, ctx: &egui::Context) {
        let Some(message) = self.notice.clone() else { return };
        let mut dismissed = false;
        egui::Window::new("Luxview")
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(message);
                ui.add_space(8.0);
                if ui.button("OK").clicked() {
                    dismissed = true;
                }
            });
        if dismissed {
            self.notice = None;
        }
    }

    /// Opens the first PDF dropped onto the window.
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        if self.presentation.is_some() {
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.into_iter().find(|p| is_pdf(p)) {
            self.open(ctx, path);
        }
    }

    /// Keyboard shortcuts. Skipped while a text box (the page number) has focus.
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};

        // While presenting, the keys of this window run the show too.
        if self.presentation.is_some() {
            let commands = ctx.input(presentation_input::key_commands);
            self.run_presentation_commands(commands);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            self.start_presentation();
            return;
        }

        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.apply(ctx, Action::Open);
        }
        // Find shortcuts work even while the find box has the keyboard.
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.open_find();
        }
        // Esc closes the dialog first, then the find bar.
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.show_properties {
                self.show_properties = false;
            } else if self.find_bar.is_open() {
                self.close_find();
            }
        }
        let (find_next, find_previous) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::F3),
                i.consume_key(Modifiers::SHIFT, Key::F3),
            )
        });
        if let Some(doc) = &mut self.document {
            if find_next {
                doc.viewer.search_next();
            }
            if find_previous {
                doc.viewer.search_previous();
            }
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let Some(doc) = &mut self.document else { return };
        let viewer = &mut doc.viewer;

        let (zoom_in, zoom_out, reset, fit_w, fit_p, rotate, next, prev, first, last) =
            ctx.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::Equals)
                        || i.consume_key(Modifiers::COMMAND, Key::Plus),
                    i.consume_key(Modifiers::COMMAND, Key::Minus),
                    i.consume_key(Modifiers::COMMAND, Key::Num0),
                    i.consume_key(Modifiers::NONE, Key::W),
                    i.consume_key(Modifiers::NONE, Key::P),
                    i.consume_key(Modifiers::NONE, Key::R),
                    i.consume_key(Modifiers::NONE, Key::PageDown),
                    i.consume_key(Modifiers::NONE, Key::PageUp),
                    i.consume_key(Modifiers::NONE, Key::Home),
                    i.consume_key(Modifiers::NONE, Key::End),
                )
            });
        let page = viewer.current_page();
        if zoom_in {
            viewer.zoom_in();
        }
        if zoom_out {
            viewer.zoom_out();
        }
        if reset {
            viewer.set_zoom_percent(100.0);
        }
        if fit_w {
            viewer.fit_width();
        }
        if fit_p {
            viewer.fit_page();
        }
        if rotate {
            viewer.rotate_clockwise();
        }
        if next {
            viewer.go_to_page(page + 1);
        }
        if prev {
            viewer.go_to_page(page.saturating_sub(1));
        }
        if first {
            viewer.go_to_page(0);
        }
        if last {
            viewer.go_to_page(usize::MAX);
        }
    }

    fn empty_state(&mut self, ui: &mut egui::Ui) {
        let mut open = false;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 70.0).max(20.0));
            ui.heading("Luxview");
            ui.add_space(8.0);
            ui.label("Open a PDF to start reading.");
            ui.add_space(12.0);
            if ui.button("Open file...  (Ctrl+O)").clicked() {
                open = true;
            }
            ui.add_space(8.0);
            ui.label("You can also drop a PDF anywhere in this window.");
        });
        if open {
            self.pick_and_open(ui.ctx());
        }
    }

    /// The "Document properties" dialog.
    fn properties_window(&mut self, ctx: &egui::Context) {
        let Some(doc) = &self.document else {
            self.show_properties = false;
            return;
        };
        let muted = palette(ctx).text_muted;
        let mut open = self.show_properties;
        egui::Window::new("Document properties")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                for (index, group) in doc.properties.iter().enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    egui::Grid::new(("luxview-properties", index))
                        .num_columns(2)
                        .spacing([24.0, 8.0])
                        .show(ui, |ui| {
                            for (label, value) in group {
                                ui.label(egui::RichText::new(label).color(muted));
                                ui.label(value);
                                ui.end_row();
                            }
                        });
                }
            });
        self.show_properties = open;
    }

    /// Dims the window and shows a hint while a file is dragged over it.
    fn paint_drop_hint(&self, ctx: &egui::Context) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let painter = ctx.layer_painter(self.drop_layer);
        let rect = ctx.content_rect();
        painter.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(160));
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Drop a PDF to open it",
            egui::FontId::proportional(24.0),
            egui::Color32::WHITE,
        );
    }
}

impl eframe::App for LuxviewApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_look(&ctx);
        self.refresh_monitors();
        self.handle_dropped_files(&ctx);
        self.handle_shortcuts(&ctx);
        let colors = palette(&ctx);

        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(colors.window))
            .show(ui, |ui| {
                let theme = self.settings.theme;
                // A saved monitor that is no longer connected counts as "Automatic".
                let presentation = PresentationOptions {
                    monitors: &self.monitor_labels,
                    monitor: self
                        .settings
                        .presentation_monitor
                        .filter(|&index| index < self.monitors.len()),
                    presenter_view: self.settings.presenter_view,
                    can_use_presenter_view: monitors::can_use_presenter_view(&self.monitors),
                };
                let info = match &self.document {
                    Some(doc) => ToolbarInfo {
                        title: &doc.name,
                        has_document: true,
                        page: doc.viewer.current_page(),
                        page_count: doc.viewer.page_count(),
                        zoom_percent: doc.viewer.zoom_percent(),
                        fit_is_width: doc.viewer.is_fit_width(),
                        theme,
                        graphics: self.settings.graphics,
                        presentation,
                    },
                    None => ToolbarInfo {
                        title: "",
                        has_document: false,
                        page: 0,
                        page_count: 0,
                        zoom_percent: 100.0,
                        fit_is_width: true,
                        theme,
                        graphics: self.settings.graphics,
                        presentation,
                    },
                };
                actions = self.toolbar.show(ui, &info);

                if let Some(error) = &self.error {
                    ui.add_space(6.0);
                    ui.colored_label(colors.error, error);
                }
                let area = ui.available_rect_before_wrap();
                match &mut self.document {
                    Some(doc) => {
                        let sidebar_width = if self.sidebar_open { sidebar::WIDTH } else { 0.0 };
                        if self.sidebar_open {
                            let rect = egui::Rect::from_min_size(
                                area.min,
                                egui::vec2(sidebar_width, area.height()),
                            );
                            let builder = egui::UiBuilder::new()
                                .id_salt("luxview-sidebar")
                                .max_rect(rect);
                            ui.scope_builder(builder, |ui| {
                                ui.painter().rect_filled(rect, 0.0, colors.sidebar);
                                let has_sections = doc.viewer.has_sections();
                                if !has_sections {
                                    self.sidebar_tab = SidebarTab::Thumbnails;
                                } else if !doc.sections_shown {
                                    // Sections found after opening: show them once.
                                    doc.sections_shown = true;
                                    self.sidebar_tab = SidebarTab::Sections;
                                }
                                let header = sidebar::header(
                                    ui,
                                    self.sidebar_tab,
                                    has_sections,
                                    doc.viewer.sections_all_expanded(),
                                );
                                if let Some(tab) = header.select {
                                    self.sidebar_tab = tab;
                                }
                                if header.toggle_all {
                                    doc.viewer.toggle_all_sections();
                                }
                                match self.sidebar_tab {
                                    SidebarTab::Sections => doc.viewer.sections_ui(ui),
                                    SidebarTab::Thumbnails => doc.viewer.sidebar_ui(ui),
                                }
                            });
                        }
                        let main = egui::Rect::from_min_max(
                            egui::pos2(area.min.x + sidebar_width, area.min.y),
                            area.max,
                        );
                        let builder = egui::UiBuilder::new()
                            .id_salt("luxview-main")
                            .max_rect(main);
                        ui.scope_builder(builder, |ui| {
                            doc.viewer.ui(ui);
                        });
                        if self.find_bar.is_open() {
                            self.find_bar.show(ui, main, &mut doc.viewer);
                        }
                        let handle = sidebar::handle_rect(area, sidebar_width);
                        if sidebar::toggle_handle(
                            ui,
                            self.sidebar_handle_id,
                            handle,
                            self.sidebar_open,
                        ) {
                            self.sidebar_open = !self.sidebar_open;
                        }
                    }
                    None => self.empty_state(ui),
                }
            });

        for action in actions {
            self.apply(&ctx, action);
        }
        if self.show_properties {
            self.properties_window(&ctx);
        }
        self.notice_window(&ctx);
        self.show_audience(&ctx);
        self.show_console(&ctx);
        self.paint_drop_hint(&ctx);
    }
}
