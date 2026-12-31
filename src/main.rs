#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod auth;
mod diag;
mod mcp;
mod net;
mod pipeline;
mod platform;
mod theme;

use std::path::PathBuf;

use eframe::egui;

/// The app icon, drawn in code: a red rounded square with a white play mark.
fn icon_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut px = vec![0u8; (size * size * 4) as usize];
    let radius = s * 0.22;
    let margin = s * 0.06;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded square coverage (soft edge).
            let lo = margin + radius;
            let hi = s - margin - radius;
            let dx = (lo - fx).max(fx - hi).max(0.0);
            let dy = (lo - fy).max(fy - hi).max(0.0);
            let d = (dx * dx + dy * dy).sqrt() - radius;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            // Vertical gradient from the accent red to a deeper red.
            let t = fy / s;
            let (r1, g1, b1) = (0xe0 as f32, 0x1f as f32, 0x33 as f32);
            let (r2, g2, b2) = (0x8f as f32, 0x0a as f32, 0x16 as f32);
            let mut r = r1 + (r2 - r1) * t;
            let mut g = g1 + (g2 - g1) * t;
            let mut b = b1 + (b2 - b1) * t;
            // Play triangle.
            let (ax, ay) = (s * 0.38, s * 0.28);
            let (bx, by) = (s * 0.38, s * 0.72);
            let (cx, cy) = (s * 0.74, s * 0.50);
            let edge = |x0: f32, y0: f32, x1: f32, y1: f32| (x1 - x0) * (fy - y0) - (y1 - y0) * (fx - x0);
            let inside = edge(ax, ay, bx, by) <= 0.0 && edge(bx, by, cx, cy) <= 0.0 && edge(cx, cy, ax, ay) <= 0.0;
            if inside {
                r = 255.0;
                g = 255.0;
                b = 255.0;
            }
            // Small gold spark at the top right.
            let (sx, sy) = (s * 0.76, s * 0.24);
            if ((fx - sx).abs() + (fy - sy).abs()) < s * 0.07 {
                r = 0xd4 as f32;
                g = 0xaf as f32;
                b = 0x37 as f32;
            }
            let i = ((y * size + x) * 4) as usize;
            px[i] = r as u8;
            px[i + 1] = g as u8;
            px[i + 2] = b as u8;
            px[i + 3] = (cover * 255.0) as u8;
        }
    }
    px
}

fn arg_value(args: &[String], name: &str) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();

    // `--write-icon <file.png>` saves the 1024 px app icon (used for the Mac bundle).
    if let Some(path) = arg_value(&args, "--write-icon") {
        let size = 1024;
        let img = image::RgbaImage::from_raw(size, size, icon_rgba(size)).expect("icon size");
        if let Err(e) = img.save_with_format(&path, image::ImageFormat::Png) {
            eprintln!("não consegui salvar o ícone: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let screenshot = arg_value(&args, "--screenshot");
    let demo = args.iter().any(|a| a == "--demo");
    diag::start(screenshot.is_none());

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app::APP_NAME)
        .with_app_id("video-falante")
        .with_inner_size([660.0, 820.0])
        .with_min_inner_size([600.0, 720.0])
        .with_icon(egui::IconData {
            rgba: icon_rgba(256),
            width: 256,
            height: 256,
        })
        .with_drag_and_drop(true);

    if cfg!(target_os = "macos") {
        // Dark content runs up under a transparent title bar, like native Mac apps.
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }

    if screenshot.is_some() {
        // A check must never steal focus from what the person is doing.
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    // On a Mac, a check run must not pull the app to the front either.
    #[cfg(target_os = "macos")]
    {
        if screenshot.is_some() {
            options.event_loop_builder = Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }

    let check_run = screenshot.is_some();
    let result = eframe::run_native(
        app::APP_NAME,
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, screenshot);
            if demo {
                app.fill_demo();
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &result {
        diag::log(format!("ERRO: a janela não abriu: {e}"));
    }
    // A check run must never wait on a message box.
    if let (Err(e), false) = (&result, check_run) {
        platform::alert(
            "O Vídeo Falante não conseguiu abrir a janela",
            &format!("{e}\n\nO relatório ficou em {}", diag::log_file().display()),
        );
    }
    result
}
