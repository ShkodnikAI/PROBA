//! Н1.3, ворота «из цели — нормализованные фичи с уверенностью»:
//! слияние по сигнатуре, noisy-OR уверенность, правило «<0.5 → Unknown»,
//! стоп-слова разделов, персистентность в store.db.
use std::time::Duration;

use sproba_core::collector::{Collector, FixtureFetch, OutlineNode, OutlinePayload};
use sproba_core::compliance::check;
use sproba_core::evidence::{EvidenceStore, PayloadKind};
use sproba_core::features::{combine, normalize_label, signature_of, Extractor, Presence, SourceKind};
use sproba_core::project::Project;
use sproba_core::targets::{Onboarding, TargetKind};

const OPEN: &str = "User-agent: *\nAllow: /\n";

fn setup() -> (tempfile::TempDir, Project, EvidenceStore) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let s = EvidenceStore::open(&p).unwrap();
    (tmp, p, s)
}

fn lim() -> Vec<String> {
    vec!["заявленная функциональность, не проверено наблюдением".into()]
}

#[test]
fn features_from_collected_outlines() {
    let (_t, p, store) = setup();
    let rep = check("https://writesonic.com/", "/", Some(OPEN), None);
    let target = Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://writesonic.com/", "2026-11-29")
        .unwrap()
        .step3_compliance(rep)
        .unwrap()
        .step4_register(&p, None)
        .unwrap();
    let mut fx = FixtureFetch::new();
    fx.add("https://writesonic.com/", "# Home\n## CSV Export\n### Team workspaces");
    fx.add("https://writesonic.com/pricing", "# Pricing\n## CSV export\n## Seats");
    let mut c = Collector::new(&store, Duration::from_millis(0));
    c.collect_target(&target, &mut fx).unwrap();

    let ex = Extractor::new(&store);
    let feats = ex.extract_all_outlines().unwrap();
    // «Home» и «Pricing» — служебные разделы, не фичи
    let labels: Vec<&str> = feats.iter().map(|f| f.label.as_str()).collect();
    assert!(!labels.contains(&"home") && !labels.contains(&"pricing"));
    // одна формулировка из двух источников = одна фича
    let csv = feats.iter().find(|f| f.label == "csv export").expect("csv export");
    assert_eq!(csv.evidence.len(), 2, "доказательства объединены");
    // noisy-OR: 1-(0.4·0.4)=0.84 ≥ 0.7
    assert!((csv.confidence - 0.84).abs() < 1e-4, "уверенность {}", csv.confidence);
    assert_eq!(csv.presence, Presence::Has);
    assert_eq!(csv.source_kind, SourceKind::Declared);
    // одиночные заявления — 0.6
    let seats = feats.iter().find(|f| f.label == "seats").unwrap();
    assert!((seats.confidence - 0.6).abs() < 1e-6);
    // персистентность и идентификаторы
    let stored = store.features().unwrap();
    assert_eq!(stored.len(), feats.len());
    assert!(stored.iter().all(|f| f.feature_id.starts_with("GAP-")));
    assert!(stored.iter().map(|f| &f.feature_id).collect::<std::collections::HashSet<_>>().len() == stored.len());
    // повторная экстракция не плодит дубликаты (слияние по сигнатуре)
    ex.extract_all_outlines().unwrap();
    assert_eq!(store.features().unwrap().len(), stored.len());
}

#[test]
fn low_confidence_is_unknown_not_absent() {
    let (_t, _p, store) = setup();
    let payload = serde_json::to_vec(&OutlinePayload {
        url: "https://example.com/".into(),
        section: "".into(),
        fetched_at: 1764400000,
        nodes: vec![OutlineNode { level: 2, title: "Mystery feature".into() }],
    })
    .unwrap();
    let rec = store
        .add("manual-probe", "T-001", "1.0", 0.4, &lim(), PayloadKind::Outline, &payload)
        .unwrap();
    let feats = Extractor::new(&store).extract_from(&[rec]).unwrap();
    assert_eq!(feats.len(), 1);
    assert_eq!(feats[0].label, "mystery feature");
    // незнание не выдаётся за отрицательный результат (док. 06 §2.5)
    assert_eq!(feats[0].presence, Presence::Unknown);
    assert_eq!(feats[0].source_kind, SourceKind::Observed);
}

#[test]
fn combine_is_noisy_or() {
    assert!((combine([0.6f32, 0.6].into_iter()) - 0.84).abs() < 1e-6);
    assert!((combine([0.75f32].into_iter()) - 0.75).abs() < 1e-6);
    assert_eq!(combine([].into_iter()), 0.0);
    assert!((combine([0.6f32, 0.6, 0.6].into_iter()) - 0.936).abs() < 1e-6);
}

#[test]
fn normalization_and_signature_are_stable() {
    assert_eq!(normalize_label("  CSV   Export! "), "csv export");
    assert_eq!(normalize_label("Голосовой ввод."), "голосовой ввод");
    let s = signature_of("csv export");
    assert_eq!(s.len(), 16);
    assert_eq!(s, signature_of(&normalize_label("CSV export")));
    assert_ne!(s, signature_of("seats"));
}
