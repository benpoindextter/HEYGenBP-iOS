//! Photo + audio → talking video, following MECHANICS.md "Video pipeline".

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::auth::Status;
use crate::mcp::{self, McpError, Session};
use crate::platform;

pub const FIRST_POLL_WAIT_S: u64 = 6;
pub const POLL_WAIT_STEP_S: u64 = 2;
pub const POLL_WAIT_MAX_S: u64 = 20;
pub const VIDEO_WAIT_LIMIT_S: u64 = 1800;
pub const UPLOAD_TIMEOUT_S: u64 = 300;
pub const DOWNLOAD_TIMEOUT_S: u64 = 600;
pub const DOWNLOAD_CHUNK: usize = 65536;

pub struct Account {
    pub email: Option<String>,
    pub name: Option<String>,
    pub plan: Option<String>,
}

/// Content type by extension, as the original's table.
pub fn content_type(p: &Path) -> &'static str {
    match platform::ext_lower(p).as_deref() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("m4a") => "audio/mp4",
        Some("aac") => "audio/aac",
        Some("ogg") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("heic") => "image/heic",
        Some("heif") => "image/heif",
        _ => "application/octet-stream",
    }
}

const IMAGE_OK: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
const AUDIO_OK: [&str; 7] = [
    "audio/flac",
    "audio/x-wav",
    "audio/aac",
    "audio/mp4",
    "audio/ogg",
    "audio/wav",
    "audio/mpeg",
];

pub fn is_image(p: &Path) -> bool {
    IMAGE_OK.contains(&content_type(p)) || platform::is_heic(p)
}

pub fn is_audio(p: &Path) -> bool {
    AUDIO_OK.contains(&content_type(p))
}

pub fn validate_formats(photo: &Path, audio: &Path) -> Result<(), String> {
    if !IMAGE_OK.contains(&content_type(photo)) {
        return Err(format!(
            "Foto em formato não suportado ({}). Use JPG ou PNG. Fotos de iPhone/Mac costumam ser HEIC — exporte como JPG antes.",
            platform::ext_lower(photo).map(|e| format!(".{e}")).unwrap_or_else(|| "?".into())
        ));
    }
    if !AUDIO_OK.contains(&content_type(audio)) {
        return Err(format!(
            "Áudio em formato não suportado ({}). Use MP3, WAV ou M4A.",
            platform::ext_lower(audio).map(|e| format!(".{e}")).unwrap_or_else(|| "?".into())
        ));
    }
    Ok(())
}

fn norm(k: &str) -> String {
    k.to_lowercase().replace('_', "")
}

/// First non-empty value under any of `names` (snake_case or camelCase), anywhere in `d`.
pub fn find(d: &Value, names: &[&str]) -> Option<Value> {
    let targets: Vec<String> = names.iter().map(|n| norm(n)).collect();
    let mut stack = vec![d];
    while let Some(cur) = stack.pop() {
        match cur {
            Value::Object(map) => {
                for (k, v) in map {
                    let empty = v.is_null() || v.as_str() == Some("");
                    if targets.contains(&norm(k)) && !empty {
                        return Some(v.clone());
                    }
                }
                stack.extend(map.values());
            }
            Value::Array(items) => stack.extend(items.iter()),
            _ => {}
        }
    }
    None
}

fn find_str(d: &Value, names: &[&str]) -> Option<String> {
    find(d, names).map(|v| match v {
        Value::String(s) => s,
        other => other.to_string(),
    })
}

fn unwrap(d: Value) -> Value {
    for k in ["data", "result", "response"] {
        if let Some(inner) = d.get(k) {
            if inner.is_object() {
                return inner.clone();
            }
        }
    }
    d
}

fn tool_text(res: &Value) -> Option<String> {
    res.get("content")?
        .as_array()?
        .iter()
        .find_map(|c| c.get("text").and_then(Value::as_str))
        .map(str::to_string)
}

/// CallToolResult → reply dict; errors (MCP isError or an error in the body) become Err.
pub fn extract(res: Value) -> Result<Value, McpError> {
    if res.get("isError").and_then(Value::as_bool).unwrap_or(false) {
        return Err(McpError::Other(
            tool_text(&res).unwrap_or_else(|| "erro desconhecido do HeyGen".into()),
        ));
    }
    let data = match res.get("structuredContent") {
        Some(sc) if sc.is_object() => sc.clone(),
        _ => match tool_text(&res) {
            Some(t) => serde_json::from_str::<Value>(&t).unwrap_or_else(|_| json!({"_text": t})),
            None => json!({}),
        },
    };
    if let Value::Object(map) = &data {
        let flagged = match map.get("error") {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Object(_)) => true,
            _ => false,
        } || map.get("error_code").map(|v| !v.is_null()).unwrap_or(false);
        if flagged {
            let msg = map
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| map.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).map(str::to_string))
                .or_else(|| map.get("error").and_then(Value::as_str).map(str::to_string))
                .or_else(|| map.get("error_code").map(|c| c.to_string()))
                .unwrap_or_else(|| "erro da API HeyGen".into());
            return Err(McpError::Other(msg));
        }
    }
    Ok(unwrap(data))
}

