//! The top bar: file name, page navigation, zoom, fit, rotate and open.

use super::icons::{BUTTON_SIZE, Icon, icon_button};
use super::menu::{menu_caption, menu_item};
use super::page_input::parse_page_input;
use super::theme::palette;
use crate::settings::{GraphicsBackend, ThemeMode};
use eframe::egui::{
    self, Align, Id, Label, Layout, Popup, Rect, RichText, Sense, TextEdit, Ui, UiBuilder, pos2,
    vec2,
};

pub const HEIGHT: f32 = 44.0;
/// Width reserved for the centred group of controls.
const CENTRE_WIDTH: f32 = 400.0;

/// What the toolbar needs to know to draw itself.
pub struct ToolbarInfo<'a> {
    pub title: &'a str,
    pub has_document: bool,
    /// Zero-based current page.
    pub page: usize,
    pub page_count: usize,
    pub zoom_percent: f32,
    /// True when the document is in "fit to width" mode, so the fit button
    /// offers "fit to page" next, and the other way round.
    pub fit_is_width: bool,
    /// The chosen theme mode, ticked in the menu.
    pub theme: ThemeMode,
    /// The chosen graphics backend, ticked in the menu.
    pub graphics: GraphicsBackend,
    pub presentation: PresentationOptions<'a>,
}

/// The choices offered before a presentation starts.
#[derive(Debug, Clone, Copy)]
pub struct PresentationOptions<'a> {
    /// A description of each monitor, in the system's order.
    pub monitors: &'a [String],
    /// The chosen monitor; `None` is "Automatic".
    pub monitor: Option<usize>,
    pub presenter_view: bool,
    /// False with a single monitor, where a presenter view cannot be shown.
    pub can_use_presenter_view: bool,
}

/// What the user asked for with the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    PrevPage,
    NextPage,
    /// Zero-based page index.
    GoToPage(usize),
    ZoomIn,
    ZoomOut,
    ToggleFit,
    Rotate,
    /// Show or hide the find bar.
    Search,
    ShowProperties,
    SetTheme(ThemeMode),
    /// Start the presentation.
    Present,
    /// The monitor for the slide show; `None` chooses automatically.
    SetPresentationMonitor(Option<usize>),
    SetPresenterView(bool),
    /// Register Luxview as a PDF reader and open Windows' default apps page.
    SetAsDefault,
    /// Takes effect the next time Luxview starts.
    SetGraphics(GraphicsBackend),
}

pub struct ToolbarState {
    page_text: String,
    page_input_id: Id,
}

impl Default for ToolbarState {
    fn default() -> Self {
        Self {
            page_text: String::new(),
            page_input_id: Id::unique("luxview-page-input"),
        }
    }
}

