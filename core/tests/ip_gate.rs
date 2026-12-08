//! Н1.5 (1.8): IP-шлюз v1 — L0–L5, риск 0–3, пятислойный разбор, вердикт
//! утверждает человек; L3–L5 → Blocked безусловно; L1–L2 без переосмысления →
//! NeedsRework; метка «эскиз до просмотра»; бэклог — только Pass; аудит 100%.
use sproba_core::evidence::EvidenceStore;
use sproba_core::features::{signature_of, FeatureRecord, Presence, SourceKind};
use sproba_core::ipgate::{
    audit_coverage, backlog, classify, decide, BorrowLevel, GateInput, GateVerdict,
};
use sproba_core::project::Project;

fn setup() -> (tempfile::TempDir, Project, EvidenceStore) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let s = EvidenceStore::open(&p).unwrap();
    (tmp, p, s)
}

fn feature(store: &EvidenceStore, label: &str) -> FeatureRecord {
    store
        .save_feature(FeatureRecord {
            feature_id: String::new(),
            label: label.into(),
            taxonomy_code: None,
            presence: Presence::Has,
            confidence: 0.6,
            evidence: vec![],
            signature: signature_of(label),
            source_kind: SourceKind::Declared,
        })
        .unwrap()
}

#[test]
fn classification_follows_worst_signal() {
    let base = GateInput { feature_id: "GAP-0001".into(), ..Default::default() };
    assert_eq!(classify(&base), BorrowLevel::L0);
    assert_eq!(classify(&GateInput { idea_only: true, ..base.clone() }), BorrowLevel::L1);
    assert_eq!(classify(&GateInput { behavior_taken: true, idea_only: true, ..base.clone() }), BorrowLevel::L2);
    assert_eq!(classify(&GateInput { expression_taken: true, behavior_taken: true, ..base.clone() }), BorrowLevel::L3);
    assert_eq!(classify(&GateInput { image_taken: true, expression_taken: true, ..base.clone() }), BorrowLevel::L4);
    // обозначение перевешивает всё — «никаких исключений, включая временные заглушки»
    assert_eq!(classify(&GateInput { designation_taken: true, image_taken: true, ..base }), BorrowLevel::L5);
}

#[test]
fn l5_blocked_even_with_reinterpretation() {
    let (_t, p, store) = setup();
    let f = feature(&store, "csv export");
    let rec = decide(
        &p,
        &store,
        &GateInput {
            feature_id: f.feature_id.clone(),
            designation_taken: true,
            reinterpretation_id: Some(1),
            sketch_ts: Some(100),
            reviewed_screens_ts: Some(200),
            ..Default::default()
        },
        "Владелец",
    )
    .unwrap();
    assert_eq!(rec.verdict, GateVerdict::Blocked);
    assert_eq!(rec.risk, 3);
    assert_eq!(rec.layers.designation, GateVerdict::Blocked);
    // блокировка — в человекочитаемом журнале
    let log = std::fs::read_to_string(p.root.join("decisions.log")).unwrap();
    assert!(log.contains("IP-GATE BLOCKED"));
    // и в бэклог не пускает
    assert!(backlog(&store).unwrap().is_empty());
}

#[test]
fn l2_pass_requires_reinterpretation_and_sketch_before_review() {
    let (_t, p, store) = setup();
    let f = feature(&store, "scheduled export");
    let reinterp = store.journal("reinterpretation", "5 вариантов, приём «инверсия»").unwrap();
    // без переосмысления — NeedsRework
    let r1 = decide(
        &p,
        &store,
        &GateInput { feature_id: f.feature_id.clone(), behavior_taken: true, ..Default::default() },
        "Владелец",
    )
    .unwrap();
    assert_eq!(r1.verdict, GateVerdict::NeedsRework);
    assert_eq!(r1.risk, 2);
    // с переосмыслением и эскизом ДО просмотра — Pass
    let r2 = decide(
        &p,
        &store,
        &GateInput {
            feature_id: f.feature_id.clone(),
            behavior_taken: true,
            reinterpretation_id: Some(reinterp),
            sketch_ts: Some(100),
            reviewed_screens_ts: Some(200),
            ..Default::default()
        },
        "Владелец",
    )
    .unwrap();
    assert_eq!(r2.verdict, GateVerdict::Pass);
    assert_eq!(r2.layers.idea, GateVerdict::Pass);
    // эскиз ПОСЛЕ просмотра — не независимый поиск
    let r3 = decide(
        &p,
        &store,
        &GateInput {
            feature_id: f.feature_id.clone(),
            behavior_taken: true,
            reinterpretation_id: Some(reinterp),
            sketch_ts: Some(300),
            reviewed_screens_ts: Some(200),
            ..Default::default()
        },
        "Владелец",
    )
    .unwrap();
    assert_eq!(r3.verdict, GateVerdict::NeedsRework);
    // бэклог: Pass после последней записи? последняя — NeedsRework → пусто
    assert!(backlog(&store).unwrap().is_empty());
}

