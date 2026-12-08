//! Н1.5 (1.6): матрица разрывов — «крючок H1/H2 превращается в решение
//! „что делать следующим“» (док. 02 п. 1.6, док. 14 §6 п. 3).
//! Режим A: фича × цели (есть/нет/частично/неизвестно) × распространённость ×
//! уверенность × трудоёмкость × приоритет.
//! Режим B: «цель vs МОЙ продукт» — таблица предложений «есть у них / нет у вас /
//! предлагаем» (портрет P2).
//! Честность: отсутствие наблюдения в v1 — это `Unknown`, а не `Absent`
//! (док. 06 §2.5); `Absent` появляется только из заявленного списка своего продукта.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;
use crate::collector::OutlinePayload;
use crate::diff::is_noise;
use crate::evidence::{EvidenceStore, PayloadKind};
use crate::features::{combine, normalize_label, STOP_TITLES};
use crate::project::Project;
use crate::taxonomy::Taxonomy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    S,
    M,
    L,
}

impl Effort {
    fn weight(self) -> f32 {
        match self {
            Self::S => 1.0,
            Self::M => 2.0,
            Self::L => 3.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatrixCell {
    pub target_id: String,
    /// Has — цель заявляет фичу; Unknown — наблюдений нет (не Absent!).
    pub state: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatrixRow {
    pub label: String,
    pub signature: String,
    pub taxonomy_code: Option<String>,
    pub cells: Vec<MatrixCell>,
    /// Доля целей, заявивших фичу (Has+Partial / все цели).
    pub prevalence: f32,
    pub effort: Option<Effort>,
    /// prevalence × средняя уверенность / вес трудоёмкости; без оценки труда — None.
    pub priority: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GapMatrix {
    pub generated_at: i64,
    pub target_ids: Vec<String>,
    pub rows: Vec<MatrixRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalKind {
    /// Есть у них, нет у вас.
    Gap,
    /// Есть и там, и у вас — паритет.
    Parity,
    /// Есть у вас, нет у них — преимущество.
    Advantage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalRow {
    pub label: String,
    pub taxonomy_code: Option<String>,
    pub kind: ProposalKind,
    pub target_confidence: f32,
    pub prevalence: f32,
    pub proposal: String,
}

impl GapMatrix {
    /// Режим A: собрать матрицу из Outline-записей хранилища (все цели проекта).
    pub fn build(store: &EvidenceStore, tax: Option<&Taxonomy>) -> Result<Self, AdapterError> {
        // (target_id, signature) → (label, vec confidence)
        let mut per_cell: HashMap<(String, String), (String, Vec<f32>)> = HashMap::new();
        let mut targets: Vec<String> = Vec::new();
        for rec in store.records_by_kind(PayloadKind::Outline)? {
            if !targets.contains(&rec.target_id) {
                targets.push(rec.target_id.clone());
            }
            let payload: OutlinePayload = serde_json::from_slice(&store.payload(&rec)?)
                .map_err(|e| AdapterError::Evidence(format!("разбор outline: {e}")))?;
            for node in &payload.nodes {
                let label = normalize_label(&node.title);
                if label.chars().count() < 3 || is_noise(&label) || STOP_TITLES.contains(&label.as_str())
                {
                    continue;
                }
                let sig = crate::features::signature_of(&label);
                let slot = per_cell
                    .entry((rec.target_id.clone(), sig))
                    .or_insert_with(|| (label.clone(), Vec::new()));
                slot.1.push(rec.confidence);
            }
        }
        targets.sort();
        // строки = уникальные сигнатуры
        let mut sigs: Vec<(String, String)> = Vec::new(); // (signature, label)
        for ((_, sig), (label, _)) in &per_cell {
            if !sigs.iter().any(|(s, _)| s == sig) {
                sigs.push((sig.clone(), label.clone()));
            }
        }
        sigs.sort_by(|a, b| a.1.cmp(&b.1));
        let mut rows = Vec::new();
        for (sig, label) in sigs {
            let mut cells = Vec::new();
            let mut has = 0usize;
            let mut confs = Vec::new();
            for t in &targets {
                match per_cell.get(&(t.clone(), sig.clone())) {
                    Some((_, cs)) => {
                        let c = combine(cs.iter().copied());
                        confs.push(c);
                        has += 1;
                        cells.push(MatrixCell { target_id: t.clone(), state: "has".into(), confidence: c });
                    }
                    None => cells.push(MatrixCell {
                        target_id: t.clone(),
                        state: "unknown".into(),
                        confidence: 0.0,
                    }),
                }
            }
            let prevalence = if targets.is_empty() { 0.0 } else { has as f32 / targets.len() as f32 };
            rows.push(MatrixRow {
                label: label.clone(),
                signature: sig,
                taxonomy_code: tax.and_then(|t| t.classify(&label)).map(|c| c.code),
                cells,
                prevalence,
                effort: None,
                priority: None,
            });
        }
        // сортировка: распространённость ↓, затем формулировка
        rows.sort_by(|a, b| b.prevalence.partial_cmp(&a.prevalence).unwrap_or(std::cmp::Ordering::Equal).then(a.label.cmp(&b.label)));
        Ok(Self { generated_at: Project::now_unix(), target_ids: targets, rows })
    }

    /// Оценка трудоёмкости — вход человека; приоритет пересчитывается.
    pub fn set_effort(&mut self, label: &str, effort: Effort) -> Result<(), AdapterError> {
        let norm = normalize_label(label);
        let row = self
            .rows
            .iter_mut()
            .find(|r| r.label == norm)
            .ok_or_else(|| AdapterError::Project(format!("строка «{norm}» не найдена в матрице")))?;
        row.effort = Some(effort);
        recompute_priority(row);
        Ok(())
    }

    /// Режим B: «цель vs МОЙ продукт». `my_features` — заявленный список своих
    /// фич (вводит человек); отсутствие в нём — это Absent (мы знаем свой продукт).
    pub fn mode_b(&self, my_features: &[String]) -> Vec<ProposalRow> {
        let mine: Vec<String> = my_features
            .iter()
            .map(|f| crate::features::signature_of(&normalize_label(f)))
            .collect();
        let mut out = Vec::new();
        for row in &self.rows {
            let target_has = row.cells.iter().any(|c| c.state == "has");
            let target_conf = row
                .cells
                .iter()
                .filter(|c| c.state == "has")
                .map(|c| c.confidence)
                .fold(0.0f32, |a, b| a.max(b));
            let you_have = mine.contains(&row.signature);
            let (kind, proposal) = match (target_has, you_have) {
                (true, false) => (
                    ProposalKind::Gap,
                    "есть у них / нет у вас / предлагаем: проработать через IP-шлюз и переосмысление (L1–L2, ≥5 вариантов)".to_string(),
                ),
                (true, true) => (ProposalKind::Parity, "есть у них / есть у вас: паритет — держать уровень".to_string()),
                (false, true) => (ProposalKind::Advantage, "есть у вас / нет у них: преимущество — вынести в маркетинг".to_string()),
                (false, false) => continue, // ни у кого нет — не событие
            };
            // мои фичи, которых нет в строках матрицы, добавляются как Advantage ниже
            out.push(ProposalRow {
                label: row.label.clone(),
                taxonomy_code: row.taxonomy_code.clone(),
                kind,
                target_confidence: target_conf,
                prevalence: row.prevalence,
                proposal,
            });
        }
        for (sig, f) in mine.iter().zip(my_features) {
            if !self.rows.iter().any(|r| &r.signature == sig) {
                out.push(ProposalRow {
                    label: normalize_label(f),
                    taxonomy_code: None,
                    kind: ProposalKind::Advantage,
                    target_confidence: 0.0,
                    prevalence: 0.0,
                    proposal: "есть у вас / нет у них: преимущество — вынести в маркетинг".to_string(),
                });
            }
        }
        out.sort_by(|a, b| {
            let ord = |k: ProposalKind| match k {
                ProposalKind::Gap => 0,
                ProposalKind::Advantage => 1,
                ProposalKind::Parity => 2,
            };
            ord(a.kind)
                .cmp(&ord(b.kind))
                .then(b.prevalence.partial_cmp(&a.prevalence).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.label.cmp(&b.label))
        });
        out
    }

    pub fn save(&self, project: &Project) -> Result<std::path::PathBuf, AdapterError> {
        let path = project.dir("reports").join("gap_matrix.json");
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| AdapterError::Evidence(e.to_string()))?;
        std::fs::write(&path, body)?;
        Ok(path)
    }
}

fn recompute_priority(row: &mut MatrixRow) {
    if let Some(effort) = row.effort {
        let confs: Vec<f32> = row
            .cells
            .iter()
            .filter(|c| c.state == "has")
            .map(|c| c.confidence)
            .collect();
        let avg = if confs.is_empty() { 0.0 } else { confs.iter().sum::<f32>() / confs.len() as f32 };
        row.priority = Some(row.prevalence * avg / effort.weight());
    }
}
