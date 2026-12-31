//! A small MCP client over Streamable HTTP (JSON-RPC 2.0 by POST; replies come
//! back as JSON or as a server-sent event stream).

use std::io::{BufRead, BufReader};

use serde_json::{json, Value};

use crate::auth::{self, Status, SERVER_URL};

const PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Debug)]
pub enum McpError {
    /// The server refused the token (HTTP 401).
    Unauthorized,
    Other(String),
}

impl std::fmt::Display for McpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            McpError::Unauthorized => write!(f, "login do HeyGen expirou ou foi recusado"),
            McpError::Other(m) => write!(f, "{m}"),
        }
    }
}

pub struct Session {
    agent: ureq::Agent,
    token: String,
    session_id: Option<String>,
    protocol: Option<String>,
    next_id: u64,
}

impl Session {
    fn new(token: String) -> Self {
        let agent = crate::net::agent(180, 60);
        Session {
            agent,
            token,
            session_id: None,
            protocol: None,
            next_id: 1,
        }
    }

    fn request(&self, method: &str) -> ureq::Request {
        let mut req = self
            .agent
            .request(method, SERVER_URL)
            .set("Accept", "application/json, text/event-stream")
            .set("Authorization", &format!("Bearer {}", self.token));
        if let Some(id) = &self.session_id {
            req = req.set("Mcp-Session-Id", id);
        }
        if let Some(p) = &self.protocol {
            req = req.set("MCP-Protocol-Version", p);
        }
        req
    }

    fn post(&mut self, body: &Value) -> Result<ureq::Response, McpError> {
        let result = self
            .request("POST")
            .set("Content-Type", "application/json")
            .send_string(&body.to_string());
        match result {
            Ok(resp) => {
                if let Some(id) = resp.header("mcp-session-id") {
                    self.session_id = Some(id.to_string());
                }
                Ok(resp)
            }
            Err(ureq::Error::Status(401, _)) => Err(McpError::Unauthorized),
            Err(ureq::Error::Status(code, resp)) => {
                let text = resp.into_string().unwrap_or_default();
                let msg = serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| {
                        v.get("error_description")
                            .or_else(|| v.pointer("/error/message"))
                            .or_else(|| v.get("message"))
                            .or_else(|| v.get("error"))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| text.chars().take(200).collect());
                Err(McpError::Other(format!("HeyGen respondeu HTTP {code}: {msg}")))
            }
            Err(ureq::Error::Transport(t)) => {
                Err(McpError::Other(format!("sem conexão com o HeyGen ({t})")))
            }
        }
    }

    /// Sends one JSON-RPC request and returns its `result`.
    fn rpc(&mut self, method: &str, params: Value) -> Result<Value, McpError> {
        let id = self.next_id;
        self.next_id += 1;
        let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let resp = self.post(&body)?;
        let is_sse = resp
            .header("content-type")
            .map(|c| c.to_ascii_lowercase().contains("text/event-stream"))
            .unwrap_or(false);
        let message = if is_sse {
            read_sse_reply(resp, id)?
        } else {
            let v: Value = serde_json::from_reader(resp.into_reader())
                .map_err(|e| McpError::Other(format!("resposta inválida do HeyGen: {e}")))?;
            match v {
                Value::Array(items) => items
                    .into_iter()
                    .find(|m| m.get("id").and_then(Value::as_u64) == Some(id))
                    .ok_or_else(|| McpError::Other("o HeyGen não respondeu ao pedido".into()))?,
                other => other,
            }
        };
        if let Some(err) = message.get("error") {
            let text = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("erro desconhecido do HeyGen");
            return Err(McpError::Other(text.to_string()));
        }
        Ok(message.get("result").cloned().unwrap_or(Value::Null))
    }

    fn notify(&mut self, method: &str) -> Result<(), McpError> {
        let body = json!({"jsonrpc": "2.0", "method": method});
        self.post(&body).map(|_| ())
    }

    fn initialize(&mut self) -> Result<(), McpError> {
        let result = self.rpc(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "HeyGen Video App", "version": env!("CARGO_PKG_VERSION")},
            }),
        )?;
        let version = result
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(PROTOCOL_VERSION);
        self.protocol = Some(version.to_string());
        crate::diag::log(format!(
            "HeyGen: conectado ao servidor MCP (protocolo {version}, sessão {})",
            if self.session_id.is_some() { "sim" } else { "não" }
        ));
        self.notify("notifications/initialized")
    }

    /// Calls one HeyGen tool and returns the raw CallToolResult.
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, McpError> {
        let result = self.rpc("tools/call", json!({"name": name, "arguments": arguments}));
        match &result {
            Ok(res) => {
                let failed = res.get("isError").and_then(Value::as_bool).unwrap_or(false);
                let mut shape = res.to_string();
                if shape.len() > 600 {
                    let mut cut = 600;
                    while !shape.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    shape.truncate(cut);
                    shape.push('…');
                }
                crate::diag::log(format!(
                    "HeyGen: {name} → {} {shape}",
                    if failed { "ERRO" } else { "ok" }
                ));
            }
            Err(e) => crate::diag::log(format!("ERRO: HeyGen {name} falhou: {e}")),
        }
        result
    }

    /// Ends the session on the server (best effort).
    pub fn close(self) {
        if self.session_id.is_some() {
            let _ = self.request("DELETE").call();
        }
    }
}

