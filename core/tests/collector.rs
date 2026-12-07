//! Н1.3 (1.15): коллектор текстовых источников — посевные разделы в хранилище
//! с URL и датой; комплаенс-ворота Н1.2 перед сбором; rate-лимит между запросами.
use std::time::Duration;

use sproba_core::collector::{extract_outline, Collector, FixtureFetch, SEED_SECTIONS};
use sproba_core::compliance::{check, Verdict};
use sproba_core::evidence::{EvidenceStore, PayloadKind};
use sproba_core::project::Project;
use sproba_core::targets::{Onboarding, TargetKind, TargetRecord};

const OPEN: &str = "User-agent: *\nAllow: /\n";
const CLOSED: &str = "User-agent: *\nDisallow: /\n";

fn setup() -> (tempfile::TempDir, Project, EvidenceStore) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let s = EvidenceStore::open(&p).unwrap();
    (tmp, p, s)
}

fn url_target(p: &Project, ident: &str, robots: &str) -> TargetRecord {
    let rep = check(ident, "/", Some(robots), None);
    Onboarding::step1_kind(TargetKind::Url)
        .step2_identity(ident, "2026-11-29")
        .unwrap()
        .step3_compliance(rep)
        .unwrap()
        .step4_register(p, None)
        .unwrap()
}

fn sonic_fixtures() -> FixtureFetch {
    let mut fx = FixtureFetch::new();
    fx.add("https://writesonic.com/", "# Home\n## AI Article Writer\n## Questions? support@writesonic.com");
    fx.add("https://writesonic.com/pricing", "# Pricing\n## Free tier\n## Business plan");
    fx.add("https://writesonic.com/changelog", "# Changelog\n## v2.4 — voice dictation");
    fx
}

#[test]
fn collects_seed_sections_into_evidence() {
    let (_t, p, store) = setup();
    let target = url_target(&p, "https://writesonic.com/", OPEN);
    let mut fx = sonic_fixtures();
    let mut c = Collector::new(&store, Duration::from_millis(0));
    let pages = c.collect_target(&target, &mut fx).unwrap();
    // blog/docs/whats-new отсутствуют — честный пропуск, остальные собраны
    assert_eq!(pages.len(), 3);
    assert_eq!(pages.iter().map(|pg| pg.nodes).sum::<usize>(), 8); // 3 + 3 + 2

    let recs = store.records_by_kind(PayloadKind::Outline).unwrap();
    assert_eq!(recs.len(), 3);
    assert!(recs.iter().all(|r| r.tool == "collector-1.15"));
    let text = String::from_utf8(store.payload(&recs[0]).unwrap()).unwrap();
    // запись с URL и датой
    assert!(text.contains("\"url\":\"https://writesonic.com/\""));
    assert!(text.contains("fetched_at"));
    // PII со страницы замаскирован по умолчанию
    assert!(text.contains("[PII:email]") && !text.contains("support@writesonic.com"));
}

#[test]
fn denied_target_is_not_collected() {
    let (_t, _p, store) = setup();
    let report = check("https://copy.ai/", "/", Some(CLOSED), None);
    assert_eq!(report.verdict, Verdict::Denied);
    // запись собрана вручную в обход онбординга — коллектор обязан отказать сам
    let target = TargetRecord {
        id: "T-001".into(),
        kind: TargetKind::Url,
        identifier: "https://copy.ai/".into(),
        version: "2026-11-29".into(),
        sha256: "0".repeat(64),
        created: "2026-11-29".into(),
        override_note: None,
        compliance: Some(report),
        history: vec![],
    };
    let mut fx = FixtureFetch::new();
    fx.add("https://copy.ai/", "# Copy.ai\n## Features");
    let mut c = Collector::new(&store, Duration::from_millis(0));
    let err = c.collect_target(&target, &mut fx).unwrap_err();
    assert!(err.to_string().contains("автоматический сбор запрещён"));
    assert_eq!(store.count().unwrap(), 0);
}

#[test]
fn override_target_collects() {
    let (_t, p, store) = setup();
    let rep = check("https://copy.ai/", "/", Some(CLOSED), None);
    let target = Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://copy.ai/", "2026-11-29")
        .unwrap()
        .step3_override_denial(rep, "решение владельца: только публичный лендинг")
        .unwrap()
        .step4_register(&p, None)
        .unwrap();
    let mut fx = FixtureFetch::new();
    fx.add("https://copy.ai/", "# Copy.ai\n## Features");
    let mut c = Collector::new(&store, Duration::from_millis(0));
    let pages = c.collect_target(&target, &mut fx).unwrap();
    assert_eq!(pages.len(), 1);
}

#[test]
fn rate_limit_is_enforced_between_requests() {
    let (_t, p, store) = setup();
    let target = url_target(&p, "https://writesonic.com/", OPEN);
    let mut fx = sonic_fixtures();
    let mut c = Collector::new(&store, Duration::from_secs(60));
    let err = c.collect_target(&target, &mut fx).unwrap_err();
    assert!(err.to_string().contains("rate-лимит"), "ожидался отказ rate-лимита: {err}");
}

#[test]
fn non_url_target_rejected() {
    let (t, p, store) = setup();
    let dir = t.path().join("art");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.txt"), "x").unwrap();
    let target = Onboarding::step1_kind(TargetKind::Folder)
        .step2_identity(dir.to_str().unwrap(), "0.1")
        .unwrap()
        .step4_register(&p, Some(&dir))
        .unwrap();
    let mut fx = FixtureFetch::new();
    let mut c = Collector::new(&store, Duration::from_millis(0));
    assert!(c.collect_target(&target, &mut fx).is_err());
}

#[test]
fn seed_sections_cover_declared_sources() {
    // посевной список — разделы из дока 02 п. 1.15
    assert!(SEED_SECTIONS.contains(&"pricing"));
    assert!(SEED_SECTIONS.contains(&"changelog"));
    assert!(SEED_SECTIONS.contains(&"blog"));
    assert!(SEED_SECTIONS.contains(&"docs"));
    assert!(SEED_SECTIONS.contains(&"whats-new"));
    assert!(SEED_SECTIONS.contains(&""));
    assert_eq!(extract_outline("#### deep\n####### seven").len(), 1);
}
