//! Folders and system helpers, with the Mac as the first-class home.

use std::path::{Path, PathBuf};
use std::process::Command;

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where the saved login lives (`HEYGEN_APP_DIR` overrides it, as in the original).
pub fn app_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HEYGEN_APP_DIR") {
        return PathBuf::from(dir);
    }
    let base = if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(home)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local").join("share"))
    };
    base.join("HeyGenVideoApp")
}

/// Default folder for finished videos: ~/Movies/HeyGen on a Mac, ~/Videos/HeyGen elsewhere.
pub fn default_out_dir() -> PathBuf {
    let videos = if cfg!(target_os = "macos") { "Movies" } else { "Videos" };
    home().join(videos).join("HeyGen")
}

/// Shows a path with the home folder as `~`, the way a Mac user reads it.
pub fn pretty_path(p: &Path) -> String {
    let h = home();
    if let Ok(rest) = p.strip_prefix(&h) {
        let rest = rest.to_string_lossy();
        if rest.is_empty() {
            "~".to_string()
        } else {
            format!("~/{}", rest.replace('\\', "/"))
        }
    } else {
        p.to_string_lossy().to_string()
    }
}

/// Opens a file or folder with the system's default app (Finder / QuickTime on a Mac).
pub fn open_path(p: &Path) {
    let result = if cfg!(target_os = "macos") {
        Command::new("open").arg(p).spawn()
    } else if cfg!(windows) {
        Command::new("explorer").arg(p).spawn()
    } else {
        Command::new("xdg-open").arg(p).spawn()
    };
    if let Err(e) = result {
        eprintln!("não consegui abrir {}: {e}", p.display());
    }
}

/// Shows a finished video selected in Finder (or its folder elsewhere).
pub fn reveal_path(p: &Path) {
    if cfg!(target_os = "macos") {
        let _ = Command::new("open").arg("-R").arg(p).spawn();
    } else if cfg!(windows) {
        let _ = Command::new("explorer")
            .arg(format!("/select,{}", p.display()))
            .spawn();
    } else if let Some(parent) = p.parent() {
        open_path(parent);
    }
}

/// Opens a web address in the default browser (Safari, Chrome... on a Mac).
pub fn open_url(url: &str) -> Result<(), String> {
    let result = if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else if cfg!(windows) {
        // explorer.exe hands URLs to the default browser without a shell parsing `&`.
        Command::new("explorer").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    result
        .map(|_| ())
        .map_err(|e| format!("não consegui abrir o navegador: {e}"))
}

/// A plain system error box with an OK button, like the original's crash window
/// (0x1400038d0). On a Mac it runs in its own process (`osascript`), so it works
/// even while the app's window is stopping; on Windows it's the system message box.
pub fn alert(title: &str, message: &str) {
    eprintln!("{title}: {message}");
    if cfg!(target_os = "macos") {
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let script = format!(
            "display alert {} message {} as critical",
            quote(title),
            quote(message)
        );
        let _ = Command::new("osascript").arg("-e").arg(script).status();
    } else if cfg!(windows) {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(title)
            .set_description(message)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
}

pub fn is_heic(p: &Path) -> bool {
    matches!(
        ext_lower(p).as_deref(),
        Some("heic") | Some("heif")
    )
}

pub fn ext_lower(p: &Path) -> Option<String> {
    p.extension().map(|e| e.to_string_lossy().to_lowercase())
}

/// On a Mac, turns an iPhone/Mac HEIC photo into a JPG with the built-in `sips` tool.
pub fn convert_heic_to_jpg(src: &Path) -> Result<PathBuf, String> {
    if !cfg!(target_os = "macos") {
        return Err("conversão de HEIC só existe no Mac".into());
    }
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "foto".into());
    let dir = std::env::temp_dir().join("video-falante");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("{stem}.jpg"));
    let status = Command::new("sips")
        .args(["-s", "format", "jpeg"])
        .arg(src)
        .arg("--out")
        .arg(&out)
        .output()
        .map_err(|e| format!("sips não rodou: {e}"))?;
    if status.status.success() && out.exists() {
        Ok(out)
    } else {
        Err(format!(
            "não consegui converter a foto HEIC para JPG ({})",
            String::from_utf8_lossy(&status.stderr).trim()
        ))
    }
}
