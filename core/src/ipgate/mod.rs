//! Н1.5 (1.8): IP-шлюз v1 — детерминированный код, а не LLM (док. 06 §2.6).
//! Для каждой фичи: уровень заимствования L0–L5 (док. 03 §2), риск 0–3,
//! пятислойный разбор (идея, выражение, образ, обозначение, патент), вердикт
//! Pass | NeedsRework | Blocked. Правило в одну строку: в бэклог попадают
//! только L0–L2 и только после переосмысления; L3–L5 — никогда.
//! Каждый вердикт утверждает ЧЕЛОВЕК (decided_by обязателен), запись — в
//! store.db (ip_gate), журнал и decisions.log. Аудит покрытия: 100% фич с
//! записью шлюза (ворота Н1.5).
use serde::{Deserialize, Serialize};

use crate::adapter::AdapterError;
use crate::evidence::EvidenceStore;
use crate::features::FeatureRecord;
use crate::project::Project;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BorrowLevel {
    /// Факт: существование функции в категории.
    L0,
    /// Идея: назначение и принцип.
    L1,
    /// Поведение: логика взаимодействия, шаги, последовательность.
    L2,
    /// Выражение: композиция экрана, формулировки, визуальное решение.
    L3,
    /// Образ: узнаваемая совокупность (trade dress).
    L4,
    /// Обозначение: название, логотип, иконка, слоган (trademark).
    L5,
}

impl BorrowLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::L0 => "L0",
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::L4 => "L4",
            Self::L5 => "L5",
        }
    }
    pub fn parse(s: &str) -> Result<Self, AdapterError> {
        Ok(match s {
            "L0" => Self::L0,
            "L1" => Self::L1,
            "L2" => Self::L2,
            "L3" => Self::L3,
            "L4" => Self::L4,
            "L5" => Self::L5,
            other => return Err(AdapterError::Project(format!("неизвестный уровень {other}"))),
        })
    }
    fn risk(self) -> u8 {
        match self {
            Self::L0 => 0,
            Self::L1 => 1,
            Self::L2 => 2,
            Self::L3 | Self::L4 | Self::L5 => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateVerdict {
    Pass,
    NeedsRework,
    Blocked,
}

impl GateVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::NeedsRework => "needs_rework",
            Self::Blocked => "blocked",
        }
    }
    pub fn parse(s: &str) -> Result<Self, AdapterError> {
        Ok(match s {
            "pass" => Self::Pass,
            "needs_rework" => Self::NeedsRework,
            "blocked" => Self::Blocked,
            other => return Err(AdapterError::Project(format!("неизвестный вердикт {other}"))),
        })
    }
}

/// Пятислойный разбор (док. 06): идея, выражение, образ, обозначение, патент.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layers {
    pub idea: GateVerdict,
    pub expression: GateVerdict,
    pub image: GateVerdict,
    pub designation: GateVerdict,
    pub patent: GateVerdict,
}

impl Layers {
    fn to_vec(&self) -> Vec<String> {
        vec![
            self.idea.as_str().to_string(),
            self.expression.as_str().to_string(),
            self.image.as_str().to_string(),
            self.designation.as_str().to_string(),
            self.patent.as_str().to_string(),
        ]
    }
    fn from_vec(v: Vec<String>) -> Result<Self, AdapterError> {
        if v.len() != 5 {
            return Err(AdapterError::Project("пятислойный разбор: ожидалось 5 слоёв".into()));
        }
        Ok(Self {
            idea: GateVerdict::parse(&v[0])?,
            expression: GateVerdict::parse(&v[1])?,
            image: GateVerdict::parse(&v[2])?,
            designation: GateVerdict::parse(&v[3])?,
            patent: GateVerdict::parse(&v[4])?,
        })
    }
}

