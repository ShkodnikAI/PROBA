//! Н1.2 (1.3): онбординг цели — ровно 4 шага (док. 04 §«цель добавляется за 4 шага»):
//! 1) вид цели, 2) идентификация (идентификатор + версия), 3) комплаенс-проверка
//! (для Url обязательна), 4) регистрация (sha256 артефакта или дескриптора,
//! `targets/T-NNN.json`). Возражающая цель не регистрируется; обход — только явное
//! решение пользователя с записью в журнал (док. 15 §5, пункт 1.16).
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::adapter::AdapterError;
use crate::compliance::{describe_signals, ComplianceReport, Verdict};
use crate::evidence::{sha256_hex, EvidenceStore};
use crate::project::{today, Project};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Url,
    Apk,
    Folder,
    Har,
}

impl TargetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Apk => "apk",
            Self::Folder => "folder",
            Self::Har => "har",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub version: String,
    pub sha256: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetRecord {
    pub id: String, // T-001
    pub kind: TargetKind,
    pub identifier: String,
    pub version: String,
    pub sha256: String,
    pub created: String,
    /// Явное решение пользователя в ответ на возражение сайта (запись против него самого).
    pub override_note: Option<String>,
    pub compliance: Option<ComplianceReport>,
    pub history: Vec<HistoryEntry>,
}

pub struct Onboarding {
    kind: TargetKind,
    identifier: String,
    version: String,
    compliance: Option<ComplianceReport>,
    override_note: Option<String>,
}

impl Onboarding {
    /// Шаг 1/4: вид цели.
    pub fn step1_kind(kind: TargetKind) -> Self {
        Self {
            kind,
            identifier: String::new(),
            version: String::new(),
            compliance: None,
            override_note: None,
        }
    }

    /// Шаг 2/4: идентификация — идентификатор (URL/пакет/путь) и версия.
    pub fn step2_identity(mut self, identifier: &str, version: &str) -> Result<Self, AdapterError> {
        if identifier.trim().is_empty() || version.trim().is_empty() {
            return Err(AdapterError::Project(
                "шаг 2: идентификатор и версия обязательны".into(),
            ));
        }
        self.identifier = identifier.trim().to_string();
        self.version = version.trim().to_string();
        Ok(self)
    }

    /// Шаг 3/4: комплаенс. Возражающий сайт → отказ: автоматическое наблюдение
    /// запрещено (Д1; док. 15 §1.2 — opt-out есть условие TDM-исключения).
    pub fn step3_compliance(mut self, report: ComplianceReport) -> Result<Self, AdapterError> {
        if self.kind == TargetKind::Url && report.verdict == Verdict::Denied {
            return Err(AdapterError::Compliance(format!(
                "цель не зарегистрирована: сайт возражает ({}); обход возможен только явным решением пользователя (step3_override_denial)",
                describe_signals(&report.signals)
            )));
        }
        self.compliance = Some(report);
        Ok(self)
    }

    /// Шаг 3/4 (обход): явное решение пользователя с причиной. Причина обязательна —
    /// запись попадает в журнал и работает против принявшего решение (док. 15 §5).
    pub fn step3_override_denial(
        mut self,
        report: ComplianceReport,
        reason: &str,
    ) -> Result<Self, AdapterError> {
        if reason.trim().is_empty() {
            return Err(AdapterError::Compliance(
                "явное решение без причины не принимается".into(),
            ));
        }
        self.override_note = Some(format!("явное решение пользователя: {}", reason.trim()));
        self.compliance = Some(report);
        Ok(self)
    }

