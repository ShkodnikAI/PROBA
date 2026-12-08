//! Н1.4 (1.5): дифференциальный движок — H2 ред. 2 «diff публичной поверхности
//! во времени» (док. 02 п. 1.5, док. 12 §8.3). Сравнивает два снимка поверхности
//! цели: добавлено / удалено / изменено / перемещено. Маска динамического шума
//! отсекает карусельно-анимационный мусор (числа, даты, версии, пунктуация).
//! Требует утверждённой человеком таксономии (ворота Н1.4): без approve() не
//! запускается. Переименование по сходству и кратные прогоны — пункт 3.9 Волны 3.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;
use crate::collector::OutlinePayload;
use crate::evidence::{EvidenceStore, PayloadKind};
use crate::features::{normalize_label, FeatureRecord, Presence, STOP_TITLES};
use crate::project::Project;
use crate::taxonomy::{require_approved, Taxonomy};

/// Снимок публичной поверхности цели в одной точке времени.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceSnapshot {
    pub target_id: String,
    pub version: String,
    pub taken_at: i64,
    pub pages: Vec<OutlinePayload>,
}

impl SurfaceSnapshot {
    /// Из записей хранилища: все Outline-нагрузки цели указанной версии.
    pub fn from_store(
        store: &EvidenceStore,
        target_id: &str,
        version: &str,
    ) -> Result<Self, AdapterError> {
        let mut pages = Vec::new();
        let mut taken_at = 0i64;
        for rec in store.records_by_kind(PayloadKind::Outline)? {
            if rec.target_id != target_id || rec.target_version != version {
                continue;
            }
            let payload: OutlinePayload = serde_json::from_slice(&store.payload(&rec)?)
                .map_err(|e| AdapterError::Evidence(format!("разбор outline: {e}")))?;
            taken_at = taken_at.max(payload.fetched_at);
            pages.push(payload);
        }
        Ok(Self {
            target_id: target_id.to_string(),
            version: version.to_string(),
            taken_at,
            pages,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
    Moved,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub kind: DiffKind,
    pub label: String,
    pub taxonomy_code: Option<String>,
    pub path_old: Option<String>,
    pub path_new: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffReport {
    pub target_id: String,
    pub from_version: String,
    pub to_version: String,
    pub generated_at: i64,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub moved: usize,
    pub noise_filtered: usize,
    pub entries: Vec<DiffEntry>,
}

/// Маска динамического шума: метка из одних цифр/пунктуации, дата, версия,
/// счётчик карусели — не фичи (док. 02 п. 1.5: шум исключает ложные срабатывания).
pub fn is_noise(label: &str) -> bool {
    let t = label.trim();
    if t.is_empty() {
        return true;
    }
    let without_v = t.strip_prefix('v').or_else(|| t.strip_prefix('V')).unwrap_or(t);
    let has_alpha = t.chars().any(|c| c.is_alphabetic() && c != 'v' && c != 'V')
        || without_v.chars().any(|c| c.is_alphabetic());
    !has_alpha
}

/// Иерархические пути узлов страницы: «раздел > предки > метка».
/// Служебные заголовки остаются в стеке как контекст пути, но не становятся
/// самостоятельными записями диффа.
pub fn build_paths(page: &OutlinePayload) -> (Vec<(String, String)>, usize) {
    let section: &str = if page.section.is_empty() { "root" } else { page.section.as_str() };
    let mut stack: Vec<(u8, String)> = Vec::new(); // (level, normalized label)
    let mut out = Vec::new();
    let mut noise = 0usize;
    for node in &page.nodes {
        while let Some((lvl, _)) = stack.last() {
            if *lvl >= node.level {
                stack.pop();
            } else {
                break;
            }
        }
        let label = normalize_label(&node.title);
        let ancestors: Vec<&str> = stack.iter().map(|(_, l)| l.as_str()).collect();
        let path = if ancestors.is_empty() {
            section.to_string()
        } else {
            format!("{section} > {}", ancestors.join(" > "))
        };
        let keep = !is_noise(&label) && !STOP_TITLES.contains(&label.as_str()) && label.chars().count() >= 3;
        if is_noise(&label) {
            noise += 1;
        }
        if keep {
            out.push((label.clone(), path));
        }
        stack.push((node.level, label));
    }
    (out, noise)
}

#[derive(Debug)]
pub struct DiffEngine {
    tax: Taxonomy,
}

impl DiffEngine {
    /// Движок создаётся только при утверждённой человеком таксономии.
    pub fn new(project: &Project, tax: Taxonomy) -> Result<Self, AdapterError> {
        require_approved(project, &tax)?;
        Ok(Self { tax })
    }

    /// Diff двух снимков поверхности: добавлено / удалено / перемещено.
    pub fn diff(&self, old: &SurfaceSnapshot, new: &SurfaceSnapshot) -> Result<DiffReport, AdapterError> {
        if old.target_id != new.target_id {
            return Err(AdapterError::Project(format!(
                "дифф разных целей не имеет смысла: {} vs {}",
                old.target_id, new.target_id
            )));
        }
        let collect = |snap: &SurfaceSnapshot| -> (HashMap<String, Vec<String>>, usize) {
            let mut by_label: HashMap<String, Vec<String>> = HashMap::new();
            let mut noise = 0usize;
            for page in &snap.pages {
                let (entries, n) = build_paths(page);
                noise += n;
                for (label, path) in entries {
                    by_label.entry(label).or_default().push(path);
                }
            }
            (by_label, noise)
        };
        let (old_map, noise_old) = collect(old);
        let (new_map, noise_new) = collect(new);

        let mut entries: Vec<DiffEntry> = Vec::new();
        let code_for = |label: &str| self.tax.classify(label).map(|c| c.code);

        for (label, new_paths) in &new_map {
            match old_map.get(label) {
                None => {
                    entries.push(DiffEntry {
                        kind: DiffKind::Added,
                        label: label.clone(),
                        taxonomy_code: code_for(label),
                        path_old: None,
                        path_new: Some(new_paths[0].clone()),
                        note: None,
                    });
                }
                Some(old_paths) => {
                    let common = new_paths.iter().any(|p| old_paths.contains(p));
                    if !common {
                        entries.push(DiffEntry {
                            kind: DiffKind::Moved,
                            label: label.clone(),
                            taxonomy_code: code_for(label),
                            path_old: Some(old_paths[0].clone()),
                            path_new: Some(new_paths[0].clone()),
                            note: None,
                        });
                    }
                    // общее место есть — фича на месте; дубли путей не событие v1
                }
            }
        }
        for (label, old_paths) in &old_map {
            if !new_map.contains_key(label) {
                entries.push(DiffEntry {
                    kind: DiffKind::Removed,
                    label: label.clone(),
                    taxonomy_code: code_for(label),
                    path_old: Some(old_paths[0].clone()),
                    path_new: None,
                    note: None,
                });
            }
        }
        entries.sort_by(|a, b| {
            let ord = |k: DiffKind| match k {
                DiffKind::Added => 0,
                DiffKind::Removed => 1,
                DiffKind::Moved => 2,
                DiffKind::Changed => 3,
            };
            (ord(a.kind), &a.label).cmp(&(ord(b.kind), &b.label))
        });
        let count = |k: DiffKind| entries.iter().filter(|e| e.kind == k).count();
        Ok(DiffReport {
            target_id: old.target_id.clone(),
            from_version: old.version.clone(),
            to_version: new.version.clone(),
            generated_at: Project::now_unix(),
            added: count(DiffKind::Added),
            removed: count(DiffKind::Removed),
            changed: 0,
            moved: count(DiffKind::Moved),
            noise_filtered: noise_old + noise_new,
            entries,
        })
    }

    /// Изменено: та же фича (сигнатура) сменила присутствие/уверенность.
    pub fn diff_features(&self, old: &[FeatureRecord], new: &[FeatureRecord]) -> Vec<DiffEntry> {
        let mut out = Vec::new();
        for n in new {
            if let Some(o) = old.iter().find(|o| o.signature == n.signature) {
                if o.presence != n.presence {
                    out.push(DiffEntry {
                        kind: DiffKind::Changed,
                        label: n.label.clone(),
                        taxonomy_code: n.taxonomy_code.clone(),
                        path_old: None,
                        path_new: None,
                        note: Some(format!(
                            "presence: {} → {}",
                            presence_str(o.presence),
                            presence_str(n.presence)
                        )),
                    });
                }
            }
        }
        out.sort_by(|a, b| a.label.cmp(&b.label));
        out
    }
}

fn presence_str(p: Presence) -> &'static str {
    match p {
        Presence::Has => "has",
        Presence::Partial => "partial",
        Presence::Absent => "absent",
        Presence::Unknown => "unknown",
    }
}

impl DiffReport {
    /// Сохранить отчёт диффа в reports/ проекта (JSON).
    pub fn save(&self, project: &Project) -> Result<std::path::PathBuf, AdapterError> {
        let sanitize = |s: &str| -> String {
            s.chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                .collect()
        };
        let name = format!(
            "diff_{}_{}_{}.json",
            sanitize(&self.target_id),
            sanitize(&self.from_version),
            sanitize(&self.to_version)
        );
        let path = project.dir("reports").join(name);
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| AdapterError::Evidence(e.to_string()))?;
        std::fs::write(&path, body)?;
        Ok(path)
    }
}
