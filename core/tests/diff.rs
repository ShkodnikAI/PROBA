//! Н1.4 (1.5): дифф-движок H2 ред. 2 — «changelog конкурента, которого
//! конкурент не публикует». Добавлено/удалено/перемещено между двумя снимками
//! поверхности, маска динамического шума, Changed по фичам, снимок из
//! хранилища, сохранение отчёта. Без утверждённой таксономии не запускается.
use sproba_core::collector::{OutlineNode, OutlinePayload};
use sproba_core::diff::{build_paths, is_noise, DiffEngine, DiffKind, SurfaceSnapshot};
use sproba_core::evidence::{EvidenceStore, PayloadKind};
use sproba_core::features::{signature_of, FeatureRecord, Presence, SourceKind};
use sproba_core::project::Project;
use sproba_core::taxonomy::{approve, Taxonomy};

fn tax() -> Taxonomy {
    Taxonomy::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/taxonomy_v1.toml"),
    )
    .unwrap()
}

fn approved() -> (tempfile::TempDir, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    approve(&p, &tax(), "Владелец", "v1 на 3 категории").unwrap();
    let p = Project::open(&p.root).unwrap();
    (tmp, p)
}

fn page(section: &str, nodes: Vec<(u8, &str)>) -> OutlinePayload {
    OutlinePayload {
        url: format!("https://example.com/{section}"),
        section: section.to_string(),
        fetched_at: 1764400000,
        nodes: nodes
            .into_iter()
            .map(|(level, title)| OutlineNode { level, title: title.to_string() })
            .collect(),
    }
}

fn snap(version: &str, pages: Vec<OutlinePayload>) -> SurfaceSnapshot {
    SurfaceSnapshot { target_id: "T-001".into(), version: version.into(), taken_at: 1764400000, pages }
}

#[test]
fn noise_mask_filters_carousel_and_dates() {
    assert!(is_noise("12.11.2026"));
    assert!(is_noise("3 / 7"));
    assert!(is_noise("v2.4.1"));
    assert!(is_noise("—"));
    assert!(is_noise(""));
    assert!(!is_noise("csv export"));
    assert!(!is_noise("AI"));
    assert!(!is_noise("voice dictation"));
}

#[test]
fn paths_follow_heading_hierarchy() {
    let pg = page("", vec![(1, "Home"), (2, "Features"), (3, "CSV Export"), (3, "Task lists")]);
    let (entries, noise) = build_paths(&pg);
    assert_eq!(noise, 0);
    // «Home» — служебный заголовок: в дифф не идёт, но остаётся в пути
    assert!(!entries.iter().any(|(l, _)| l == "home"));
    assert!(entries.contains(&("csv export".to_string(), "root > home > features".to_string())));
    assert!(entries.contains(&("task lists".to_string(), "root > home > features".to_string())));
}

#[test]
fn engine_requires_human_approved_taxonomy() {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let err = DiffEngine::new(&p, tax()).unwrap_err();
    assert!(err.to_string().contains("не утверждена"), "{err}");
    let (_t, p2) = approved();
    assert!(DiffEngine::new(&p2, tax()).is_ok());
}