    /// Шаг 4/4: регистрация. sha256 — из артефакта (файл/папка), если он дан,
    /// иначе из канонического дескриптора {вид, идентификатор, версия}.
    /// Та же цель (вид+идентификатор) → новая версия уходит в историю, id сохраняется.
    pub fn step4_register(
        self,
        project: &Project,
        artifact: Option<&Path>,
    ) -> Result<TargetRecord, AdapterError> {
        if self.identifier.is_empty() || self.version.is_empty() {
            return Err(AdapterError::Project("шаг 4: сначала шаг 2 (идентификация)".into()));
        }
        if self.kind == TargetKind::Url && self.compliance.is_none() {
            return Err(AdapterError::Compliance(
                "Url-цель без комплаенс-проверки не регистрируется (шаг 3 обязателен)".into(),
            ));
        }
        let sha = match artifact {
            Some(p) => hash_path(p)?,
            None => descriptor_sha(self.kind, &self.identifier, &self.version),
        };
        let denied = self
            .compliance
            .as_ref()
            .map(|c| c.verdict == Verdict::Denied)
            .unwrap_or(false);

        if let Some(mut rec) = find_by_identifier(project, self.kind, &self.identifier)? {
            rec.history.push(HistoryEntry {
                version: rec.version.clone(),
                sha256: rec.sha256.clone(),
                date: rec.created.clone(),
            });
            rec.version = self.version.clone();
            rec.sha256 = sha;
            rec.created = today();
            if self.compliance.is_some() {
                rec.compliance = self.compliance.clone();
            }
            if self.override_note.is_some() {
                rec.override_note = self.override_note.clone();
            }
            if denied {
                journal_override(project, &rec)?;
            }
            write_record(project, &rec)?;
            return Ok(rec);
        }

        let rec = TargetRecord {
            id: next_id(project)?,
            kind: self.kind,
            identifier: self.identifier,
            version: self.version,
            sha256: sha,
            created: today(),
            override_note: self.override_note,
            compliance: self.compliance,
            history: Vec::new(),
        };
        if denied {
            journal_override(project, &rec)?;
        }
        write_record(project, &rec)?;
        Ok(rec)
    }
}

fn journal_override(project: &Project, rec: &TargetRecord) -> Result<(), AdapterError> {
    let note = rec.override_note.clone().unwrap_or_default();
    let body = format!(
        "target={} identifier={} version={} {}",
        rec.id, rec.identifier, rec.version, note
    );
    let store = EvidenceStore::open(project)?;
    store.journal("compliance_override", &body)?;
    project.append_decision(&format!("{} COMPLIANCE-OVERRIDE {}", rec.created, body))?;
    Ok(())
}

fn record_path(project: &Project, id: &str) -> std::path::PathBuf {
    project.dir("targets").join(format!("{id}.json"))
}

fn write_record(project: &Project, rec: &TargetRecord) -> Result<(), AdapterError> {
    let body = serde_json::to_string_pretty(rec)
        .map_err(|e| AdapterError::Project(e.to_string()))?;
    fs::write(record_path(project, &rec.id), body)?;
    Ok(())
}

pub fn load(project: &Project, id: &str) -> Result<TargetRecord, AdapterError> {
    let raw = fs::read_to_string(record_path(project, id))
        .map_err(|_| AdapterError::Project(format!("цель {id} не найдена")))?;
    serde_json::from_str(&raw).map_err(|e| AdapterError::Project(e.to_string()))
}

pub fn all(project: &Project) -> Result<Vec<TargetRecord>, AdapterError> {
    let mut out = Vec::new();
    let dir = project.dir("targets");
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Some(id) = path.file_stem().and_then(|s| s.to_str()) {
                out.push(load(project, id)?);
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

pub fn count(project: &Project) -> Result<usize, AdapterError> {
    Ok(all(project)?.len())
}

fn find_by_identifier(
    project: &Project,
    kind: TargetKind,
    identifier: &str,
) -> Result<Option<TargetRecord>, AdapterError> {
    Ok(all(project)?
        .into_iter()
        .find(|r| r.kind == kind && r.identifier == identifier))
}

fn next_id(project: &Project) -> Result<String, AdapterError> {
    let max = all(project)?
        .iter()
        .filter_map(|r| r.id.strip_prefix("T-").and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    Ok(format!("T-{:03}", max + 1))
}

fn descriptor_sha(kind: TargetKind, identifier: &str, version: &str) -> String {
    let canonical = serde_json::json!({
        "kind": kind.as_str(),
        "identifier": identifier,
        "version": version,
    })
    .to_string();
    sha256_hex(canonical.as_bytes())
}

/// sha256 артефакта: файл — хеш байтов; папка — детерминированный хеш состава
/// (отсортированные относительные пути + хеши файлов).
pub fn hash_path(p: &Path) -> Result<String, AdapterError> {
    if p.is_file() {
        return Ok(sha256_hex(&fs::read(p)?));
    }
    if !p.is_dir() {
        return Err(AdapterError::Project(format!("артефакт не найден: {}", p.display())));
    }
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    collect(p, p, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = Sha256::new();
    for (rel, full) in &files {
        h.update(rel.as_bytes());
        h.update(b"\n");
        h.update(sha256_hex(&fs::read(full)?).as_bytes());
        h.update(b"\n");
    }
    Ok(hex::encode(h.finalize()))
}

fn collect(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, std::path::PathBuf)>,
) -> Result<(), AdapterError> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, out)?;
        } else {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| AdapterError::Project(e.to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Ok(())
}