fn read_sse_reply(resp: ureq::Response, id: u64) -> Result<Value, McpError> {
    let reader = BufReader::new(resp.into_reader());
    let mut data = String::new();
    let check = |data: &mut String| -> Option<Value> {
        if data.is_empty() {
            return None;
        }
        let parsed = serde_json::from_str::<Value>(data).ok();
        data.clear();
        let v = parsed?;
        let hit = |m: &Value| {
            m.get("id").and_then(Value::as_u64) == Some(id)
                && (m.get("result").is_some() || m.get("error").is_some())
        };
        match v {
            Value::Array(items) => items.into_iter().find(hit),
            m if hit(&m) => Some(m),
            _ => None,
        }
    };
    for line in reader.lines() {
        let line = line.map_err(|e| McpError::Other(format!("conexão com o HeyGen caiu ({e})")))?;
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            if let Some(m) = check(&mut data) {
                return Ok(m);
            }
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        }
    }
    check(&mut data).ok_or_else(|| McpError::Other("o HeyGen fechou a conexão sem responder".into()))
}

/// Opens a session with a valid login, logging in or refreshing when needed
/// (as the original's OAuth provider did on its own).
pub fn connect(status: Status) -> Result<Session, String> {
    let mut stale: Option<String> = None;
    for _ in 0..2 {
        let token = auth::access_token(status, stale.as_deref())?;
        let mut session = Session::new(token.clone());
        match session.initialize() {
            Ok(()) => return Ok(session),
            Err(McpError::Unauthorized) => {
                crate::diag::log("HeyGen: o servidor MCP recusou o token (HTTP 401)");
                stale = Some(token)
            }
            Err(e) => {
                crate::diag::log(format!("ERRO: conexão com o servidor MCP falhou: {e}"));
                return Err(e.to_string());
            }
        }
    }
    Err("o HeyGen recusou o login. Clique em Sair e conecte de novo.".into())
}

/// Runs `f` with a session; one retry with a new token if the server refuses
/// the current one in the middle.
pub fn with_session<T>(
    status: Status,
    mut f: impl FnMut(&mut Session) -> Result<T, McpError>,
) -> Result<T, String> {
    let mut session = connect(status)?;
    match f(&mut session) {
        Ok(v) => {
            session.close();
            Ok(v)
        }
        Err(McpError::Unauthorized) => {
            let stale = session.token.clone();
            session.close();
            let token = auth::access_token(status, Some(&stale))?;
            let mut session = Session::new(token);
            session.initialize().map_err(|e| e.to_string())?;
            let out = f(&mut session).map_err(|e| e.to_string());
            session.close();
            out
        }
        Err(e) => {
            session.close();
            Err(e.to_string())
        }
    }
}

#[cfg(test)]
pub mod tests_support {
    use super::*;

    pub fn session_with_token(token: &str) -> Session {
        Session::new(token.to_string())
    }

    pub fn initialize(s: &mut Session) -> Result<(), McpError> {
        s.initialize()
    }
}

/// Read-only: lists HeyGen's tool schemas with a login already saved on this
/// computer. Never refreshes, never opens a browser, never writes the file.
#[cfg(test)]
#[test]
#[ignore]
fn live_list_tools_with_saved_login() {
    let saved: Value = std::fs::read_to_string(auth::token_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let Some(token) = saved.pointer("/tokens/access_token").and_then(Value::as_str) else {
        println!("no saved login; skipped");
        return;
    };
    let mut s = Session::new(token.to_string());
    match s.initialize() {
        Ok(()) => {}
        Err(e) => {
            println!("initialize: {e}");
            return;
        }
    }
    println!("protocol: {:?} session: {}", s.protocol, s.session_id.is_some());
    let tools = s.rpc("tools/list", json!({})).expect("tools/list");
    let wanted = [
        "get_current_user",
        "create_asset_upload",
        "complete_asset_upload",
        "create_video_from_image",
        "get_video",
    ];
    let list = tools.get("tools").and_then(Value::as_array).cloned().unwrap_or_default();
    println!("{} tools", list.len());
    for t in &list {
        let name = t.get("name").and_then(Value::as_str).unwrap_or("");
        if wanted.contains(&name) {
            println!("== {name}\n{}", serde_json::to_string(&t.get("inputSchema")).unwrap_or_default());
            if let Some(out) = t.get("outputSchema") {
                println!("-- output: {}", serde_json::to_string(out).unwrap_or_default());
            }
        }
    }
    s.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_reply_is_found() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"ok\":true}}\n\n";
        let resp = ureq::Response::new(200, "OK", body).unwrap();
        let m = read_sse_reply(resp, 3).unwrap();
        assert_eq!(m.pointer("/result/ok"), Some(&json!(true)));
    }
}
