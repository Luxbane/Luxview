//! User settings, saved as JSON in `%APPDATA%\Luxview\settings.json`.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// How the window and pages look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the system's light or dark setting.
    #[default]
    Device,
    Light,
    Dark,
    /// Dark window and inverted page colours.
    Night,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 4] = [
        ThemeMode::Device,
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::Night,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Device => "Device mode",
            ThemeMode::Light => "Light mode",
            ThemeMode::Dark => "Dark mode",
            ThemeMode::Night => "Night mode",
        }
    }
}

/// How Luxview talks to the graphics card. Chosen before the window opens, so
/// a change takes effect the next time Luxview starts. It does not change how
/// sharp the PDF looks: pages are drawn by PDFium on the processor either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphicsBackend {
    /// OpenGL, then DirectX 12 if OpenGL is unavailable.
    #[default]
    Auto,
    OpenGl,
    /// DirectX 12, then OpenGL if DirectX 12 is unavailable.
    Dx12,
}

impl GraphicsBackend {
    pub const ALL: [GraphicsBackend; 3] = [
        GraphicsBackend::Auto,
        GraphicsBackend::OpenGl,
        GraphicsBackend::Dx12,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GraphicsBackend::Auto => "Automatic (recommended)",
            GraphicsBackend::OpenGl => "OpenGL",
            GraphicsBackend::Dx12 => "DirectX 12",
        }
    }

    /// The wgpu backends to try, in order. The second is a safety net, so a
    /// choice the computer cannot do never stops Luxview from starting.
    pub fn try_order(self) -> [&'static str; 2] {
        match self {
            GraphicsBackend::Auto | GraphicsBackend::OpenGl => ["gl", "dx12"],
            GraphicsBackend::Dx12 => ["dx12", "gl"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub graphics: GraphicsBackend,
    /// The monitor for the slide show, by position in the system's list.
    /// `None` means "choose automatically": the projector if there is one.
    pub presentation_monitor: Option<usize>,
    /// Show the presenter view (current and next slide, timer) on the
    /// other screen. Needs a second monitor.
    pub presenter_view: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::default(),
            graphics: GraphicsBackend::default(),
            presentation_monitor: None,
            presenter_view: true,
        }
    }
}

impl Settings {
    /// `%APPDATA%\Luxview\settings.json`, when the environment provides APPDATA.
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA")
            .map(|dir| PathBuf::from(dir).join("Luxview").join("settings.json"))
    }

    /// Loads settings. A missing or unreadable file gives the defaults, so a
    /// damaged file never stops the app from starting.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("luxview-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn defaults_to_following_the_device() {
        assert_eq!(Settings::default().theme, ThemeMode::Device);
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let path = temp_path("missing");
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn saves_and_loads_every_theme() {
        for mode in ThemeMode::ALL {
            let path = temp_path(&format!("round-{mode:?}"));
            let settings = Settings {
                theme: mode,
                ..Settings::default()
            };
            settings.save(&path).unwrap();
            assert_eq!(Settings::load(&path).theme, mode);
        }
    }

    #[test]
    fn the_presenter_view_is_on_and_the_monitor_automatic_by_default() {
        let settings = Settings::default();
        assert!(settings.presenter_view);
        assert_eq!(settings.presentation_monitor, None);
    }

    #[test]
    fn the_presentation_choices_survive_a_save_and_load() {
        let path = temp_path("presentation");
        let settings = Settings {
            presentation_monitor: Some(1),
            presenter_view: false,
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
    }

    #[test]
    fn a_settings_file_from_before_presentations_keeps_the_defaults() {
        let path = temp_path("older");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{ "theme": "light" }"#).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert!(loaded.presenter_view, "missing field takes the default, which is on");
        assert_eq!(loaded.presentation_monitor, None);
    }

    #[test]
    fn saving_creates_the_folder() {
        let path = temp_path("folder").join("deeper").join("settings.json");
        Settings::default().save(&path).unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn a_damaged_file_gives_the_defaults() {
        let path = temp_path("damaged");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ this is not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn an_unknown_theme_name_gives_the_defaults() {
        let path = temp_path("unknown");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{ "theme": "sepia" }"#).unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn missing_and_extra_fields_are_tolerated() {
        let path = temp_path("fields");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        std::fs::write(&path, r#"{ "theme": "night", "from_the_future": 1 }"#).unwrap();
        assert_eq!(Settings::load(&path).theme, ThemeMode::Night);
    }

    #[test]
    fn graphics_defaults_to_opengl_first_with_a_fallback() {
        assert_eq!(Settings::default().graphics, GraphicsBackend::Auto);
        assert_eq!(GraphicsBackend::Auto.try_order(), ["gl", "dx12"]);
        assert_eq!(GraphicsBackend::OpenGl.try_order(), ["gl", "dx12"]);
        assert_eq!(GraphicsBackend::Dx12.try_order(), ["dx12", "gl"]);
    }

    #[test]
    fn the_graphics_choice_survives_a_save_and_load() {
        for choice in GraphicsBackend::ALL {
            let path = temp_path(&format!("graphics-{choice:?}"));
            let settings = Settings {
                graphics: choice,
                ..Settings::default()
            };
            settings.save(&path).unwrap();
            assert_eq!(Settings::load(&path).graphics, choice);
        }
    }

    #[test]
    fn a_file_without_a_graphics_choice_uses_automatic() {
        let path = temp_path("no-graphics");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{ "theme": "dark" }"#).unwrap();
        assert_eq!(Settings::load(&path).graphics, GraphicsBackend::Auto);
    }

    #[test]
    fn labels_match_the_menu() {
        let labels: Vec<_> = ThemeMode::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(labels, ["Device mode", "Light mode", "Dark mode", "Night mode"]);
    }
}
