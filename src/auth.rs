//! HeyGen login: OAuth 2.1 with PKCE, as the MCP authorization spec describes.
//!
//! The steps follow MECHANICS.md ("HeyGen connection"): find the authorization
//! server from the MCP server's discovery document, register this app as a
//! public client once, open the browser, catch the redirect on
//! http://localhost:41765/callback (waiting at most 300 s), trade the code for
//! tokens and keep them in token_cache.json.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{diag, platform};

pub const SERVER_URL: &str = "https://mcp.heygen.com/mcp/v1/";
pub const REDIRECT_PORT: u16 = 41765;
pub const REDIRECT_URI: &str = "http://localhost:41765/callback";
pub const LOGIN_WAIT_SECS: u64 = 300;
const CLIENT_NAME: &str = "HeyGen Video App";

// What the public discovery documents said on 2026-12-31; used only when
// discovery can't be reached.
const FALLBACK_PRM: &str = "https://mcp.heygen.com/.well-known/oauth-protected-resource/mcp/v1";
const FALLBACK_RESOURCE: &str = "https://mcp.heygen.com/mcp/v1";
const FALLBACK_AS: &str = "https://api2.heygen.com";
const FALLBACK_AUTHORIZE: &str = "https://api2.heygen.com/v1/oauth/authorize";
const FALLBACK_TOKEN: &str = "https://api2.heygen.com/v1/oauth/token";
const FALLBACK_REGISTER: &str = "https://api2.heygen.com/v1/oauth/register";
const FALLBACK_SCOPE: &str = "openid profile email";

/// Only one login or token refresh at a time (the connect button and the
/// queue worker may both need one).
static AUTH_LOCK: Mutex<()> = Mutex::new(());

pub type Status<'a> = &'a dyn Fn(&str);

pub fn token_file() -> PathBuf {
    platform::app_data_dir().join("token_cache.json")
}

fn load() -> Value {
    std::fs::read_to_string(token_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}))
}

fn save(data: &Value) -> Result<(), String> {
    let path = token_file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("não consegui salvar o login: {e}"))
}

/// True when a login is saved on this computer.
pub fn has_token() -> bool {
    load()
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .map(|s| !s.is_empty())
        .unwrap_or(false)
}

/// Forgets the saved login (to switch HeyGen accounts).
pub fn logout() {
    let _ = std::fs::remove_file(token_file());
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn agent() -> ureq::Agent {
    crate::net::agent(60, 60)
}

// ---------------------------------------------------------------------------
// Discovery

#[derive(Clone, Debug)]
struct Endpoints {
    resource: String,
    scope: String,
    authorize: String,
    token: String,
    register: String,
}

impl Endpoints {
    fn to_json(&self) -> Value {
        json!({
            "resource": self.resource,
            "scope": self.scope,
            "authorization_endpoint": self.authorize,
            "token_endpoint": self.token,
            "registration_endpoint": self.register,
        })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Endpoints {
            resource: s("resource")?,
            scope: s("scope").unwrap_or_else(|| FALLBACK_SCOPE.into()),
            authorize: s("authorization_endpoint")?,
            token: s("token_endpoint")?,
            register: s("registration_endpoint").unwrap_or_else(|| FALLBACK_REGISTER.into()),
        })
    }
}

fn get_json(agent: &ureq::Agent, url: &str) -> Option<Value> {
    let resp = agent.get(url).set("Accept", "application/json").call().ok()?;
    serde_json::from_reader(resp.into_reader()).ok()
}

/// Well-known URLs for an authorization server, path-aware (RFC 8414 / OIDC).
fn as_metadata_urls(issuer: &str) -> Vec<String> {
    let Ok(u) = url::Url::parse(issuer) else {
        return vec![];
    };
    let origin = u.origin().ascii_serialization();
    let path = u.path().trim_end_matches('/');
    if path.is_empty() {
        vec![
            format!("{origin}/.well-known/oauth-authorization-server"),
            format!("{origin}/.well-known/openid-configuration"),
        ]
    } else {
        vec![
            format!("{origin}/.well-known/oauth-authorization-server{path}"),
            format!("{origin}/.well-known/openid-configuration{path}"),
            format!("{origin}{path}/.well-known/openid-configuration"),
        ]
    }
}

