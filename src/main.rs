// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use luxview::app::LuxviewApp;
use std::path::PathBuf;

fn run(file: Option<PathBuf>, title: &str) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_icon(luxview::app::window_icon())
            .with_inner_size([1080.0, 720.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Luxview",
        options,
        Box::new(move |cc| Ok(Box::new(LuxviewApp::new(cc, file)))),
    )
}

/// `--register` / `--unregister`: used by scripts; they never open a window.
fn handle_registration_flag() -> Option<i32> {
    let flag = std::env::args_os().nth(1)?;
    let register = match flag.to_str()? {
        "--register" => true,
        "--unregister" => false,
        _ => return None,
    };
    let result = std::env::current_exe().and_then(|exe| {
        if register {
            luxview::registration::register(&exe)
        } else {
            luxview::registration::unregister(&exe)
        }
    });
    Some(match result {
        Ok(()) => 0,
        Err(_) => 1,
    })
}

fn main() -> eframe::Result {
    if let Some(code) = handle_registration_flag() {
        std::process::exit(code);
    }
    // First command-line argument is the PDF to open (kept as an OS string, so
    // non-ASCII paths survive).
    let file: Option<PathBuf> = std::env::args_os().nth(1).map(PathBuf::from);

    let title = match &file {
        Some(path) => format!(
            "{} - Luxview",
            path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
        ),
        None => "Luxview".to_owned(),
    };

    // If the user chose a graphics backend (WGPU_BACKEND), respect it.
    if std::env::var_os("WGPU_BACKEND").is_some() {
        return run(file, &title);
    }

    // wgpu's automatic backend probing crashes on some Windows driver setups
    // (observed: access violation at startup on a hybrid NVIDIA/AMD laptop),
    // while each backend works when chosen explicitly. OpenGL goes first: on an
    // older laptop (Intel HD 5500) it used 8% CPU and 18% GPU where DX12 used
    // 82% and 97%. DX12 is the fallback if OpenGL cannot be created.
    let choice = luxview::settings::Settings::default_path()
        .map(|path| luxview::settings::Settings::load(&path))
        .unwrap_or_default()
        .graphics;
    let mut result = Ok(());
    for backend in choice.try_order() {
        // SAFETY: nothing else has started threads yet, so changing the
        // environment here cannot race with another thread reading it.
        unsafe { std::env::set_var("WGPU_BACKEND", backend) };
        result = run(file.clone(), &title);
        if result.is_ok() {
            break;
        }
    }
    result
}
