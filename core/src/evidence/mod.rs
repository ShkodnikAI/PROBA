//! Н1.2 (1.2): хранилище доказательств (док. 06 §2.4).
//! Полезная нагрузка — контент-адресованное хранилище `cas/` (только измерения и
//! метаданные, чужие бинарники не хранятся), реестр — `store.db` (SQLite).
//! Режим всегда clean-room (константа, альтернативы нет — Д1, C9);
//! ограничения метода обязательны (принудительная честность).
//! PII-редакция по умолчанию — на границе недоверенного текста: `add_text`
//! (текстовые нагрузки) и коллектор 1.15 (текст страниц до извлечения).
use std::fs;
use std::path::PathBuf;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::adapter::AdapterError;
use crate::pii;
use crate::project::Project;

/// Режим анализа — константа: у чистой комнаты нет альтернативы (Д1, C9).
pub const MODE_CLEAN_ROOM: &str = "clean-room";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PayloadKind {
    Measurements,
    Inventory,
    Graph,
    Outline,
    ScreenshotHash,
}

impl PayloadKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Measurements => "measurements",
            Self::Inventory => "inventory",
            Self::Graph => "graph",
            Self::Outline => "outline",
            Self::ScreenshotHash => "screenshot-hash",
        }
    }
    pub fn parse(s: &str) -> Result<Self, AdapterError> {
        Ok(match s {
            "measurements" => Self::Measurements,
            "inventory" => Self::Inventory,
            "graph" => Self::Graph,
            "outline" => Self::Outline,
            "screenshot-hash" => Self::ScreenshotHash,
            other => {
                return Err(AdapterError::Evidence(format!(
                    "неизвестный вид полезной нагрузки {other}"
                )))
            }
        })
    }
}

/// Запись доказательства: расширяет запись движка, не заменяет её (док. 06 §2.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub ext_id: String, // EV-00001
    pub tool: String,
    pub target_id: String,
    pub target_version: String,
    pub sha256: String,
    pub mode: String, // всегда MODE_CLEAN_ROOM
    pub confidence: f32,
    pub limitations: Vec<String>,
    pub observed_at: i64, // unix-секунды
    pub payload_kind: PayloadKind,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

pub struct EvidenceStore {
    pub(crate) conn: Connection,
    cas: PathBuf,
}

struct RawRow {
    ext_id: String,
    tool: String,
    target_id: String,
    target_version: String,
    sha256: String,
    mode: String,
    confidence: f64,
    limitations: String,
    observed_at: i64,
    payload_kind: String,
}