fn discover(agent: &ureq::Agent) -> Endpoints {
    // 1) Protected resource metadata of the MCP server.
    let server = url::Url::parse(SERVER_URL).expect("valid server url");
    let origin = server.origin().ascii_serialization();
    let path = server.path().trim_end_matches('/');
    let prm_urls = [
        FALLBACK_PRM.to_string(),
        format!("{origin}/.well-known/oauth-protected-resource{path}"),
        format!("{origin}/.well-known/oauth-protected-resource"),
    ];
    let prm = prm_urls.iter().find_map(|u| get_json(agent, u));
    if prm.is_none() {
        diag::log("login: não consegui ler a descoberta do servidor MCP; usando endereços conhecidos");
    }
    let resource = prm
        .as_ref()
        .and_then(|p| p.get("resource").and_then(Value::as_str))
        .unwrap_or(FALLBACK_RESOURCE)
        .to_string();
    let issuer = prm
        .as_ref()
        .and_then(|p| p.pointer("/authorization_servers/0").and_then(Value::as_str))
        .unwrap_or(FALLBACK_AS)
        .to_string();
    let scope = prm
        .as_ref()
        .and_then(|p| p.get("scopes_supported").and_then(Value::as_array))
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| FALLBACK_SCOPE.to_string());

    // 2) Authorization server metadata.
    let meta = as_metadata_urls(&issuer)
        .iter()
        .find_map(|u| get_json(agent, u))
        .unwrap_or_else(|| {
            diag::log(format!(
                "login: não consegui ler os dados do servidor de login {issuer}; usando endereços conhecidos"
            ));
            json!({})
        });
    let pick = |k: &str, fallback: &str| {
        meta.get(k)
            .and_then(Value::as_str)
            .unwrap_or(fallback)
            .to_string()
    };
    Endpoints {
        resource,
        scope,
        authorize: pick("authorization_endpoint", FALLBACK_AUTHORIZE),
        token: pick("token_endpoint", FALLBACK_TOKEN),
        register: pick("registration_endpoint", FALLBACK_REGISTER),
    }
}

fn endpoints(agent: &ureq::Agent, store: &mut Value) -> Endpoints {
    if let Some(ep) = store.get("endpoints").and_then(Endpoints::from_json) {
        return ep;
    }
    let ep = discover(agent);
    diag::log(format!(
        "login: servidor de login {} (token em {}, recurso {})",
        ep.authorize, ep.token, ep.resource
    ));
    store["endpoints"] = ep.to_json();
    ep
}

// ---------------------------------------------------------------------------
// HTTP helpers

fn error_body(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let msg = v
                .get("error_description")
                .and_then(Value::as_str)
                .or_else(|| v.get("error").and_then(Value::as_str))
                .map(str::to_string)
                .unwrap_or_else(|| body.chars().take(200).collect());
            format!("HTTP {code}: {msg}")
        }
        ureq::Error::Transport(t) => format!("sem conexão com o HeyGen ({t})"),
    }
}

fn is_invalid_client(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("invalid_client") || m.contains("client not found") || m.contains("unknown client")
}

fn post_form(agent: &ureq::Agent, url: &str, form: &[(&str, &str)]) -> Result<Value, String> {
    let resp = agent
        .post(url)
        .set("Accept", "application/json")
        .send_form(form)
        .map_err(error_body)?;
    serde_json::from_reader(resp.into_reader()).map_err(|e| format!("resposta inválida do login: {e}"))
}

fn store_tokens(store: &mut Value, mut tokens: Value) {
    // Keep the old refresh token when the server doesn't send a new one.
    if tokens.get("refresh_token").is_none() {
        if let Some(old) = store.pointer("/tokens/refresh_token").cloned() {
            tokens["refresh_token"] = old;
        }
    }
    let expires_in = tokens.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
    tokens["expires_at"] = json!(now_secs() + expires_in);
    store["tokens"] = tokens;
}