#[test]
fn l0_fact_passes_without_reinterpretation() {
    let (_t, p, store) = setup();
    let f = feature(&store, "task management");
    let rec = decide(
        &p,
        &store,
        &GateInput { feature_id: f.feature_id.clone(), ..Default::default() },
        "Владелец",
    )
    .unwrap();
    assert_eq!(rec.verdict, GateVerdict::Pass);
    assert_eq!(rec.borrow_level, BorrowLevel::L0);
    assert_eq!(rec.risk, 0);
    assert_eq!(backlog(&store).unwrap().len(), 1);
}

#[test]
fn patent_concern_requires_rework() {
    let (_t, p, store) = setup();
    let f = feature(&store, "one-click export");
    let rec = decide(
        &p,
        &store,
        &GateInput {
            feature_id: f.feature_id.clone(),
            idea_only: true,
            patent_concern: true,
            reinterpretation_id: Some(1),
            ..Default::default()
        },
        "Владелец",
    )
    .unwrap();
    assert_eq!(rec.verdict, GateVerdict::NeedsRework);
    assert_eq!(rec.layers.patent, GateVerdict::NeedsRework);
}

#[test]
fn human_is_mandatory() {
    let (_t, p, store) = setup();
    let f = feature(&store, "x-feature");
    let err = decide(
        &p,
        &store,
        &GateInput { feature_id: f.feature_id, ..Default::default() },
        "  ",
    );
    assert!(err.is_err());
}

#[test]
fn coverage_audit_and_backlog() {
    let (_t, p, store) = setup();
    let f1 = feature(&store, "csv export");
    let f2 = feature(&store, "brand slogan copy");
    let f3 = feature(&store, "webhooks");
    decide(&p, &store, &GateInput { feature_id: f1.feature_id.clone(), idea_only: true, reinterpretation_id: Some(1), sketch_ts: Some(1), reviewed_screens_ts: Some(2), ..Default::default() }, "Владелец").unwrap();
    decide(&p, &store, &GateInput { feature_id: f2.feature_id.clone(), designation_taken: true, ..Default::default() }, "Владелец").unwrap();
    // 2 из 3 — аудит честно показывает пропуск
    let cov = audit_coverage(&store).unwrap();
    assert_eq!(cov.features_total, 3);
    assert_eq!(cov.gated, 2);
    assert_eq!(cov.missing, vec![f3.feature_id.clone()]);
    assert!(!cov.complete);
    // бэклог: только Pass (Blocked не проходит)
    let bl = backlog(&store).unwrap();
    assert_eq!(bl.len(), 1);
    assert_eq!(bl[0].feature_id, f1.feature_id);
    // закрываем пропуск → 100%
    decide(&p, &store, &GateInput { feature_id: f3.feature_id, ..Default::default() }, "Владелец").unwrap();
    let cov = audit_coverage(&store).unwrap();
    assert!(cov.complete && cov.missing.is_empty());
    assert_eq!(backlog(&store).unwrap().len(), 2);
    // запись шлюза переживает чтение из store.db
    let g = store.gate_for("GAP-0001").unwrap().unwrap();
    assert_eq!(g.decided_by, "Владелец");
    assert!(g.decided_at > 0);
}
