//! Н1.5 (1.6): матрица разрывов — режим A (фича × цели × распространённость ×
//! приоритет) и режим B «цель vs МОЙ продукт» («есть у них / нет у вас /
//! предлагаем», портрет P2). Отсутствие наблюдения — Unknown, не Absent.
use std::path::PathBuf;
use std::time::Duration;

use sproba_core::collector::{Collector, FixtureFetch};
use sproba_core::compliance::check;
use sproba_core::evidence::EvidenceStore;
use sproba_core::matrix::{Effort, GapMatrix, ProposalKind};
use sproba_core::project::Project;
use sproba_core::targets::{Onboarding, TargetKind};
use sproba_core::taxonomy::Taxonomy;

const OPEN: &str = "User-agent: *\nAllow: /\n";

fn tax() -> Taxonomy {
    Taxonomy::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/taxonomy_v1.toml"))
        .unwrap()
}

/// Проект с двумя целями, у каждой собраны заявленные разделы.
fn two_targets() -> (tempfile::TempDir, Project, EvidenceStore) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let store = EvidenceStore::open(&p).unwrap();
    let mut fx = FixtureFetch::new();
    fx.add("https://writesonic.com/", "# Home\n## CSV Export\n## Webhooks(beta)");
    fx.add("https://writesonic.com/pricing", "# Pricing\n## Free tier");
    fx.add("https://rytr.me/", "# Home\n## CSV Export\n## Task Management");
    let mut ids = Vec::new();
    for url in ["https://writesonic.com/", "https://rytr.me/"] {
        let rep = check(url, "/", Some(OPEN), None);
        let t = Onboarding::step1_kind(TargetKind::Url)
            .step2_identity(url, "2026-11-29")
            .unwrap()
            .step3_compliance(rep)
            .unwrap()
            .step4_register(&p, None)
            .unwrap();
        ids.push(t);
    }
    let mut c = Collector::new(&store, Duration::from_millis(0));
    for t in &ids {
        c.collect_target(t, &mut fx).unwrap();
    }
    (tmp, p, store)
}

#[test]
fn mode_a_cells_prevalence_taxonomy() {
    let (_t, _p, store) = two_targets();
    let m = GapMatrix::build(&store, Some(&tax())).unwrap();
    assert_eq!(m.target_ids, vec!["T-001", "T-002"]);
    // распространённость: csv export у обеих целей — первая строка
    let csv = &m.rows[0];
    assert_eq!(csv.label, "csv export");
    assert_eq!(csv.prevalence, 1.0);
    assert_eq!(csv.taxonomy_code.as_deref(), Some("productivity.data.export"));
    assert!(csv.cells.iter().all(|c| c.state == "has"));
    // остальные — у одной цели; вторая честно Unknown, не Absent
    let wh = m.rows.iter().find(|r| r.label == "webhooks(beta)").unwrap();
    assert_eq!(wh.prevalence, 0.5);
    let states: Vec<&str> = wh.cells.iter().map(|c| c.state.as_str()).collect();
    assert_eq!(states, vec!["has", "unknown"]);
    assert!(m.rows.iter().any(|r| r.label == "task management"));
    assert!(m.rows.iter().any(|r| r.label == "free tier"));
    // без оценки труда приоритета нет
    assert!(wh.priority.is_none());
}

#[test]
fn effort_sets_priority() {
    let (_t, _p, store) = two_targets();
    let mut m = GapMatrix::build(&store, None).unwrap();
    m.set_effort("Webhooks(beta)", Effort::S).unwrap();
    let wh = m.rows.iter().find(|r| r.label == "webhooks(beta)").unwrap();
    // prevalence 0.5 × уверенность 0.6 / вес S(1) = 0.3
    assert!((wh.priority.unwrap() - 0.3).abs() < 1e-6);
    assert!(m.set_effort("несуществующая фича", Effort::M).is_err());
}

#[test]
fn mode_b_gap_parity_advantage() {
    let (_t, _p, store) = two_targets();
    let m = GapMatrix::build(&store, Some(&tax())).unwrap();
    let mine = vec!["CSV Export".to_string(), "Offline Mode".to_string()];
    let proposals = m.mode_b(&mine);
    let gaps: Vec<&str> = proposals
        .iter()
        .filter(|r| r.kind == ProposalKind::Gap)
        .map(|r| r.label.as_str())
        .collect();
    assert_eq!(gaps.len(), 3);
    assert!(gaps.contains(&"webhooks(beta)") && gaps.contains(&"task management") && gaps.contains(&"free tier"));
    // текст предложения — «есть у них / нет у вас / предлагаем»
    let gap0 = proposals.iter().find(|r| r.kind == ProposalKind::Gap).unwrap();
    assert!(gap0.proposal.contains("есть у них / нет у вас"));
    assert!(gap0.proposal.contains("IP-шлюз"));
    // паритет
    let parity = proposals.iter().filter(|r| r.kind == ProposalKind::Parity).collect::<Vec<_>>();
    assert_eq!(parity.len(), 1);
    assert_eq!(parity[0].label, "csv export");
    // своя фича, которой нет у целей, — преимущество
    let adv = proposals.iter().filter(|r| r.kind == ProposalKind::Advantage).collect::<Vec<_>>();
    assert_eq!(adv.len(), 1);
    assert_eq!(adv[0].label, "offline mode");
    // сортировка: сначала разрывы
    assert_eq!(proposals[0].kind, ProposalKind::Gap);
}

#[test]
fn matrix_saves_to_reports() {
    let (_t, p, store) = two_targets();
    let m = GapMatrix::build(&store, None).unwrap();
    let path = m.save(&p).unwrap();
    assert!(path.starts_with(p.dir("reports")));
    let loaded: GapMatrix =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(loaded.rows.len(), m.rows.len());
}