#[test]
fn diff_two_versions_added_removed_moved() {
    let (_t, p) = approved();
    let engine = DiffEngine::new(&p, tax()).unwrap();
    let old = snap(
        "2026-11-01",
        vec![
            page("", vec![(1, "Home"), (2, "Features"), (3, "CSV Export"), (3, "Task lists")]),
            page("pricing", vec![(1, "Pricing"), (2, "Free tier")]),
        ],
    );
    let new = snap(
        "2026-11-29",
        vec![
            page("", vec![(1, "Home"), (2, "Features"), (3, "Task lists"), (3, "Webhooks(beta)")]),
            page("changelog", vec![(1, "Changelog"), (2, "CSV Export"), (2, "12.11.2026"), (2, "3 / 7")]),
        ],
    );
    let report = engine.diff(&old, &new).unwrap();
    assert_eq!(report.added, 1);
    assert_eq!(report.removed, 1);
    assert_eq!(report.moved, 1);
    assert_eq!(report.noise_filtered, 2, "дата и счётчик карусели отфильтрованы");

    let added = report.entries.iter().find(|e| e.kind == DiffKind::Added).unwrap();
    assert_eq!(added.label, "webhooks(beta)");
    assert_eq!(added.taxonomy_code.as_deref(), Some("devtools.webhooks"));
    assert_eq!(added.path_new.as_deref(), Some("root > home > features"));

    let removed = report.entries.iter().find(|e| e.kind == DiffKind::Removed).unwrap();
    assert_eq!(removed.label, "free tier");

    let moved = report.entries.iter().find(|e| e.kind == DiffKind::Moved).unwrap();
    assert_eq!(moved.label, "csv export");
    assert_eq!(moved.path_old.as_deref(), Some("root > home > features"));
    assert_eq!(moved.path_new.as_deref(), Some("changelog > changelog"));
    assert_eq!(moved.taxonomy_code.as_deref(), Some("productivity.data.export"));

    // неизменное — не событие
    assert!(!report.entries.iter().any(|e| e.label == "task lists"));
}

#[test]
fn diff_of_different_targets_is_rejected() {
    let (_t, p) = approved();
    let engine = DiffEngine::new(&p, tax()).unwrap();
    let mut a = snap("v1", vec![]);
    let b = snap("v2", vec![]);
    a.target_id = "T-002".into();
    assert!(engine.diff(&a, &b).is_err());
}

#[test]
fn changed_presence_is_reported() {
    let (_t, p) = approved();
    let engine = DiffEngine::new(&p, tax()).unwrap();
    let mk = |presence: Presence| FeatureRecord {
        feature_id: "GAP-0001".into(),
        label: "csv export".into(),
        taxonomy_code: Some("productivity.data.export".into()),
        presence,
        confidence: 0.6,
        evidence: vec![1],
        signature: signature_of("csv export"),
        source_kind: SourceKind::Declared,
    };
    let entries = engine.diff_features(&[mk(Presence::Has)], &[mk(Presence::Unknown)]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].kind, DiffKind::Changed);
    assert!(entries[0].note.as_deref().unwrap().contains("has → unknown"));
    // без изменений — пусто
    assert!(engine.diff_features(&[mk(Presence::Has)], &[mk(Presence::Has)]).is_empty());
}

#[test]
fn snapshot_from_store_filters_by_version() {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let store = EvidenceStore::open(&p).unwrap();
    let lim = vec!["заявленная функциональность".to_string()];
    for (target, version) in [("T-001", "v1"), ("T-001", "v2"), ("T-002", "v1")] {
        let payload = serde_json::to_vec(&page("", vec![(2, "Feature X")])).unwrap();
        store
            .add("collector-1.15", target, version, 0.6, &lim, PayloadKind::Outline, &payload)
            .unwrap();
    }
    let s = SurfaceSnapshot::from_store(&store, "T-001", "v1").unwrap();
    assert_eq!(s.pages.len(), 1);
    assert_eq!(s.version, "v1");
    assert_eq!(s.taken_at, 1764400000);
}

#[test]
fn report_saves_to_reports_dir() {
    let (_t, p) = approved();
    let engine = DiffEngine::new(&p, tax()).unwrap();
    let report = engine
        .diff(
            &snap("v1", vec![page("", vec![(2, "Old thing")])]),
            &snap("v2", vec![page("", vec![(2, "New thing")])]),
        )
        .unwrap();
    let path = report.save(&p).unwrap();
    assert!(path.starts_with(p.dir("reports")));
    let loaded: sproba_core::diff::DiffReport =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(loaded, report);
    assert_eq!(loaded.added + loaded.removed, 2);
}
