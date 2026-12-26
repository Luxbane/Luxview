//! Toolbar icons drawn with egui shapes, so they do not depend on any font.

use super::theme::palette;
use eframe::egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Open,
    ChevronLeft,
    ChevronRight,
    Minus,
    Plus,
    FitWidth,
    FitPage,
    Rotate,
    /// A bulleted list: the sections tab.
    Sections,
    /// A sheet of paper: the thumbnails tab.
    Pages,
    ExpandAll,
    CollapseAll,
    Search,
    ChevronUp,
    ChevronDown,
    Close,
    /// Three dots, one above the other: the menu button.
    More,
    /// A filled triangle pointing right: start the presentation.
    Play,
    /// Two bars: pause the timer.
    Pause,
    /// Four squares: all slides.
    Grid,
    /// A screen on a stand: display settings.
    Monitor,
    /// A solid screen: black out the audience screen.
    BlackScreen,
    /// An arrow pointing left: back.
    ArrowLeft,
}

pub const BUTTON_SIZE: f32 = 32.0;

/// A round, icon-only button. Disabled buttons are drawn dim and ignore clicks.
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(BUTTON_SIZE, BUTTON_SIZE), sense);
    if ui.is_rect_visible(rect) {
        let palette = palette(ui.ctx());
        let painter = ui.painter();
        if enabled && response.is_pointer_button_down_on() {
            painter.circle_filled(rect.center(), BUTTON_SIZE / 2.0, palette.pressed);
        } else if enabled && response.hovered() {
            painter.circle_filled(rect.center(), BUTTON_SIZE / 2.0, palette.hover);
        }
        let color = if enabled { palette.icon } else { palette.icon_disabled };
        draw(painter, icon, rect.center(), color);
    }
    response.on_hover_text(tooltip)
}

fn line(painter: &Painter, points: &[Pos2], stroke: Stroke) {
    painter.add(Shape::line(points.to_vec(), stroke));
}

/// Draws `icon` centred on `center`, for buttons that are painted by hand.
pub fn paint(painter: &Painter, icon: Icon, center: Pos2, color: Color32) {
    draw(painter, icon, center, color);
}

