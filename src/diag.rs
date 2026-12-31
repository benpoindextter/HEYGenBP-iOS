//! A short activity report the person can copy and paste to get help.
//!
//! Every important step (login, uploads, HeyGen replies, errors) is noted here
//! in plain words, kept in memory (the latest 400 lines) and also written to
//! `diagnostico.log` next to the saved login, so a crash still leaves a trace.
//! Tokens, login codes and signed upload addresses are never written.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::platform;

const MAX_LINES: usize = 400;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Off for check runs (`--screenshot`), which must leave no files behind.
static TO_FILE: AtomicBool = AtomicBool::new(false);

/// The version people see: "1.0.0 (nº 7)" for a build made on GitHub.
pub fn version_label() -> String {
    match option_env!("VF_BUILD") {
        Some(n) if !n.is_empty() => format!("{} (nº {n})", env!("CARGO_PKG_VERSION")),
        _ => env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// The GitHub build number alone, when there is one.
pub fn build_number() -> Option<&'static str> {
    option_env!("VF_BUILD").filter(|n| !n.is_empty())
}

pub fn log_file() -> PathBuf {
    platform::app_data_dir().join("diagnostico.log")
}

fn clock() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "{:02}:{:02}:{:02}",
        (secs / 3600) % 24,
        (secs / 60) % 60,
        secs % 60
    )
}

/// Cuts the query off web addresses (signed upload links carry secrets there)
/// and hides anything after "Bearer ".
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("http") {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '}' | ')' | ']' | '>'))
            .unwrap_or(tail.len());
        let link = &tail[..end];
        match link.find('?') {
            Some(q) => {
                out.push_str(&link[..q]);
                out.push_str("?…");
            }
            None => out.push_str(link),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    if let Some(pos) = out.find("Bearer ") {
        out.truncate(pos + 7);
        out.push('…');
    }
    out
}

/// Notes one step.
pub fn log(msg: impl AsRef<str>) {
    let line = format!("[{} UTC] {}", clock(), redact(msg.as_ref()));
    eprintln!("{line}");
    if TO_FILE.load(Ordering::Relaxed) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_file())
        {
            let _ = writeln!(f, "{line}");
        }
    }
    let mut lines = LINES.lock().unwrap_or_else(|p| p.into_inner());
    lines.push(line);
    let extra = lines.len().saturating_sub(MAX_LINES);
    if extra > 0 {
        lines.drain(..extra);
    }
}

fn system_line() -> String {
    let mut os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    if cfg!(target_os = "macos") {
        if let Ok(out) = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
        {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !v.is_empty() {
                os = format!("macOS {v} ({})", std::env::consts::ARCH);
            }
        }
    }
    os
}

/// Starts a fresh log for this run (kept on disk unless `to_file` is false)
/// and catches crashes into it.
pub fn start(to_file: bool) {
    if to_file {
        let dir = platform::app_data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let fresh = std::fs::write(log_file(), "").is_ok();
        TO_FILE.store(fresh, Ordering::Relaxed);
    }
    log(format!(
        "Vídeo Falante {} aberto em {}",
        version_label(),
        system_line()
    ));
    if let Some(commit) = option_env!("VF_COMMIT") {
        log(format!("código: {}", &commit[..commit.len().min(7)]));
    }
    // Check runs (`to_file` false) must never pop up a window.
    let show_alert = to_file;
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(format!("ERRO GRAVE (o app travou): {info}"));
        default_hook(info);
        // Like the original's loader (0x140004480 → 0x1400038d0 / 0x140003230): an error that
        // ends the program shows a window with the message and the details. An error in the
        // queue's worker thread doesn't end the program, so it stays in the report only
        // (Python threads behave the same way).
        if show_alert && std::thread::current().name() == Some("main") {
            platform::alert(CRASH_TITLE, &crash_message(&info.to_string()));
        }
    }));
}

/// The crash window's title (the original's is "Unhandled exception in script", 0x1400038d0).
pub const CRASH_TITLE: &str = "O Vídeo Falante parou por um erro inesperado";
/// How much of the error detail the crash window shows.
pub const CRASH_DETAIL_MAX_CHARS: usize = 1000;

/// The crash window's text: what happened (cut to `CRASH_DETAIL_MAX_CHARS`) and where the
/// report is, the way the original shows "Failed to execute script … due to unhandled
/// exception: …" with the traceback below it (0x140003230).
pub fn crash_message(detail: &str) -> String {
    let detail: String = redact(detail).chars().take(CRASH_DETAIL_MAX_CHARS).collect();
    format!(
        "O app encontrou um erro que não esperava e precisa fechar.\n\n{detail}\n\n\
         Abra o app de novo, clique em Copiar relatório e cole na conversa para pedir ajuda. \
         O relatório também ficou em {}",
        log_file().display()
    )
}

/// Everything noted so far, ready to paste into a conversation.
pub fn report() -> String {
    let lines = LINES.lock().unwrap_or_else(|p| p.into_inner());
    let mut text = String::from("=== Relatório do Vídeo Falante ===\n");
    text.push_str(&format!("Versão: {}\n", version_label()));
    text.push_str(&format!("Sistema: {}\n", system_line()));
    text.push_str("---\n");
    for l in lines.iter() {
        text.push_str(l);
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_hides_signed_links_and_tokens() {
        let s = r#"{"upload_url":"https://s3.example.com/a/b.png?X-Amz-Signature=abc&X=1","id":"7"}"#;
        let r = redact(s);
        assert!(r.contains("https://s3.example.com/a/b.png?…"));
        assert!(!r.contains("Signature"));
        assert!(r.contains(r#""id":"7""#));
        assert_eq!(redact("Authorization: Bearer xyz.secret"), "Authorization: Bearer …");
        assert_eq!(redact("plain text"), "plain text");
    }

    #[test]
    fn crash_message_is_cut_and_points_to_the_report() {
        let long = "x".repeat(5000);
        let msg = crash_message(&long);
        assert!(msg.contains(&"x".repeat(CRASH_DETAIL_MAX_CHARS)));
        assert!(!msg.contains(&"x".repeat(CRASH_DETAIL_MAX_CHARS + 1)));
        assert!(msg.contains("diagnostico.log"));
        assert!(msg.contains("Copiar relatório"));
    }
}