fn call(session: &mut Session, tool: &str, args: Value) -> Result<Value, McpError> {
    extract(session.call_tool(tool, args)?)
}

fn other(msg: impl Into<String>) -> McpError {
    McpError::Other(msg.into())
}

struct Uploaded {
    id: Option<String>,
    url: Option<String>,
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn upload_asset(
    session: &mut Session,
    path: &Path,
    progress: Status,
    label: &str,
) -> Result<Uploaded, McpError> {
    let data = std::fs::read(path).map_err(|e| other(format!("não consegui ler {}: {e}", path.display())))?;
    let size = data.len();
    let ctype = content_type(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    progress(&format!("Subindo {label} ({name}, {} KB)...", size / 1024));

    let res = call(
        session,
        "create_asset_upload",
        json!({"filename": name, "contentType": ctype, "sizeBytes": size}),
    )?;
    let asset_id = find_str(&res, &["asset_id"]);
    let upload_url = find_str(&res, &["upload_url"]);
    let headers: Map<String, Value> = match res.get("upload_headers") {
        Some(Value::Object(h)) if !h.is_empty() => h.clone(),
        _ => {
            let mut m = Map::new();
            m.insert("content-type".into(), json!(ctype));
            m
        }
    };
    let (Some(asset_id), Some(upload_url)) = (asset_id, upload_url) else {
        return Err(other(format!("resposta inesperada de create_asset_upload: {res}")));
    };

    let agent = crate::net::agent(UPLOAD_TIMEOUT_S, UPLOAD_TIMEOUT_S);
    let mut req = agent.put(&upload_url);
    for (k, v) in &headers {
        let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
        req = req.set(k, &v);
    }
    req = req.set("Content-Length", &size.to_string());
    let status = match req.send_bytes(&data) {
        Ok(r) => r.status(),
        Err(ureq::Error::Status(code, _)) => code,
        Err(ureq::Error::Transport(t)) => {
            return Err(other(format!("upload S3 do {label} falhou ({t})")));
        }
    };
    crate::diag::log(format!("envio do {label} para o armazenamento: HTTP {status}"));
    if ![200, 201, 204].contains(&status) {
        return Err(other(format!("upload S3 do {label} falhou (HTTP {status})")));
    }

    let comp = call(session, "complete_asset_upload", json!({"assetId": asset_id}))?;
    let url = find_str(&comp, &["url"]);
    progress(&format!("{} enviado ✓", capitalize(label)));
    Ok(Uploaded { id: Some(asset_id), url })
}

fn poll(session: &mut Session, video_id: &str, progress: Status) -> Result<String, McpError> {
    let start = Instant::now();
    let mut delay = FIRST_POLL_WAIT_S;
    let mut last: Option<String> = None;
    loop {
        let info = call(session, "get_video", json!({"videoId": video_id}))?;
        let status = find_str(&info, &["status"]).unwrap_or_default().to_lowercase();
        let url = find_str(&info, &["video_url"]);
        if !status.is_empty() && last.as_deref() != Some(status.as_str()) {
            progress(&format!("Status: {status}"));
            last = Some(status.clone());
        }
        if let Some(url) = url {
            if ["completed", "success", "done", "ready", ""].contains(&status.as_str()) {
                return Ok(url);
            }
        }
        if ["failed", "error"].contains(&status.as_str()) {
            let why = find_str(&info, &["error", "message"]).unwrap_or_else(|| info.to_string());
            return Err(other(format!("HeyGen falhou: {why}")));
        }
        if start.elapsed().as_secs() > VIDEO_WAIT_LIMIT_S {
            return Err(other("tempo esgotado esperando o vídeo"));
        }
        std::thread::sleep(Duration::from_secs(delay));
        delay = (delay + POLL_WAIT_STEP_S).min(POLL_WAIT_MAX_S);
    }
}

fn download(url: &str, out_dir: &Path, video_id: &str, progress: Status) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("não consegui criar a pasta {}: {e}", out_dir.display()))?;
    let dest = out_dir.join(format!("heygen_{video_id}.mp4"));
    progress("Baixando o MP4...");
    let agent = crate::net::agent(DOWNLOAD_TIMEOUT_S, 60);
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("download do vídeo falhou ({e})"))?;
    let mut reader = resp.into_reader();
    let partial = dest.with_extension("mp4.part");
    let mut file = std::fs::File::create(&partial)
        .map_err(|e| format!("não consegui salvar {}: {e}", dest.display()))?;
    let mut buf = vec![0u8; DOWNLOAD_CHUNK];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("download do vídeo caiu ({e})"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    drop(file);
    std::fs::rename(&partial, &dest).map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    crate::diag::log(format!(
        "vídeo salvo: {} ({} KB)",
        platform::pretty_path(&dest),
        size / 1024
    ));
    Ok(dest)
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Blocking: runs the whole pipeline and returns the MP4's path.
pub fn generate_video(
    photo: &Path,
    audio: &Path,
    out_dir: &Path,
    resolution: &str,
    aspect: &str,
    progress: Status,
) -> Result<PathBuf, String> {
    // Mac addition: iPhone/Mac HEIC photos are converted instead of refused.
    let photo: PathBuf = if platform::is_heic(photo) && cfg!(target_os = "macos") {
        progress("Convertendo a foto HEIC para JPG...");
        platform::convert_heic_to_jpg(photo)?
    } else {
        photo.to_path_buf()
    };
    validate_formats(&photo, audio)?;

    let title = format!("{} + {}", stem(&photo), stem(audio));
    let (video_id, video_url) = mcp::with_session(progress, |session| {
        let img = upload_asset(session, &photo, progress, "foto")?;
        let aud = upload_asset(session, audio, progress, "áudio")?;

        let image_ref = match &img.url {
            Some(url) => json!({"type": "url", "url": url}),
            None => json!({"type": "asset_id", "asset_id": img.id}),
        };
        let mut payload = json!({
            "image": image_ref,
            "resolution": resolution,
            "aspectRatio": aspect,
            "title": title,
        });
        match &aud.url {
            Some(url) => payload["audioUrl"] = json!(url),
            None => payload["audioAssetId"] = json!(aud.id),
        }

        progress("Criando o vídeo no HeyGen...");
        let created = call(session, "create_video_from_image", payload)?;
        let video_id = find_str(&created, &["video_id", "id"])
            .ok_or_else(|| other(format!("não veio video_id: {created}")))?;
        progress(&format!("Vídeo em processamento (id {video_id}). Aguardando..."));
        let url = poll(session, &video_id, progress)?;
        Ok((video_id, url))
    })?;
    download(&video_url, out_dir, &video_id, progress)
}

/// Logs in if needed and returns who is logged in.
pub fn connect_and_whoami(progress: Status) -> Result<Account, String> {
    mcp::with_session(progress, |session| {
        let me = call(session, "get_current_user", json!({}))?;
        Ok(Account {
            email: find_str(&me, &["email"]),
            name: find_str(&me, &["first_name"]),
            plan: find_str(&me, &["plan"]),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_matches_snake_and_camel_nested() {
        let v = json!({"data": {"assetId": "a1", "upload": {"uploadUrl": "https://x"}}});
        assert_eq!(find_str(&v, &["asset_id"]).as_deref(), Some("a1"));
        assert_eq!(find_str(&v, &["upload_url"]).as_deref(), Some("https://x"));
        assert_eq!(find_str(&v, &["missing"]), None);
    }

    #[test]
    fn find_skips_empty_values() {
        let v = json!({"video_url": "", "inner": {"videoUrl": "https://v"}});
        assert_eq!(find_str(&v, &["video_url"]).as_deref(), Some("https://v"));
    }

    #[test]
    fn extract_reads_text_json_and_errors() {
        let ok = json!({"content": [{"type": "text", "text": "{\"data\": {\"video_id\": \"v9\"}}"}]});
        assert_eq!(extract(ok).unwrap(), json!({"video_id": "v9"}));
        let bad = json!({"isError": true, "content": [{"type": "text", "text": "sem crédito"}]});
        assert_eq!(extract(bad).unwrap_err().to_string(), "sem crédito");
        let body_err = json!({"structuredContent": {"error": true, "message": "falhou"}});
        assert_eq!(extract(body_err).unwrap_err().to_string(), "falhou");
    }

    #[test]
    fn formats_follow_original_lists() {
        assert!(validate_formats(Path::new("a.jpg"), Path::new("b.m4a")).is_ok());
        assert!(validate_formats(Path::new("a.heic"), Path::new("b.mp3")).is_err());
        assert!(validate_formats(Path::new("a.png"), Path::new("b.txt")).is_err());
    }
}
