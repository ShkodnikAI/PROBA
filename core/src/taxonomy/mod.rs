//! Н1.4 (1.12): таксономия v1 — слой L2, «это и есть продукт» (док. 02 п. 1.12).
//! Справочник фич на 3 категории (продуктивность, привычки/трекеры, инструменты
//! разработчика): иерархия (parent), синонимы RU/EN (aliases), правила нормализации.
//! Сопоставление — первый проход идентичности фичи (док. 06 §2.5, уровень 1).
//! Ворота Н1.4: таксономию утверждает ЧЕЛОВЕК — approve() пишет pin в project.toml,
//! решение — в decisions.log и журнал store.db; DiffEngine без утверждения не работает.
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;
use crate::evidence::EvidenceStore;
use crate::features::normalize_label;
use crate::project::Project;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxonomyEntry {
    pub code: String,
    pub label: String,
    pub category: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxonomyFile {
    pub taxonomy: TaxonomyHeader,
    pub entry: Vec<TaxonomyEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxonomyHeader {
    pub id: String,
    pub version: String,
    pub categories: Vec<String>,
    #[serde(default)]
    pub normalization: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Taxonomy {
    pub id: String,
    pub version: String,
    pub categories: Vec<String>,
    pub normalization: Vec<String>,
    pub entries: Vec<TaxonomyEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Classification {
    pub code: String,
    /// Надёжность таксономического прохода (док. 06 §2.5): точное совпадение
    /// формулировки — 0.95, синоним — 0.9, вложенность токенов — 0.7,
    /// подстрока ≥4 символов по границе слова — 0.6.
    pub confidence: f32,
    pub matched: String,
}

impl Taxonomy {
    pub fn load(path: &Path) -> Result<Self, AdapterError> {
        let raw = fs::read_to_string(path).map_err(|e| {
            AdapterError::Project(format!("таксономия {}: {e}", path.display()))
        })?;
        let file: TaxonomyFile = toml::from_str(&raw)
            .map_err(|e| AdapterError::Project(format!("разбор таксономии: {e}")))?;
        let tax = Self {
            id: file.taxonomy.id,
            version: file.taxonomy.version,
            categories: file.taxonomy.categories,
            normalization: file.taxonomy.normalization,
            entries: file.entry,
        };
        tax.validate()?;
        Ok(tax)
    }

    fn validate(&self) -> Result<(), AdapterError> {
        if self.entries.is_empty() {
            return Err(AdapterError::Project("таксономия пуста".into()));
        }
        let mut codes = std::collections::HashSet::new();
        for e in &self.entries {
            if !codes.insert(e.code.clone()) {
                return Err(AdapterError::Project(format!("дубль кода {}", e.code)));
            }
            if !self.categories.contains(&e.category) {
                return Err(AdapterError::Project(format!(
                    "{}: неизвестная категория {}",
                    e.code, e.category
                )));
            }
            if let Some(p) = &e.parent {
                if !self.entries.iter().any(|x| &x.code == p) {
                    return Err(AdapterError::Project(format!(
                        "{}: родитель {p} не найден",
                        e.code
                    )));
                }
            }
            if normalize_label(&e.label).is_empty() {
                return Err(AdapterError::Project(format!("{}: пустая формулировка", e.code)));
            }
        }
        Ok(())
    }

    /// Pin для утверждения: `id@version`.
    pub fn pin(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }

    /// Таксономический проход идентичности (док. 06 §2.5, уровень 1):
    /// нормализованная формулировка → код с уверенностью. Без совпадений — None
    /// (дальше структурный уровень, Н1.4+; незнание не выдумываем).
    pub fn classify(&self, label: &str) -> Option<Classification> {
        let norm = normalize_label(label);
        if norm.is_empty() {
            return None;
        }
        // 1. точное совпадение с формулировкой записи
        if let Some(e) = self.entries.iter().find(|e| normalize_label(&e.label) == norm) {
            return Some(Classification { code: e.code.clone(), confidence: 0.95, matched: e.label.clone() });
        }
        // 2. точное совпадение с синонимом
        for e in &self.entries {
            for a in &e.aliases {
                if normalize_label(a) == norm {
                    return Some(Classification {
                        code: e.code.clone(),
                        confidence: 0.9,
                        matched: a.clone(),
                    });
                }
            }
        }
        // 3. токены синонима/формулировки (≥2) целиком содержатся в токенах метки
        let norm_tokens: Vec<&str> = norm.split_whitespace().collect();
        for e in &self.entries {
            for a in e.aliases.iter().chain(std::iter::once(&e.label)) {
                let na = normalize_label(a);
                let at: Vec<&str> = na.split_whitespace().collect();
                if at.len() >= 2 && at.iter().all(|t| norm_tokens.contains(t)) {
                    return Some(Classification {
                        code: e.code.clone(),
                        confidence: 0.7,
                        matched: a.clone(),
                    });
                }
            }
        }
        // 4. синоним/формулировка ≥4 символов как подстрока по границе слова
        for e in &self.entries {
            for a in e.aliases.iter().chain(std::iter::once(&e.label)) {
                let na = normalize_label(a);
                if na.chars().count() >= 4 && contains_word(&norm, &na) {
                    return Some(Classification {
                        code: e.code.clone(),
                        confidence: 0.6,
                        matched: a.clone(),
                    });
                }
            }
        }
        None
    }

    /// Присвоить taxonomy_code фичам в хранилище (после экстракции Н1.3).
    /// Возвращает число классифицированных фич.
    pub fn apply_to_store(&self, store: &EvidenceStore) -> Result<usize, AdapterError> {
        let mut n = 0;
        for mut f in store.features()? {
            if f.taxonomy_code.is_some() {
                continue;
            }
            if let Some(c) = self.classify(&f.label) {
                f.taxonomy_code = Some(c.code);
                store.save_feature(f)?;
                n += 1;
            }
        }
        Ok(n)
    }
}

/// Слово `needle` встречается в `haystack` по границе слов.
fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack
        .match_indices(needle)
        .any(|(i, _)| {
            let before_ok = i == 0
                || !haystack[..i]
                    .chars()
                    .next_back()
                    .map(|c| c.is_alphanumeric())
                    .unwrap_or(false);
            let end = i + needle.len();
            let after_ok = end >= haystack.len()
                || !haystack[end..].chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false);
            before_ok && after_ok
        })
}

/// Утверждение таксономии человеком (ворота Н1.4): «что считать одной фичей»
/// решает владелец проекта, не код. Pin пишется в project.toml, решение —
/// в decisions.log и машиночитаемый журнал.
pub fn approve(project: &Project, tax: &Taxonomy, human: &str, note: &str) -> Result<String, AdapterError> {
    if human.trim().is_empty() {
        return Err(AdapterError::Project("таксономию утверждает человек: имя обязательно".into()));
    }
    let pin = tax.pin();
    project.pin_taxonomy(&pin)?;
    let body = format!("taxonomy={pin} human={} note={}", human.trim(), note.trim());
    let store = EvidenceStore::open(project)?;
    store.journal("taxonomy_approved", &body)?;
    project.append_decision(&format!(
        "{} TAXONOMY-APPROVED {}",
        crate::project::today(),
        body
    ))?;
    Ok(pin)
}

/// Требовать утверждённую таксономию: pin проекта должен совпадать.
pub fn require_approved(project: &Project, tax: &Taxonomy) -> Result<(), AdapterError> {
    let want = tax.pin();
    match project.meta.taxonomy_pin.as_deref() {
        Some(p) if p == want => Ok(()),
        Some(p) => Err(AdapterError::Project(format!(
            "таксономия проекта {p} != переданной {want}"
        ))),
        None => Err(AdapterError::Project(format!(
            "таксономия {want} не утверждена человеком (approve())"
        ))),
    }
}