fn draw(painter: &Painter, icon: Icon, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    let p = |x: f32, y: f32| c + vec2(x, y);
    match icon {
        Icon::ChevronLeft => line(painter, &[p(3.0, -6.0), p(-3.0, 0.0), p(3.0, 6.0)], stroke),
        Icon::ChevronRight => line(painter, &[p(-3.0, -6.0), p(3.0, 0.0), p(-3.0, 6.0)], stroke),
        Icon::Minus => line(painter, &[p(-7.0, 0.0), p(7.0, 0.0)], stroke),
        Icon::Plus => {
            line(painter, &[p(-7.0, 0.0), p(7.0, 0.0)], stroke);
            line(painter, &[p(0.0, -7.0), p(0.0, 7.0)], stroke);
        }
        Icon::Open => line(
            painter,
            &[
                p(-8.0, -5.0),
                p(-8.0, 6.0),
                p(8.0, 6.0),
                p(8.0, -3.0),
                p(1.0, -3.0),
                p(-1.0, -5.0),
                p(-8.0, -5.0),
            ],
            stroke,
        ),
        Icon::FitWidth => {
            line(painter, &[p(-8.0, -6.0), p(-8.0, 6.0)], stroke);
            line(painter, &[p(8.0, -6.0), p(8.0, 6.0)], stroke);
            line(painter, &[p(-5.0, 0.0), p(5.0, 0.0)], stroke);
            line(painter, &[p(-2.0, -3.0), p(-5.0, 0.0), p(-2.0, 3.0)], stroke);
            line(painter, &[p(2.0, -3.0), p(5.0, 0.0), p(2.0, 3.0)], stroke);
        }
        Icon::FitPage => {
            line(painter, &[p(-8.0, -2.0), p(-8.0, -8.0), p(-2.0, -8.0)], stroke);
            line(painter, &[p(2.0, -8.0), p(8.0, -8.0), p(8.0, -2.0)], stroke);
            line(painter, &[p(-8.0, 2.0), p(-8.0, 8.0), p(-2.0, 8.0)], stroke);
            line(painter, &[p(2.0, 8.0), p(8.0, 8.0), p(8.0, 2.0)], stroke);
        }
        Icon::Sections => {
            for y in [-5.0, 0.0, 5.0] {
                painter.circle_filled(p(-7.0, y), 1.4, color);
                line(painter, &[p(-3.0, y), p(8.0, y)], stroke);
            }
        }
        Icon::Pages => {
            line(
                painter,
                &[
                    p(-6.0, -8.0),
                    p(2.0, -8.0),
                    p(6.0, -4.0),
                    p(6.0, 8.0),
                    p(-6.0, 8.0),
                    p(-6.0, -8.0),
                ],
                stroke,
            );
            line(painter, &[p(2.0, -8.0), p(2.0, -4.0), p(6.0, -4.0)], stroke);
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(-5.0, -6.0), p(-1.5, 6.0)), 1.0, color);
            painter.rect_filled(Rect::from_min_max(p(1.5, -6.0), p(5.0, 6.0)), 1.0, color);
        }
        Icon::Grid => {
            for (x, y) in [(-7.0, -7.0), (1.0, -7.0), (-7.0, 1.0), (1.0, 1.0)] {
                painter.rect_stroke(
                    Rect::from_min_max(p(x, y), p(x + 6.0, y + 6.0)),
                    1.0,
                    stroke,
                    StrokeKind::Inside,
                );
            }
        }
        Icon::Monitor => {
            painter.rect_stroke(
                Rect::from_min_max(p(-8.0, -7.0), p(8.0, 3.0)),
                1.5,
                stroke,
                StrokeKind::Inside,
            );
            line(painter, &[p(0.0, 3.0), p(0.0, 7.0)], stroke);
            line(painter, &[p(-4.0, 7.0), p(4.0, 7.0)], stroke);
        }
        Icon::BlackScreen => {
            painter.rect_filled(Rect::from_min_max(p(-8.0, -6.0), p(8.0, 5.0)), 1.5, color);
            line(painter, &[p(-3.0, 8.0), p(3.0, 8.0)], stroke);
        }
        Icon::ArrowLeft => {
            line(painter, &[p(7.0, 0.0), p(-7.0, 0.0)], stroke);
            line(painter, &[p(-2.0, -5.0), p(-7.0, 0.0), p(-2.0, 5.0)], stroke);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(-4.0, -7.0), p(-4.0, 7.0), p(7.0, 0.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::More => {
            for y in [-6.0, 0.0, 6.0] {
                painter.circle_filled(p(0.0, y), 1.7, color);
            }
        }
        Icon::Search => {
            painter.circle_stroke(p(-2.0, -2.0), 5.5, stroke);
            line(painter, &[p(2.0, 2.0), p(7.5, 7.5)], stroke);
        }
        Icon::ChevronUp => line(painter, &[p(-6.0, 3.0), p(0.0, -3.0), p(6.0, 3.0)], stroke),
        Icon::ChevronDown => line(painter, &[p(-6.0, -3.0), p(0.0, 3.0), p(6.0, -3.0)], stroke),
        Icon::Close => {
            line(painter, &[p(-5.0, -5.0), p(5.0, 5.0)], stroke);
            line(painter, &[p(-5.0, 5.0), p(5.0, -5.0)], stroke);
        }
        Icon::ExpandAll => {
            line(painter, &[p(-5.0, -6.0), p(0.0, -1.0), p(5.0, -6.0)], stroke);
            line(painter, &[p(-5.0, 0.0), p(0.0, 5.0), p(5.0, 0.0)], stroke);
        }
        Icon::CollapseAll => {
            line(painter, &[p(-5.0, 6.0), p(0.0, 1.0), p(5.0, 6.0)], stroke);
            line(painter, &[p(-5.0, 0.0), p(0.0, -5.0), p(5.0, 0.0)], stroke);
        }
        Icon::Rotate => {
            // Three quarters of a circle drawn clockwise, ending in an arrow head.
            let radius = 6.5;
            let start = -1.2f32;
            let sweep = 4.9f32;
            let steps = 24;
            let arc: Vec<Pos2> = (0..=steps)
                .map(|i| {
                    let a = start + sweep * i as f32 / steps as f32;
                    p(radius * a.cos(), radius * a.sin())
                })
                .collect();
            line(painter, &arc, stroke);
            let end = start + sweep;
            let tip = p(radius * end.cos(), radius * end.sin());
            let tangent = vec2(-end.sin(), end.cos());
            let normal = vec2(end.cos(), end.sin());
            let tip = tip + tangent * 2.0;
            line(
                painter,
                &[tip - tangent * 5.0 + normal * 3.5, tip, tip - tangent * 5.0 - normal * 3.5],
                stroke,
            );
        }
    }
}
