//! Colours for the light, dark and night looks, and how a theme mode turns
//! into one of them.

use crate::settings::ThemeMode;
use eframe::egui::{self, Color32, Context, Id};

/// Every colour the interface draws with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Window and toolbar background.
    pub window: Color32,
    pub sidebar: Color32,
    /// The area around the pages.
    pub page_area: Color32,
    pub text: Color32,
    /// Text that must stand out: the section being read.
    pub text_strong: Color32,
    pub text_muted: Color32,
    pub icon: Color32,
    pub icon_disabled: Color32,
    pub divider: Color32,
    /// Highlights: current thumbnail, selected tab, current section.
    pub accent: Color32,
    /// Overlay drawn on hovered rows and buttons.
    pub hover: Color32,
    /// Overlay drawn on pressed buttons.
    pub pressed: Color32,
    /// Overlay drawn on the row of the current section.
    pub current_row: Color32,
    /// Panels that float above the page: find bar, sidebar handle, menus.
    pub raised: Color32,
    pub raised_hover: Color32,
    pub raised_border: Color32,
    /// Shown in place of a thumbnail that has not rendered yet.
    pub thumbnail_placeholder: Color32,
    pub error: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            window: Color32::from_rgb(32, 33, 36),
            sidebar: Color32::from_rgb(41, 42, 45),
            page_area: Color32::from_rgb(82, 86, 89),
            text: Color32::from_rgb(218, 220, 224),
            text_strong: Color32::WHITE,
            text_muted: Color32::from_rgb(154, 160, 166),
            icon: Color32::from_rgb(232, 234, 237),
            icon_disabled: Color32::from_rgb(105, 109, 114),
            divider: Color32::from_rgb(63, 65, 69),
            accent: Color32::from_rgb(138, 180, 248),
            hover: Color32::from_white_alpha(28),
            pressed: Color32::from_white_alpha(50),
            current_row: Color32::from_white_alpha(10),
            raised: Color32::from_rgb(50, 52, 56),
            raised_hover: Color32::from_rgb(72, 75, 80),
            raised_border: Color32::from_rgb(78, 81, 86),
            thumbnail_placeholder: Color32::from_rgb(232, 234, 237),
            error: Color32::from_rgb(242, 139, 130),
        }
    }

    pub fn light() -> Self {
        Self {
            window: Color32::from_rgb(248, 249, 250),
            sidebar: Color32::from_rgb(241, 243, 244),
            page_area: Color32::from_rgb(218, 220, 224),
            text: Color32::from_rgb(60, 64, 67),
            text_strong: Color32::BLACK,
            text_muted: Color32::from_rgb(95, 99, 104),
            icon: Color32::from_rgb(60, 64, 67),
            icon_disabled: Color32::from_rgb(189, 193, 198),
            divider: Color32::from_rgb(218, 220, 224),
            accent: Color32::from_rgb(26, 115, 232),
            hover: Color32::from_black_alpha(18),
            pressed: Color32::from_black_alpha(36),
            current_row: Color32::from_black_alpha(10),
            raised: Color32::WHITE,
            raised_hover: Color32::from_rgb(232, 234, 237),
            raised_border: Color32::from_rgb(218, 220, 224),
            thumbnail_placeholder: Color32::WHITE,
            error: Color32::from_rgb(217, 48, 37),
        }
    }

    /// The dark palette with a darker area around the pages, which are inverted.
    pub fn night() -> Self {
        Self {
            page_area: Color32::from_rgb(32, 33, 36),
            window: Color32::from_rgb(24, 25, 28),
            sidebar: Color32::from_rgb(32, 33, 36),
            thumbnail_placeholder: Color32::from_rgb(60, 62, 66),
            ..Self::dark()
        }
    }
}

/// A resolved look: colours, egui's own theme for its widgets, and whether the
/// page images are inverted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub palette: Palette,
    pub theme: egui::Theme,
    pub invert_pages: bool,
}

