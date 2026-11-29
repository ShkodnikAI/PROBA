//! Минимальный MCP-клиент поверх stdio: newline-delimited JSON-RPC 2.0.
//! Ограничение Н1.1: чтение блокирующее (движок отвечает быстро); таймауты
//! читателя и ретраи приходят в Н1.2 вместе с комплаенс-чекером.
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

pub struct McpConn {
    child: Child,
    stdin: ChildStdin,
    reader: BufReader<ChildStdout>,
    next_id: i64,
}

impl McpConn {
    pub fn spawn(binary: &Path, args: &[&str]) -> std::io::Result<Self> {
        let mut child = Command::new(binary)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");
        Ok(Self { child, stdin, reader: BufReader::new(stdout), next_id: 1 })
    }

    fn send(&mut self, msg: &Value) -> std::io::Result<()> {
        let mut s = msg.to_string();
        s.push('\n');
        self.stdin.write_all(s.as_bytes())?;
        self.stdin.flush()
    }

    fn recv(&mut self) -> Option<Value> {
        let mut line = String::new();
        if self.reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        serde_json::from_str(line.trim()).ok()
    }

    /// Запрос с ожиданием ответа по id; промежуточные уведомления пропускаются.
    pub fn request(&mut self, method: &str, params: Value) -> Option<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .ok()?;
        loop {
            let msg = self.recv()?;
            if msg.get("id").and_then(Value::as_i64) == Some(id) {
                return Some(msg);
            }
        }
    }

    pub fn notify(&mut self, method: &str) -> std::io::Result<()> {
        self.send(&json!({"jsonrpc":"2.0","method":method}))
    }

    pub fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
