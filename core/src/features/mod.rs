//! Н1.3 (1.4): экстрактор фич с уровнем уверенности (док. 06 §2.2, §2.5).
//! Вход — evidence-записи (заявленная иерархия коллектора 1.15 и, позже,
//! наблюдения поверхности); выход — `FeatureRecord`: наша нормализованная
//! формулировка, присутствие, уверенность, ссылки на доказательства, сигнатура
//! для устойчивой идентичности между целями и версиями.
//! Правило честности: уверенность <0.5 выводится как `Unknown`, а не `Absent` —
//! мы не выдаём незнание за отрицательный результат (док. 06 §2.5).
//! Таксономия (Н1.4) добавит `taxonomy_code`; сейчас поле остаётся пустым.
use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;
use crate::collector::OutlinePayload;
use crate::evidence::{sha256_hex, EvidenceRecord, EvidenceStore, PayloadKind};

/// Присутствие фичи у цели.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Presence {
    Has,
    Partial,
    Absent,
    Unknown,
}

/// Источник знания о фиче; надёжность метода — множитель уверенности.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// Цель сама о себе пишет (коллектор 1.15).
    Declared,
    /// Наблюдение публичной поверхности (движок, Н1.4+).
    Observed,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "declared",
            Self::Observed => "observed",
        }
    }
    pub fn parse(s: &str) -> Result<Self, AdapterError> {
        Ok(match s {
            "declared" => Self::Declared,
            "observed" => Self::Observed,
            other => return Err(AdapterError::Evidence(format!("неизвестный источник {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeatureRecord {
    pub feature_id: String, // GAP-0001
    pub label: String,      // наша формулировка, не чужая
    pub taxonomy_code: Option<String>,
    pub presence: Presence,
    pub confidence: f32,
    pub evidence: Vec<u64>,
    pub signature: String,
    pub source_kind: SourceKind,
}

/// Стоп-слова: служебные заголовки разделов, не фичи.
pub const STOP_TITLES: &[&str] = &[
    "главная", "home", "overview", "введение", "introduction", "getting started",
    "о нас", "about", "about us", "контакты", "contacts", "contact", "blog", "блог",
    "docs", "документация", "documentation", "pricing", "цены", "login", "sign in",
    "sign up", "register", "menu", "меню", "whats new", "what's new", "новости", "news",
    "changelog", "faq", "вопросы и ответы",
];

/// Нормализация формулировки: регистр, пробелы, хвостовая пунктуация.
pub fn normalize_label(title: &str) -> String {
    let mut s = title.to_lowercase();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    while let Some(stripped) = s.strip_suffix(['.', '!', '?', ',', ':', ';']) {
        s = stripped.trim_end().to_string();
    }
    s
}

/// Сигнатура: устойчивая идентичность фичи между целями и версиями
/// (структурная сигнатура из графа придёт в Н1.4, пока — по формулировке).
pub fn signature_of(label: &str) -> String {
    sha256_hex(label.as_bytes())[..16].to_string()
}

/// Комбинация уверенностей независимых записей (noisy-OR, док. 06 §2.5:
/// «число независимых evidence-записей × надёжность метода»).
pub fn combine(confidences: impl Iterator<Item = f32>) -> f32 {
    let mut not = 1.0f32;
    for c in confidences {
        not *= (1.0 - c.clamp(0.0, 1.0)).max(0.0);
    }
    1.0 - not
}

pub struct Extractor<'a> {
    store: &'a EvidenceStore,
}

impl<'a> Extractor<'a> {
    pub fn new(store: &'a EvidenceStore) -> Self {
        Self { store }
    }

    /// Из всех Outline-записей хранилища — нормализованные фичи.
    pub fn extract_all_outlines(&self) -> Result<Vec<FeatureRecord>, AdapterError> {
        let records = self.store.records_by_kind(PayloadKind::Outline)?;
        self.extract_from(&records)
    }

    /// Из указанного набора записей — нормализованные фичи; слияние по сигнатуре:
    /// одна формулировка из разных источников = одна фича с объединёнными
    /// доказательствами и комбинированной уверенностью.
    pub fn extract_from(&self, records: &[EvidenceRecord]) -> Result<Vec<FeatureRecord>, AdapterError> {
        // signature → (label, source_kind, evidence ids, confidence по записям)
        let mut merged: Vec<FeatureRecord> = Vec::new();
        for rec in records {
            let payload = self.store.payload(rec)?;
            let outline: OutlinePayload = serde_json::from_slice(&payload)
                .map_err(|e| AdapterError::Evidence(format!("разбор outline-нагрузки: {e}")))?;
            let rec_id = rec
                .ext_id
                .strip_prefix("EV-")
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
            let source_kind = if rec.tool.starts_with("collector") {
                SourceKind::Declared
            } else {
                SourceKind::Observed
            };
            for node in &outline.nodes {
                let label = normalize_label(&node.title);
                if label.chars().count() < 3 || STOP_TITLES.contains(&label.as_str()) {
                    continue;
                }
                let sig = signature_of(&label);
                if let Some(f) = merged.iter_mut().find(|f| f.signature == sig) {
                    if !f.evidence.contains(&rec_id) {
                        f.evidence.push(rec_id);
                    }
                    continue;
                }
                merged.push(FeatureRecord {
                    feature_id: String::new(), // присваивается хранилищем
                    label,
                    taxonomy_code: None, // таксономия — Н1.4
                    presence: Presence::Has,
                    confidence: rec.confidence,
                    evidence: vec![rec_id],
                    signature: sig,
                    source_kind,
                });
            }
        }
        // пересчёт уверенности по независимым записям + правило «<0.5 → Unknown»
        for f in &mut merged {
            let mut confs = Vec::new();
            for id in &f.evidence {
                if let Some(rec) = records.iter().find(|r| {
                    r.ext_id.strip_prefix("EV-").and_then(|n| n.parse::<u64>().ok()) == Some(*id)
                }) {
                    confs.push(rec.confidence);
                }
            }
            f.confidence = combine(confs.into_iter());
            if f.confidence < 0.5 {
                f.presence = Presence::Unknown;
            }
        }
        merged.sort_by(|a, b| a.signature.cmp(&b.signature));
        let mut saved = Vec::new();
        for f in merged {
            saved.push(self.store.save_feature(f)?);
        }
        Ok(saved)
    }
}

/// Таблица `features` живёт в store.db (док. 06 §2.4); SQL — здесь, схема — в
/// `EvidenceStore::open`. Слияние по сигнатуре: одна формулировка = одна фича.
impl EvidenceStore {
    pub fn save_feature(&self, f: FeatureRecord) -> Result<FeatureRecord, AdapterError> {
        let ev = serde_json::to_string(&f.evidence)
            .map_err(|e| AdapterError::Evidence(e.to_string()))?;
        let presence = match f.presence {
            Presence::Has => "has",
            Presence::Partial => "partial",
            Presence::Absent => "absent",
            Presence::Unknown => "unknown",
        };
        let existing: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, feature_id FROM features WHERE signature = ?1",
                rusqlite::params![f.signature],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((id, feature_id)) = existing {
            self.conn.execute(
                "UPDATE features SET label = ?1, taxonomy_code = ?2, presence = ?3, confidence = ?4, evidence = ?5, source_kind = ?6 WHERE id = ?7",
                rusqlite::params![f.label, f.taxonomy_code, presence, f.confidence, ev, f.source_kind.as_str(), id],
            )?;
            return Ok(FeatureRecord { feature_id, ..f });
        }
        self.conn.execute(
            "INSERT INTO features (feature_id, label, taxonomy_code, presence, confidence, evidence, signature, source_kind)
             VALUES ('', ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![f.label, f.taxonomy_code, presence, f.confidence, ev, f.signature, f.source_kind.as_str()],
        )?;
        let id = self.conn.last_insert_rowid();
        let feature_id = format!("GAP-{id:04}");
        self.conn.execute(
            "UPDATE features SET feature_id = ?1 WHERE id = ?2",
            rusqlite::params![feature_id, id],
        )?;
        Ok(FeatureRecord { feature_id, ..f })
    }

    pub fn features(&self) -> Result<Vec<FeatureRecord>, AdapterError> {
        let mut st = self.conn.prepare(
            "SELECT feature_id, label, taxonomy_code, presence, confidence, evidence, signature, source_kind FROM features ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, f64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (feature_id, label, taxonomy_code, presence, confidence, evidence, signature, source_kind) = row?;
            let presence = match presence.as_str() {
                "has" => Presence::Has,
                "partial" => Presence::Partial,
                "absent" => Presence::Absent,
                _ => Presence::Unknown,
            };
            let evidence: Vec<u64> = serde_json::from_str(&evidence)
                .map_err(|e| AdapterError::Evidence(e.to_string()))?;
            out.push(FeatureRecord {
                feature_id,
                label,
                taxonomy_code,
                presence,
                confidence: confidence as f32,
                evidence,
                signature,
                source_kind: SourceKind::parse(&source_kind)?,
            });
        }
        Ok(out)
    }
}