fn client_id(store: &Value) -> Option<String> {
    store
        .pointer("/client_info/client_id")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn register(agent: &ureq::Agent, ep: &Endpoints, store: &mut Value) -> Result<String, String> {
    let body = json!({
        "client_name": CLIENT_NAME,
        "redirect_uris": [REDIRECT_URI],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "scope": ep.scope,
    });
    diag::log(format!("login: registrando o app no HeyGen ({})", ep.register));
    let resp = agent
        .post(&ep.register)
        .set("Accept", "application/json")
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| {
            let msg = format!("registro do app no HeyGen falhou: {}", error_body(e));
            diag::log(format!("ERRO: {msg}"));
            msg
        })?;
    let info: Value = serde_json::from_reader(resp.into_reader())
        .map_err(|e| format!("resposta inválida do registro: {e}"))?;
    let id = info
        .get("client_id")
        .and_then(Value::as_str)
        .ok_or("o HeyGen não devolveu client_id")?
        .to_string();
    diag::log("login: app registrado no HeyGen");
    store["client_info"] = info;
    save(store)?;
    Ok(id)
}

// ---------------------------------------------------------------------------
// Browser login

/// Unpredictable bytes: the standard library seeds `RandomState` from the
/// operating system's random source; SHA-256 over many keyed hashes, the
/// time and a counter spreads that into as many bytes as needed.
fn random_bytes(n: usize) -> Vec<u8> {
    use std::collections::hash_map::RandomState;
    use std::hash::BuildHasher;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut out = Vec::with_capacity(n + 32);
    let mut counter: u64 = 0;
    while out.len() < n {
        let mut h = Sha256::new();
        for _ in 0..8 {
            counter += 1;
            let s = RandomState::new();
            h.update(s.hash_one((counter, nanos)).to_le_bytes());
        }
        h.update(nanos.to_le_bytes());
        h.update(std::process::id().to_le_bytes());
        out.extend_from_slice(&h.finalize());
    }
    out.truncate(n);
    out
}

fn random_b64(n: usize) -> String {
    URL_SAFE_NO_PAD.encode(random_bytes(n))
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Opens the browser, waits for the redirect and saves new tokens.
fn browser_login(agent: &ureq::Agent, status: Status, store: &mut Value) -> Result<(), String> {
    let ep = endpoints(agent, store);
    let cid = match client_id(store) {
        Some(id) => id,
        None => register(agent, &ep, store)?,
    };

    let verifier = random_b64(48);
    let challenge = pkce_challenge(&verifier);
    let state = random_b64(32);

    let mut auth_url =
        url::Url::parse(&ep.authorize).map_err(|e| format!("endereço de login inválido: {e}"))?;
    auth_url
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &cid)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("resource", &ep.resource)
        .append_pair("scope", &ep.scope);

    // The catcher listens before the browser opens, so the redirect can't be missed.
    let noted = |e: String| {
        diag::log(format!("ERRO: {e}"));
        e
    };
    let catcher = Catcher::bind().map_err(noted)?;
    status("Abrindo o navegador para login no HeyGen...");
    diag::log(format!("login: abrindo o navegador em {}", ep.authorize));
    platform::open_url(auth_url.as_str()).map_err(noted)?;
    status("Aguardando autorização no navegador...");
    let code = catcher
        .wait(Duration::from_secs(LOGIN_WAIT_SECS), &state)
        .map_err(noted)?;
    status("Autorizado. Conectando...");
    diag::log("login: o navegador devolveu a autorização; trocando por um token");

    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", REDIRECT_URI),
        ("client_id", cid.as_str()),
        ("code_verifier", verifier.as_str()),
        ("resource", ep.resource.as_str()),
    ];
    match post_form(agent, &ep.token, &form) {
        Ok(tokens) => {
            diag::log(format!(
                "login: token recebido (com renovação: {})",
                if tokens.get("refresh_token").is_some() { "sim" } else { "não" }
            ));
            store_tokens(store, tokens);
            save(store)
        }
        Err(e) => {
            diag::log(format!("ERRO: o HeyGen recusou o login: {e}"));
            if is_invalid_client(&e) {
                // The registration was forgotten by the server: register again next time.
                if let Some(obj) = store.as_object_mut() {
                    obj.remove("client_info");
                }
                let _ = save(store);
            }
            Err(format!("o HeyGen recusou o login: {e}"))
        }
    }
}