/// Turns a theme mode into a look. `system` is the operating system's theme,
/// used only by [`ThemeMode::Device`]; with no answer, dark is assumed.
pub fn look_for(mode: ThemeMode, system: Option<egui::Theme>) -> Look {
    let light = Look {
        palette: Palette::light(),
        theme: egui::Theme::Light,
        invert_pages: false,
    };
    let dark = Look {
        palette: Palette::dark(),
        theme: egui::Theme::Dark,
        invert_pages: false,
    };
    match mode {
        ThemeMode::Light => light,
        ThemeMode::Dark => dark,
        ThemeMode::Night => Look {
            palette: Palette::night(),
            invert_pages: true,
            ..dark
        },
        ThemeMode::Device => match system {
            Some(egui::Theme::Light) => light,
            _ => dark,
        },
    }
}

fn palette_id() -> Id {
    Id::unique("luxview-palette")
}

/// Makes `look` the active one for everything drawn from now on.
pub fn apply(ctx: &Context, look: &Look) {
    ctx.set_theme(match look.theme {
        egui::Theme::Dark => egui::ThemePreference::Dark,
        egui::Theme::Light => egui::ThemePreference::Light,
    });
    ctx.data_mut(|data| data.insert_temp(palette_id(), look.palette));
}

/// The palette of the active look (dark before any look is applied).
pub fn palette(ctx: &Context) -> Palette {
    ctx.data(|data| data.get_temp::<Palette>(palette_id()))
        .unwrap_or_else(Palette::dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brightness(c: Color32) -> i32 {
        (c.r() as i32 * 299 + c.g() as i32 * 587 + c.b() as i32 * 114) / 1000
    }

    #[test]
    fn fixed_modes_ignore_the_system_theme() {
        for system in [None, Some(egui::Theme::Light), Some(egui::Theme::Dark)] {
            assert_eq!(look_for(ThemeMode::Light, system).theme, egui::Theme::Light);
            assert_eq!(look_for(ThemeMode::Dark, system).theme, egui::Theme::Dark);
            assert_eq!(look_for(ThemeMode::Night, system).theme, egui::Theme::Dark);
        }
    }

    #[test]
    fn device_mode_follows_the_system_and_defaults_to_dark() {
        assert_eq!(look_for(ThemeMode::Device, Some(egui::Theme::Light)).theme, egui::Theme::Light);
        assert_eq!(look_for(ThemeMode::Device, Some(egui::Theme::Dark)).theme, egui::Theme::Dark);
        assert_eq!(look_for(ThemeMode::Device, None).theme, egui::Theme::Dark);
    }

    #[test]
    fn only_night_mode_inverts_the_pages() {
        for mode in ThemeMode::ALL {
            let inverted = look_for(mode, Some(egui::Theme::Dark)).invert_pages;
            assert_eq!(inverted, mode == ThemeMode::Night, "{mode:?}");
        }
        assert!(!look_for(ThemeMode::Device, Some(egui::Theme::Light)).invert_pages);
    }

    #[test]
    fn dark_and_light_palettes_are_actually_dark_and_light() {
        assert!(brightness(Palette::dark().window) < 80);
        assert!(brightness(Palette::light().window) > 200);
        assert!(brightness(Palette::night().window) < 80);
    }

    #[test]
    fn text_contrasts_with_the_background_in_every_palette() {
        for palette in [Palette::dark(), Palette::light(), Palette::night()] {
            for background in [palette.window, palette.sidebar] {
                assert!(
                    (brightness(palette.text) - brightness(background)).abs() >= 100,
                    "text on {background:?}"
                );
                assert!(
                    (brightness(palette.icon) - brightness(background)).abs() >= 100,
                    "icon on {background:?}"
                );
            }
        }
    }

    #[test]
    fn night_is_darker_around_the_pages_than_plain_dark() {
        assert!(brightness(Palette::night().page_area) < brightness(Palette::dark().page_area));
    }
}