impl EvidenceStore {
    pub fn open(project: &Project) -> Result<Self, AdapterError> {
        let cas = project.dir("cas");
        fs::create_dir_all(&cas)?;
        let conn = Connection::open(project.root.join("store.db"))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS evidence (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ext_id TEXT NOT NULL UNIQUE,
                tool TEXT NOT NULL,
                target_id TEXT NOT NULL,
                target_version TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                mode TEXT NOT NULL,
                confidence REAL NOT NULL,
                limitations TEXT NOT NULL,
                observed_at INTEGER NOT NULL,
                payload_kind TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS journal (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                ts INTEGER NOT NULL,
                kind TEXT NOT NULL,
                body TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ip_gate (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                feature_id TEXT NOT NULL UNIQUE,
                borrow_level TEXT NOT NULL,
                layers TEXT NOT NULL,
                risk INTEGER NOT NULL,
                reinterpretation_id INTEGER,
                verdict TEXT NOT NULL,
                decided_by TEXT NOT NULL,
                decided_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS features (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                feature_id TEXT NOT NULL UNIQUE,
                label TEXT NOT NULL,
                taxonomy_code TEXT,
                presence TEXT NOT NULL,
                confidence REAL NOT NULL,
                evidence TEXT NOT NULL,
                signature TEXT NOT NULL UNIQUE,
                source_kind TEXT NOT NULL
            );",
        )?;
        Ok(Self { conn, cas })
    }

    /// Путь контент-адресованного объекта: `cas/<первые 2 hex>/<sha256>`.
    pub fn cas_path(&self, sha: &str) -> PathBuf {
        self.cas.join(&sha[..2]).join(sha)
    }

    pub fn add(
        &self,
        tool: &str,
        target_id: &str,
        target_version: &str,
        confidence: f32,
        limitations: &[String],
        payload_kind: PayloadKind,
        payload: &[u8],
    ) -> Result<EvidenceRecord, AdapterError> {
        if limitations.is_empty() {
            return Err(AdapterError::Evidence(
                "limitations пусты: запись без честных границ метода не принимается".into(),
            ));
        }
        if !(0.0..=1.0).contains(&confidence) {
            return Err(AdapterError::Evidence(format!(
                "уверенность {confidence} вне [0, 1]"
            )));
        }
        let sha = sha256_hex(payload);
        let path = self.cas_path(&sha);
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, payload)?;
        }
        let observed_at = Project::now_unix();
        let lim = serde_json::to_string(limitations)
            .map_err(|e| AdapterError::Evidence(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO evidence (ext_id, tool, target_id, target_version, sha256, mode, confidence, limitations, observed_at, payload_kind)
             VALUES ('', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![tool, target_id, target_version, sha, MODE_CLEAN_ROOM, confidence, lim, observed_at, payload_kind.as_str()],
        )?;
        let id = self.conn.last_insert_rowid();
        let ext_id = format!("EV-{id:05}");
        self.conn
            .execute("UPDATE evidence SET ext_id = ?1 WHERE id = ?2", params![ext_id, id])?;
        Ok(EvidenceRecord {
            ext_id,
            tool: tool.to_string(),
            target_id: target_id.to_string(),
            target_version: target_version.to_string(),
            sha256: sha,
            mode: MODE_CLEAN_ROOM.to_string(),
            confidence,
            limitations: limitations.to_vec(),
            observed_at,
            payload_kind,
        })
    }

    /// Текстовый вход по умолчанию (док. 15 слой 4): PII-редакция ДО записи.
    /// Структурированные нагрузки (JSON, собранный нашим кодом из уже
    /// отредактированных полей) идут через `add` — слепая редакция целого
    /// JSON ломала бы числа (метки времени, версии), это честная граница.
    pub fn add_text(
        &self,
        tool: &str,
        target_id: &str,
        target_version: &str,
        confidence: f32,
        limitations: &[String],
        payload_kind: PayloadKind,
        text: &str,
    ) -> Result<EvidenceRecord, AdapterError> {
        let r = pii::redact(text);
        if r.total > 0 {
            self.journal(
                "pii_redaction",
                &format!(
                    "tool={tool} target={target_id}@{target_version} замаскировано {}",
                    r.describe()
                ),
            )?;
        }
        self.add(tool, target_id, target_version, confidence, limitations, payload_kind, r.text.as_bytes())
    }

    pub fn get(&self, id: u64) -> Result<EvidenceRecord, AdapterError> {
        let raw: RawRow = self.conn.query_row(
            "SELECT ext_id, tool, target_id, target_version, sha256, mode, confidence, limitations, observed_at, payload_kind FROM evidence WHERE id = ?1",
            params![id],
            |r| {
                Ok(RawRow {
                    ext_id: r.get(0)?,
                    tool: r.get(1)?,
                    target_id: r.get(2)?,
                    target_version: r.get(3)?,
                    sha256: r.get(4)?,
                    mode: r.get(5)?,
                    confidence: r.get(6)?,
                    limitations: r.get(7)?,
                    observed_at: r.get(8)?,
                    payload_kind: r.get(9)?,
                })
            },
        )?;
        let limitations: Vec<String> = serde_json::from_str(&raw.limitations)
            .map_err(|e| AdapterError::Evidence(e.to_string()))?;
        Ok(EvidenceRecord {
            ext_id: raw.ext_id,
            tool: raw.tool,
            target_id: raw.target_id,
            target_version: raw.target_version,
            sha256: raw.sha256,
            mode: raw.mode,
            confidence: raw.confidence as f32,
            limitations,
            observed_at: raw.observed_at,
            payload_kind: PayloadKind::parse(&raw.payload_kind)?,
        })
    }

    pub fn payload(&self, rec: &EvidenceRecord) -> Result<Vec<u8>, AdapterError> {
        Ok(fs::read(self.cas_path(&rec.sha256))?)
    }

    /// Целостность: пересчёт sha256 объекта в cas против записи реестра.
    pub fn verify(&self, id: u64) -> Result<bool, AdapterError> {
        let rec = self.get(id)?;
        let path = self.cas_path(&rec.sha256);
        if !path.exists() {
            return Ok(false);
        }
        Ok(sha256_hex(&fs::read(&path)?) == rec.sha256)
    }

    pub fn count(&self) -> Result<u64, AdapterError> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM evidence", [], |r| r.get(0))?)
    }

    /// Все записи указанного вида полезной нагрузки (порядок вставки).
    pub fn records_by_kind(&self, kind: PayloadKind) -> Result<Vec<EvidenceRecord>, AdapterError> {
        let mut st = self
            .conn
            .prepare("SELECT id FROM evidence WHERE payload_kind = ?1 ORDER BY id")?;
        let ids: Vec<u64> = st
            .query_map(params![kind.as_str()], |r| r.get(0))?
            .collect::<Result<Vec<u64>, _>>()?;
        ids.into_iter().map(|id| self.get(id)).collect()
    }

    pub fn journal(&self, kind: &str, body: &str) -> Result<i64, AdapterError> {
        self.conn.execute(
            "INSERT INTO journal (ts, kind, body) VALUES (?1, ?2, ?3)",
            params![Project::now_unix(), kind, body],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn journal_entries(&self, kind: &str) -> Result<Vec<(i64, String)>, AdapterError> {
        let mut st = self
            .conn
            .prepare("SELECT ts, body FROM journal WHERE kind = ?1 ORDER BY seq")?;
        let rows = st.query_map(params![kind], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}
