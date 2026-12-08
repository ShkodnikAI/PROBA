//! Н1.4 (1.12), ворота «человек утверждает таксономию»: загрузка и валидация
//! файла v1, сопоставление формулировок (4 уровня надёжности), утверждение
//! человеком с записью в project.toml/decisions.log/журнал, применение кодов
//! к фичам в хранилище.
use std::path::PathBuf;

use sproba_core::collector::{OutlineNode, OutlinePayload};
use sproba_core::evidence::{EvidenceStore, PayloadKind};
use sproba_core::features::Extractor;
use sproba_core::project::Project;
use sproba_core::taxonomy::{approve, require_approved, Taxonomy};

fn taxonomy_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/taxonomy_v1.toml")
}

fn project() -> (tempfile::TempDir, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    (tmp, p)
}

#[test]
fn v1_file_is_valid() {
    let tax = Taxonomy::load(&taxonomy_path()).unwrap();
    assert_eq!(tax.categories, vec!["productivity", "habits", "devtools"]);
    assert!(tax.entries.len() >= 30, "v1: {}", tax.entries.len());
    assert_eq!(tax.pin(), "sproba-taxonomy-v1@1.0.0");
    // у каждой записи есть синонимы (RU/EN) — требование п. 1.12
    assert!(tax.entries.iter().all(|e| !e.aliases.is_empty()));
    // иерархия: хотя бы один промежуточный узел
    assert!(tax.entries.iter().any(|e| e.parent.is_some()));
    assert!(!tax.normalization.is_empty());
}

#[test]
fn classify_four_levels() {
    let tax = Taxonomy::load(&taxonomy_path()).unwrap();
    // 1. точное совпадение формулировки — 0.95
    let c = tax.classify("Task Management").unwrap();
    assert_eq!(c.code, "productivity.tasks");
    assert!((c.confidence - 0.95).abs() < 1e-6);
    // 2. точное совпадение синонима — 0.9
    let c = tax.classify("CSV Export").unwrap();
    assert_eq!(c.code, "productivity.data.export");
    assert!((c.confidence - 0.9).abs() < 1e-6);
    // русскоязычный синоним
    let c = tax.classify("Экспорт данных").unwrap();
    assert_eq!(c.code, "productivity.data.export");
    // 4. подстрока по границе слова — 0.6
    let c = tax.classify("Webhooks(beta)").unwrap();
    assert_eq!(c.code, "devtools.webhooks");
    assert!((c.confidence - 0.6).abs() < 1e-6);
    // неизвестное → None (не выдумываем)
    assert!(tax.classify("Something completely odd").is_none());
    assert!(tax.classify("").is_none());
}

#[test]
fn human_approval_is_required_and_recorded() {
    let (_t, p) = project();
    let tax = Taxonomy::load(&taxonomy_path()).unwrap();
    // без утверждения — отказ
    assert!(require_approved(&p, &tax).is_err());
    // пустое имя человека не принимается
    assert!(approve(&p, &tax, "  ", "x").is_err());

    let pin = approve(&p, &tax, "Владелец", "что считать одной фичей").unwrap();
    assert_eq!(pin, "sproba-taxonomy-v1@1.0.0");
    // pin переживает переоткрытие проекта
    let reopened = Project::open(&p.root).unwrap();
    assert_eq!(reopened.meta.taxonomy_pin.as_deref(), Some(pin.as_str()));
    assert!(require_approved(&reopened, &tax).is_ok());
    // человекочитаемый журнал
    let log = std::fs::read_to_string(p.root.join("decisions.log")).unwrap();
    assert!(log.contains("TAXONOMY-APPROVED"));
    assert!(log.contains("Владелец"));
    // машиночитаемый журнал
    let store = EvidenceStore::open(&p).unwrap();
    let entries = store.journal_entries("taxonomy_approved").unwrap();
    assert_eq!(entries.len(), 1);
}

#[test]
fn apply_to_store_assigns_codes() {
    let (_t, p) = project();
    let store = EvidenceStore::open(&p).unwrap();
    let payload = serde_json::to_vec(&OutlinePayload {
        url: "https://example.com/".into(),
        section: "".into(),
        fetched_at: 1764400000,
        nodes: vec![
            OutlineNode { level: 2, title: "CSV Export".into() },
            OutlineNode { level: 2, title: "Habit streaks".into() },
            OutlineNode { level: 2, title: "Something odd".into() },
        ],
    })
    .unwrap();
    store
        .add(
            "collector-1.15",
            "T-001",
            "1.0",
            0.6,
            &["заявленная функциональность".to_string()],
            PayloadKind::Outline,
            &payload,
        )
        .unwrap();
    Extractor::new(&store).extract_all_outlines().unwrap();

    let tax = Taxonomy::load(&taxonomy_path()).unwrap();
    let n = tax.apply_to_store(&store).unwrap();
    assert_eq!(n, 2, "две из трёх фич получили код");
    let feats = store.features().unwrap();
    let get = |l: &str| feats.iter().find(|f| f.label == l).unwrap().taxonomy_code.clone();
    assert_eq!(get("csv export").as_deref(), Some("productivity.data.export"));
    assert_eq!(get("habit streaks").as_deref(), Some("habits.streaks"));
    assert_eq!(get("something odd"), None);
    // повтор идемпотентен
    assert_eq!(tax.apply_to_store(&store).unwrap(), 0);
}