/// Сигналы для классификации: что именно взято из наблюдения.
#[derive(Debug, Clone, Default)]
pub struct GateInput {
    pub feature_id: String,
    /// L5: название, логотип, иконка, слоган, персонаж, звук.
    pub designation_taken: bool,
    /// L4: узнаваемая совокупность — палитра + типографика + раскладка + экраны.
    pub image_taken: bool,
    /// L3: композиция экрана, формулировки, визуальное решение.
    pub expression_taken: bool,
    /// L2: шаги/последовательность взаимодействия из наблюдения.
    pub behavior_taken: bool,
    /// L1: только назначение и принцип.
    pub idea_only: bool,
    /// Патентный слой: есть подозрение на патентный зонтик.
    pub patent_concern: bool,
    /// Seq записи журнала переосмысления (Н1.6 генерирует ≥5 вариантов).
    pub reinterpretation_id: Option<i64>,
    /// Когда создан эскиз своего варианта (метка «эскиз до просмотра»).
    pub sketch_ts: Option<i64>,
    /// Когда просматривались экраны цели.
    pub reviewed_screens_ts: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpGateRecord {
    pub feature_id: String,
    pub borrow_level: BorrowLevel,
    pub layers: Layers,
    pub risk: u8,
    pub reinterpretation_id: Option<i64>,
    pub verdict: GateVerdict,
    /// Всегда человек (ворота Н1.5).
    pub decided_by: String,
    pub decided_at: i64,
}

/// Классификация L0–L5 по правилам (детерминированно, док. 03 §2).
pub fn classify(input: &GateInput) -> BorrowLevel {
    if input.designation_taken {
        BorrowLevel::L5
    } else if input.image_taken {
        BorrowLevel::L4
    } else if input.expression_taken {
        BorrowLevel::L3
    } else if input.behavior_taken {
        BorrowLevel::L2
    } else if input.idea_only {
        BorrowLevel::L1
    } else {
        BorrowLevel::L0
    }
}

/// Вердикт шлюза по правилам док. 06 §2.6 (без человека не принимается —
/// decided_by проверяется в decide()).
fn adjudicate(input: &GateInput, level: BorrowLevel) -> (Layers, GateVerdict) {
    let reinterpreted = input.reinterpretation_id.is_some();
    // метка времени: эскиз ДО просмотра экранов цели, иначе вердикт降级
    let sketch_after_review = match (input.sketch_ts, input.reviewed_screens_ts) {
        (Some(s), Some(r)) => s >= r,
        _ => false,
    };
    let idea_layer = match level {
        BorrowLevel::L0 => GateVerdict::Pass,
        BorrowLevel::L1 | BorrowLevel::L2 => {
            if reinterpreted && !sketch_after_review {
                GateVerdict::Pass
            } else {
                GateVerdict::NeedsRework
            }
        }
        _ => GateVerdict::Blocked,
    };
    let layers = Layers {
        idea: idea_layer,
        expression: if input.expression_taken {
            GateVerdict::Blocked
        } else {
            GateVerdict::Pass
        },
        image: if input.image_taken { GateVerdict::Blocked } else { GateVerdict::Pass },
        designation: if input.designation_taken {
            GateVerdict::Blocked
        } else {
            GateVerdict::Pass
        },
        patent: if input.patent_concern {
            GateVerdict::NeedsRework
        } else {
            GateVerdict::Pass
        },
    };
    let verdict = match level {
        // L3–L5 → Blocked безусловно, «никаких исключений, включая временные заглушки»
        BorrowLevel::L3 | BorrowLevel::L4 | BorrowLevel::L5 => GateVerdict::Blocked,
        BorrowLevel::L1 | BorrowLevel::L2 => {
            if !reinterpreted || sketch_after_review {
                GateVerdict::NeedsRework
            } else if input.patent_concern {
                GateVerdict::NeedsRework
            } else {
                GateVerdict::Pass
            }
        }
        BorrowLevel::L0 => {
            if input.patent_concern {
                GateVerdict::NeedsRework
            } else {
                GateVerdict::Pass
            }
        }
    };
    (layers, verdict)
}

/// Вынести вердикт: классификация → правила → запись в store.db, журнал и
/// (для Blocked/NeedsRework) decisions.log. Человек обязателен.
pub fn decide(
    project: &Project,
    store: &EvidenceStore,
    input: &GateInput,
    human: &str,
) -> Result<IpGateRecord, AdapterError> {
    if human.trim().is_empty() {
        return Err(AdapterError::Project(
            "IP-вердикт утверждает человек: имя обязательно (ворота Н1.5)".into(),
        ));
    }
    if input.feature_id.is_empty() {
        return Err(AdapterError::Project("feature_id обязателен".into()));
    }
    let level = classify(input);
    let (layers, verdict) = adjudicate(input, level);
    let rec = IpGateRecord {
        feature_id: input.feature_id.clone(),
        borrow_level: level,
        layers,
        risk: level.risk(),
        reinterpretation_id: input.reinterpretation_id,
        verdict,
        decided_by: human.trim().to_string(),
        decided_at: Project::now_unix(),
    };
    store.save_gate(&rec)?;
    store.journal(
        "ip_verdict",
        &format!(
            "feature={} level={} risk={} verdict={} human={}",
            rec.feature_id,
            level.as_str(),
            rec.risk,
            verdict.as_str(),
            rec.decided_by
        ),
    )?;
    if verdict != GateVerdict::Pass {
        project.append_decision(&format!(
            "{} IP-GATE {} feature={} level={} verdict={} human={}",
            crate::project::today(),
            verdict.as_str().to_uppercase(),
            rec.feature_id,
            level.as_str(),
            verdict.as_str(),
            rec.decided_by
        ))?;
    }
    Ok(rec)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageReport {
    pub features_total: usize,
    pub gated: usize,
    pub missing: Vec<String>,
    pub complete: bool,
}

/// Аудит «100% фич с записью шлюза» (ворота Н1.5, G1.5 док. 02).
pub fn audit_coverage(store: &EvidenceStore) -> Result<CoverageReport, AdapterError> {
    let features = store.features()?;
    let gates = store.gates()?;
    let missing: Vec<String> = features
        .iter()
        .filter(|f| !gates.iter().any(|g| g.feature_id == f.feature_id))
        .map(|f| f.feature_id.clone())
        .collect();
    let gated = features.len() - missing.len();
    let complete = missing.is_empty();
    Ok(CoverageReport { features_total: features.len(), gated, missing, complete })
}

/// Бэклог: только Pass (L0–L2 после переосмысления). Blocked/NeedsRework
/// в бэклог не попадают — «кнопка сохранения недоступна» (док. 06 §2.6).
pub fn backlog(store: &EvidenceStore) -> Result<Vec<FeatureRecord>, AdapterError> {
    let gates = store.gates()?;
    Ok(store
        .features()?
        .into_iter()
        .filter(|f| {
            gates.iter().any(|g| g.feature_id == f.feature_id && g.verdict == GateVerdict::Pass)
        })
        .collect())
}

/// Таблица ip_gate живёт в store.db (док. 06 §2.4); схема — в EvidenceStore::open.
impl EvidenceStore {
    pub fn save_gate(&self, rec: &IpGateRecord) -> Result<(), AdapterError> {
        let layers = serde_json::to_string(&rec.layers.to_vec())
            .map_err(|e| AdapterError::Project(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO ip_gate (feature_id, borrow_level, layers, risk, reinterpretation_id, verdict, decided_by, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(feature_id) DO UPDATE SET
                borrow_level = excluded.borrow_level,
                layers = excluded.layers,
                risk = excluded.risk,
                reinterpretation_id = excluded.reinterpretation_id,
                verdict = excluded.verdict,
                decided_by = excluded.decided_by,
                decided_at = excluded.decided_at",
            rusqlite::params![
                rec.feature_id,
                rec.borrow_level.as_str(),
                layers,
                rec.risk,
                rec.reinterpretation_id,
                rec.verdict.as_str(),
                rec.decided_by,
                rec.decided_at
            ],
        )?;
        Ok(())
    }

    pub fn gate_for(&self, feature_id: &str) -> Result<Option<IpGateRecord>, AdapterError> {
        Ok(self
            .gates()?
            .into_iter()
            .find(|g| g.feature_id == feature_id))
    }

    pub fn gates(&self) -> Result<Vec<IpGateRecord>, AdapterError> {
        let mut st = self.conn.prepare(
            "SELECT feature_id, borrow_level, layers, risk, reinterpretation_id, verdict, decided_by, decided_at FROM ip_gate ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (feature_id, borrow_level, layers, risk, reinterpretation_id, verdict, decided_by, decided_at) = row?;
            let layers_vec: Vec<String> = serde_json::from_str(&layers)
                .map_err(|e| AdapterError::Project(e.to_string()))?;
            out.push(IpGateRecord {
                feature_id,
                borrow_level: BorrowLevel::parse(&borrow_level)?,
                layers: Layers::from_vec(layers_vec)?,
                risk: risk as u8,
                reinterpretation_id,
                verdict: GateVerdict::parse(&verdict)?,
                decided_by,
                decided_at,
            });
        }
        Ok(out)
    }
}