fn refresh(agent: &ureq::Agent, store: &mut Value) -> Result<(), String> {
    let rt = store
        .pointer("/tokens/refresh_token")
        .and_then(Value::as_str)
        .ok_or("sem refresh token")?
        .to_string();
    let cid = client_id(store).ok_or("sem registro do app")?;
    let ep = endpoints(agent, store);
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", rt.as_str()),
        ("client_id", cid.as_str()),
        ("resource", ep.resource.as_str()),
    ];
    let tokens = post_form(agent, &ep.token, &form).map_err(|e| {
        diag::log(format!("login: renovação do token falhou ({e}); vou pedir login de novo"));
        e
    })?;
    diag::log("login: token renovado");
    store_tokens(store, tokens);
    save(store)
}

/// A usable access token: the saved one, a refreshed one, or (when neither
/// works) a new browser login. `stale` is the token the server just refused.
pub fn access_token(status: Status, stale: Option<&str>) -> Result<String, String> {
    let _guard = AUTH_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let agent = agent();
    let mut store = load();

    let current = store
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .map(str::to_string);
    let expires_at = store
        .pointer("/tokens/expires_at")
        .and_then(Value::as_u64)
        .unwrap_or(u64::MAX);

    if let Some(tok) = &current {
        // When another thread already replaced the refused token, `refused` is
        // false and the new one is used as it is.
        let refused = stale == Some(tok.as_str());
        let fresh = expires_at > now_secs() + 60;
        if !refused && fresh {
            return Ok(tok.clone());
        }
        diag::log(if refused {
            "login: o HeyGen recusou o token guardado; tentando renovar"
        } else {
            "login: o token guardado venceu; tentando renovar"
        });
        if refresh(&agent, &mut store).is_ok() {
            if let Some(t) = store.pointer("/tokens/access_token").and_then(Value::as_str) {
                return Ok(t.to_string());
            }
        }
    }

    if current.is_none() {
        diag::log("login: nenhum login guardado; abrindo o login do HeyGen");
    }
    browser_login(&agent, status, &mut store)?;
    store
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "o HeyGen não devolveu um token".to_string())
}

// ---------------------------------------------------------------------------
// Local redirect catcher

struct Catcher {
    listeners: Vec<TcpListener>,
}

impl Catcher {
    fn bind() -> Result<Self, String> {
        let mut listeners = Vec::new();
        let mut last_err = None;
        for addr in [
            format!("127.0.0.1:{REDIRECT_PORT}"),
            format!("[::1]:{REDIRECT_PORT}"),
        ] {
            match TcpListener::bind(&addr) {
                Ok(l) => {
                    let _ = l.set_nonblocking(true);
                    listeners.push(l);
                }
                Err(e) => last_err = Some(e),
            }
        }
        if listeners.is_empty() {
            return Err(format!(
                "a porta {REDIRECT_PORT} do login está ocupada ({}). Feche outra cópia do app e tente de novo.",
                last_err.map(|e| e.to_string()).unwrap_or_default()
            ));
        }
        Ok(Catcher { listeners })
    }