impl ToolbarState {
    /// Draws the bar across the full width and returns the requested actions.
    pub fn show(&mut self, ui: &mut Ui, info: &ToolbarInfo<'_>) -> Vec<Action> {
        let mut actions = Vec::new();
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let colors = palette(ui.ctx());
        ui.painter().rect_filled(bar, 0.0, colors.window);

        // Left: file name, only when there is room beside the centre group.
        let title_width = (bar.width() - CENTRE_WIDTH) / 2.0 - 24.0;
        if title_width > 60.0 {
            let rect = Rect::from_min_size(bar.min + vec2(16.0, 0.0), vec2(title_width, HEIGHT));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add(Label::new(RichText::new(info.title).color(colors.text)).truncate());
                },
            );
        }

        // Centre: navigation, zoom, fit and rotate.
        let centre = Rect::from_center_size(bar.center(), vec2(CENTRE_WIDTH.min(bar.width()), HEIGHT));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(centre)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| self.centre_group(ui, info, &mut actions),
        );

        // Right: menu, open file, search and present.
        let right = Rect::from_min_max(
            pos2(bar.max.x - 12.0 - 5.0 * BUTTON_SIZE - 16.0, bar.min.y),
            pos2(bar.max.x - 12.0, bar.max.y),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(right)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                let more = icon_button(ui, Icon::More, "More options", true);
                Popup::menu(&more).show(|ui| menu_contents(ui, info, &mut actions));
                if icon_button(ui, Icon::Open, "Open file (Ctrl+O)", true).clicked() {
                    actions.push(Action::Open);
                }
                if icon_button(ui, Icon::Search, "Find in document (Ctrl+F)", info.has_document)
                    .clicked()
                {
                    actions.push(Action::Search);
                }
                // In right-to-left order the arrow comes first, so it ends up
                // on the right of the play button.
                let options = icon_button(
                    ui,
                    Icon::ChevronDown,
                    "Presentation options: monitor and presenter view",
                    info.has_document,
                );
                Popup::menu(&options).show(|ui| presentation_menu(ui, &info.presentation, &mut actions));
                if icon_button(ui, Icon::Play, "Present (F5)", info.has_document).clicked() {
                    actions.push(Action::Present);
                }
            },
        );

        actions
    }

    fn centre_group(&mut self, ui: &mut Ui, info: &ToolbarInfo<'_>, actions: &mut Vec<Action>) {
        let doc = info.has_document;
        let has_prev = doc && info.page > 0;
        let has_next = doc && info.page + 1 < info.page_count;
        ui.spacing_mut().item_spacing.x = 4.0;

        if icon_button(ui, Icon::ChevronLeft, "Previous page", has_prev).clicked() {
            actions.push(Action::PrevPage);
        }
        self.page_box(ui, info, actions);
        if icon_button(ui, Icon::ChevronRight, "Next page", has_next).clicked() {
            actions.push(Action::NextPage);
        }

        separator(ui);

        if icon_button(ui, Icon::Minus, "Zoom out (Ctrl+-)", doc).clicked() {
            actions.push(Action::ZoomOut);
        }
        let zoom_text = if doc {
            format!("{:.0}%", info.zoom_percent)
        } else {
            String::new()
        };
        ui.add_sized(
            [48.0, BUTTON_SIZE],
            Label::new(RichText::new(zoom_text).color(palette(ui.ctx()).text)),
        );
        if icon_button(ui, Icon::Plus, "Zoom in (Ctrl++)", doc).clicked() {
            actions.push(Action::ZoomIn);
        }

        separator(ui);

        let (fit_icon, fit_tip) = if info.fit_is_width {
            (Icon::FitPage, "Fit to page (P)")
        } else {
            (Icon::FitWidth, "Fit to width (W)")
        };
        if icon_button(ui, fit_icon, fit_tip, doc).clicked() {
            actions.push(Action::ToggleFit);
        }
        if icon_button(ui, Icon::Rotate, "Rotate clockwise (R)", doc).clicked() {
            actions.push(Action::Rotate);
        }
    }

    /// The editable "page / total" box.
    fn page_box(&mut self, ui: &mut Ui, info: &ToolbarInfo<'_>, actions: &mut Vec<Action>) {
        let id = self.page_input_id;
        let focused = ui.memory(|m| m.has_focus(id));
        if !focused {
            self.page_text = if info.has_document {
                (info.page + 1).to_string()
            } else {
                String::new()
            };
        }

        let response = ui.add_enabled(
            info.has_document,
            TextEdit::singleline(&mut self.page_text)
                .id(id)
                .desired_width(34.0)
                .align(egui::Align2::CENTER_CENTER),
        );
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(page) = parse_page_input(&self.page_text, info.page_count) {
                actions.push(Action::GoToPage(page));
            }
        }

        let total = if info.has_document {
            format!("/ {}", info.page_count)
        } else {
            String::new()
        };
        ui.label(RichText::new(total).color(palette(ui.ctx()).text_muted));
    }
}

/// What the ⋮ menu offers: the document's properties and the theme modes.
fn menu_contents(ui: &mut Ui, info: &ToolbarInfo<'_>, actions: &mut Vec<Action>) {
    ui.set_min_width(220.0);
    if menu_item(ui, "Document properties", false, info.has_document).clicked() {
        actions.push(Action::ShowProperties);
    }
    ui.separator();
    for mode in ThemeMode::ALL {
        if menu_item(ui, mode.label(), mode == info.theme, true).clicked() {
            actions.push(Action::SetTheme(mode));
        }
    }
    ui.separator();
    menu_caption(ui, "Graphics (restart to apply)");
    for backend in GraphicsBackend::ALL {
        if menu_item(ui, backend.label(), backend == info.graphics, true).clicked() {
            actions.push(Action::SetGraphics(backend));
        }
    }
    #[cfg(windows)]
    {
        ui.separator();
        if menu_item(ui, "Set as default PDF viewer", false, true).clicked() {
            actions.push(Action::SetAsDefault);
        }
    }
}

/// What the ▾ next to the play button offers, like PowerPoint's "Monitors"
/// group: where the slide show appears and whether to use the presenter view.
pub fn presentation_menu(ui: &mut Ui, options: &PresentationOptions<'_>, actions: &mut Vec<Action>) {
    ui.set_min_width(260.0);
    menu_caption(ui, "Show slide show on");
    if menu_item(ui, "Automatic", options.monitor.is_none(), true).clicked() {
        actions.push(Action::SetPresentationMonitor(None));
    }
    for (index, label) in options.monitors.iter().enumerate() {
        if menu_item(ui, label, options.monitor == Some(index), true).clicked() {
            actions.push(Action::SetPresentationMonitor(Some(index)));
        }
    }
    ui.separator();
    let tip = "The presenter view needs a second monitor";
    let row = menu_item(
        ui,
        "Use presenter view",
        options.presenter_view && options.can_use_presenter_view,
        options.can_use_presenter_view,
    );
    if row.clicked() {
        actions.push(Action::SetPresenterView(!options.presenter_view));
    }
    if !options.can_use_presenter_view {
        row.on_hover_text(tip);
    }
}

fn separator(ui: &mut Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette(ui.ctx()).divider);
    ui.add_space(6.0);
}
