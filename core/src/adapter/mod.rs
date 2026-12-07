//! Н1.1 (1.1): оркестратор-адаптер движка чистой комнаты.
//! Движок вызывается как внешний процесс (`craft-anything-cli mcp`), контракт — JSON;
//! шелл не используется (exec-аргументы), версия пиннуется до первого запроса.
pub mod mcp;

use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use mcp::McpConn;

/// Версия протокола MCP движка 0.3.0 (сверена по пилоту S0.5).
pub const PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Debug)]
pub enum AdapterError {
    Io(std::io::Error),
    Handshake,
    VersionMismatch { got: String, want: String },
    Project(String),
    Evidence(String),
    Compliance(String),
    NotPermitted(String),
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdapterError::Io(e) => write!(f, "io: {e}"),
            AdapterError::Handshake => write!(f, "MCP handshake не состоялся"),
            AdapterError::VersionMismatch { got, want } => {
                write!(f, "версия движка {got} != закреплённой {want}; бинарник отклонён")
            }
            AdapterError::Project(s) => write!(f, "модель проекта: {s}"),
            AdapterError::Evidence(s) => write!(f, "хранилище доказательств: {s}"),
            AdapterError::Compliance(s) => write!(f, "комплаенс: {s}"),
            AdapterError::NotPermitted(t) => {
                write!(f, "NotPermittedByPolicy: инструмент {t} вне белого списка")
            }
        }
    }
}

impl From<std::io::Error> for AdapterError {
    fn from(e: std::io::Error) -> Self {
        AdapterError::Io(e)
    }
}

impl From<rusqlite::Error> for AdapterError {
    fn from(e: rusqlite::Error) -> Self {
        AdapterError::Evidence(e.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolMeta {
    pub name: String,
    pub description: String,
}

/// Белый список инструментов адаптера (док. 06 §2.3): всё, что не в нём,
/// отклоняется ДО вызова процесса. `rebuild*` запрещён безусловно (C9).
pub const ALLOWED_TOOLS: &[&str] = &["list_toolsets", "enable_toolset", "web_page_show"];

pub struct EngineAdapter {
    conn: McpConn,
    pub server_info: Value,
    pub binary: PathBuf,
}

impl EngineAdapter {
    /// Проверка пина → spawn → initialize → initialized. Любое отклонение версии = отказ.
    pub fn connect(binary: &Path) -> Result<Self, AdapterError> {
        crate::pins::ensure_ca_version(binary)?;
        let mut conn = McpConn::spawn(binary, &["mcp"])?;
        let resp = conn
            .request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {"name": "sproba-core", "version": env!("CARGO_PKG_VERSION")}
                }),
            )
            .ok_or(AdapterError::Handshake)?;
        let server_info = resp
            .get("result")
            .and_then(|r| r.get("serverInfo"))
            .cloned()
            .unwrap_or(Value::Null);
        conn.notify("notifications/initialized")?;
        Ok(Self { conn, server_info, binary: binary.to_path_buf() })
    }

    pub fn tools(&mut self) -> Result<Vec<ToolMeta>, AdapterError> {
        let resp = self
            .conn
            .request("tools/list", json!({}))
            .ok_or(AdapterError::Handshake)?;
        let tools = resp
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(tools
            .iter()
            .map(|t| ToolMeta {
                name: t.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                description: t
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
            .collect())
    }

    /// Вызов инструмента движка: белый список → tools/call → результат.
    pub fn call_tool(&mut self, name: &str, args: &Value) -> Result<Value, AdapterError> {
        if name.starts_with("rebuild") || !ALLOWED_TOOLS.contains(&name) {
            return Err(AdapterError::NotPermitted(name.to_string()));
        }
        let resp = self
            .conn
            .request("tools/call", json!({ "name": name, "arguments": args }))
            .ok_or(AdapterError::Handshake)?;
        if let Some(err) = resp.get("error") {
            return Err(AdapterError::Project(err.to_string()));
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    pub fn close(self) {
        self.conn.kill();
    }
}