    fn wait(&self, timeout: Duration, expected_state: &str) -> Result<String, String> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            for l in &self.listeners {
                if let Ok((stream, _)) = l.accept() {
                    if let Some(result) = handle_callback(stream, expected_state) {
                        return result;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err("Login OAuth cancelado ou falhou (tempo esgotado).".into())
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn respond(mut stream: TcpStream, status: &str, inner: &str) {
    let body = format!(
        "<html><head><meta charset='utf-8'><title>Login</title></head>\
         <body style='font-family:-apple-system,BlinkMacSystemFont,sans-serif;text-align:center;\
         margin-top:80px;background:#0b0b0f;color:#eee'>{inner}</body></html>"
    );
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

/// None when the request wasn't the login redirect (keep waiting).
fn handle_callback(mut stream: TcpStream, expected_state: &str) -> Option<Result<String, String>> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    while buf.len() < 16 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let target = text.lines().next()?.split_whitespace().nth(1)?.to_string();
    let parsed = url::Url::parse(&format!("http://localhost{target}")).ok()?;
    if parsed.path() != "/callback" {
        respond(stream, "404 Not Found", "");
        return None;
    }
    let get = |k: &str| {
        parsed
            .query_pairs()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.to_string())
    };
    if let Some(err) = get("error") {
        let detail = get("error_description").unwrap_or_else(|| err.clone());
        respond(
            stream,
            "200 OK",
            &format!(
                "<h2 style='color:#ef4444'>Erro no login</h2><p>{}</p>",
                html_escape(&detail)
            ),
        );
        return Some(Err(format!("Login OAuth cancelado ou falhou: {detail}")));
    }
    let Some(code) = get("code") else {
        respond(stream, "400 Bad Request", "<h2 style='color:#ef4444'>Erro no login</h2><p>Sem código.</p>");
        return Some(Err("Login OAuth cancelado ou falhou.".into()));
    };
    if get("state").as_deref() != Some(expected_state) {
        respond(
            stream,
            "400 Bad Request",
            "<h2 style='color:#ef4444'>Erro no login</h2><p>Resposta não confere. Tente de novo.</p>",
        );
        return Some(Err("Login OAuth falhou: a resposta do navegador não confere.".into()));
    }
    respond(
        stream,
        "200 OK",
        "<h2 style='color:#22c55e'>HeyGen conectado!</h2><p>Pode fechar esta aba e voltar ao app.</p>",
    );
    Some(Ok(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        // RFC 7636 appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    /// Reads HeyGen's public discovery documents (network; run with --ignored).
    #[test]
    #[ignore]
    fn live_discovery_finds_heygen_endpoints() {
        // The documents must really be fetched, not just fall back to constants.
        let prm = get_json(&agent(), FALLBACK_PRM).expect("protected resource metadata");
        assert_eq!(prm["authorization_servers"][0], FALLBACK_AS);
        let meta = get_json(&agent(), &as_metadata_urls(FALLBACK_AS)[0]).expect("server metadata");
        assert!(meta["code_challenge_methods_supported"].to_string().contains("S256"));
        let ep = discover(&agent());
        println!("{ep:?}");
        assert_eq!(ep.token, FALLBACK_TOKEN);
        assert_eq!(ep.authorize, FALLBACK_AUTHORIZE);
        assert_eq!(ep.register, FALLBACK_REGISTER);
        assert_eq!(ep.resource, FALLBACK_RESOURCE);
    }

    /// The MCP server refuses a request without login with HTTP 401 (network; run with --ignored).
    #[test]
    #[ignore]
    fn live_mcp_without_token_is_unauthorized() {
        let mut s = crate::mcp::tests_support::session_with_token("invalid");
        let r = crate::mcp::tests_support::initialize(&mut s);
        println!("{r:?}");
        assert!(matches!(r, Err(crate::mcp::McpError::Unauthorized)));
    }

    /// The local catcher ignores other paths, checks `state` and returns the code.
    #[test]
    fn callback_catcher_returns_code() {
        let catcher = Catcher::bind().expect("port free");
        let sender = std::thread::spawn(|| {
            let get = |target: &str| {
                let mut s = TcpStream::connect(("127.0.0.1", REDIRECT_PORT)).unwrap();
                write!(s, "GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                let mut reply = String::new();
                let _ = s.read_to_string(&mut reply);
                reply
            };
            let favicon = get("/favicon.ico");
            let ok = get("/callback?code=abc123&state=st-1");
            (favicon, ok)
        });
        let code = catcher.wait(Duration::from_secs(10), "st-1").unwrap();
        let (favicon, ok) = sender.join().unwrap();
        assert_eq!(code, "abc123");
        assert!(favicon.starts_with("HTTP/1.1 404"));
        assert!(ok.contains("HeyGen conectado!"));
    }

    #[test]
    fn metadata_urls_for_plain_issuer() {
        assert_eq!(
            as_metadata_urls("https://api2.heygen.com")[0],
            "https://api2.heygen.com/.well-known/oauth-authorization-server"
        );
    }
}
