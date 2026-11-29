//! Н1.2 (1.3), ворота «цель за 4 шага» + веха «2 цели в проекте»:
//! полный цикл онбординга, отказ возражающей цели, обход только с журнальной
//! записью, sha256 артефакта, история версий.
use sproba_core::compliance::{check, Verdict};
use sproba_core::evidence::EvidenceStore;
use sproba_core::project::Project;
use sproba_core::targets::{all, count, load, Onboarding, TargetKind};

const OPEN: &str = "User-agent: *\nAllow: /\n";
const CLOSED: &str = "User-agent: *\nDisallow: /\n";

fn project() -> (tempfile::TempDir, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    (tmp, p)
}

#[test]
fn url_target_registers_in_four_steps() {
    let (_tmp, p) = project();
    let rep = check("https://writesonic.com/", "/", Some(OPEN), None);
    let rec = Onboarding::step1_kind(TargetKind::Url) // 1
        .step2_identity("https://writesonic.com/", "2026-11-29") // 2
        .unwrap()
        .step3_compliance(rep) // 3
        .unwrap()
        .step4_register(&p, None) // 4
        .unwrap();
    assert_eq!(rec.id, "T-001");
    assert_eq!(rec.sha256.len(), 64);
    assert!(p.dir("targets").join("T-001.json").is_file());
    assert_eq!(load(&p, "T-001").unwrap(), rec);
}

#[test]
fn denied_target_is_not_registered() {
    let (_tmp, p) = project();
    let rep = check("https://copy.ai/", "/", Some(CLOSED), None);
    let err = Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://copy.ai/", "2026-11-29")
        .unwrap()
        .step3_compliance(rep);
    assert!(err.is_err(), "возражающий сайт не проходит шаг 3");
    assert_eq!(count(&p).unwrap(), 0);
}

#[test]
fn url_without_compliance_step_is_rejected() {
    let (_tmp, p) = project();
    let r = Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://writesonic.com/", "2026-11-29")
        .unwrap()
        .step4_register(&p, None);
    assert!(r.is_err(), "Url без шага 3 не регистрируется");
}

#[test]
fn override_writes_journal_records() {
    let (_tmp, p) = project();
    let rep = check("https://copy.ai/", "/", Some(CLOSED), None);
    assert_eq!(rep.verdict, Verdict::Denied);
    let rec = Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://copy.ai/", "2026-11-29")
        .unwrap()
        .step3_override_denial(rep, "наблюдать только публичный лендинг, решение владельца")
        .unwrap()
        .step4_register(&p, None)
        .unwrap();
    assert!(rec.override_note.is_some());
    // человекочитаемый журнал
    let log = std::fs::read_to_string(p.root.join("decisions.log")).unwrap();
    assert!(log.contains("COMPLIANCE-OVERRIDE"));
    assert!(log.contains("наблюдать только публичный лендинг"));
    // машиночитаемый журнал
    let store = EvidenceStore::open(&p).unwrap();
    let entries = store.journal_entries("compliance_override").unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].1.contains("T-001"));
    // пустая причина не принимается
    let rep2 = check("https://copy.ai/", "/", Some(CLOSED), None);
    assert!(Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://copy.ai/x", "v1")
        .unwrap()
        .step3_override_denial(rep2, "  ")
        .is_err());
}

#[test]
fn two_targets_in_project_milestone() {
    let (tmp, p) = project();
    let dir = tmp.path().join("artifact");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "alpha").unwrap();
    std::fs::write(dir.join("b.txt"), "beta").unwrap();

    let rep = check("https://rytr.me/", "/", Some(OPEN), None);
    let t1 = Onboarding::step1_kind(TargetKind::Url)
        .step2_identity("https://rytr.me/", "2026-11-29")
        .unwrap()
        .step3_compliance(rep)
        .unwrap()
        .step4_register(&p, None)
        .unwrap();
    let t2 = Onboarding::step1_kind(TargetKind::Folder)
        .step2_identity(dir.to_str().unwrap(), "0.1.0")
        .unwrap()
        .step4_register(&p, Some(&dir))
        .unwrap();
    assert_eq!(t1.id, "T-001");
    assert_eq!(t2.id, "T-002");
    assert_eq!(count(&p).unwrap(), 2, "веха: 2 цели в проекте");
    assert_eq!(all(&p).unwrap().len(), 2);
}

#[test]
fn folder_sha256_and_version_history() {
    let (tmp, p) = project();
    let dir = tmp.path().join("artifact");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "alpha").unwrap();
    let ident = dir.to_str().unwrap();

    let v1 = Onboarding::step1_kind(TargetKind::Folder)
        .step2_identity(ident, "0.1.0")
        .unwrap()
        .step4_register(&p, Some(&dir))
        .unwrap();
    assert_eq!(v1.history.len(), 0);
    // пересчёт независимо: файл — хеш байтов
    let single = sproba_core::targets::hash_path(&dir.join("a.txt")).unwrap();
    assert_eq!(single, sproba_core::evidence::sha256_hex(b"alpha"));

    // изменение артефакта → та же цель, новая версия, старая в истории
    std::fs::write(dir.join("a.txt"), "alpha-2").unwrap();
    std::fs::write(dir.join("c.txt"), "gamma").unwrap();
    let v2 = Onboarding::step1_kind(TargetKind::Folder)
        .step2_identity(ident, "0.2.0")
        .unwrap()
        .step4_register(&p, Some(&dir))
        .unwrap();
    assert_eq!(v2.id, v1.id, "id цели сохраняется");
    assert_eq!(v2.version, "0.2.0");
    assert_ne!(v2.sha256, v1.sha256);
    assert_eq!(v2.history.len(), 1);
    assert_eq!(v2.history[0].version, "0.1.0");
    assert_eq!(v2.history[0].sha256, v1.sha256);
    assert_eq!(count(&p).unwrap(), 1);
}
