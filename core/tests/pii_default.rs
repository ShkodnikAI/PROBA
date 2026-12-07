//! Н1.3, ворота «PII замаскирован по умолчанию» (док. 15 §2 слой 4):
//! текстовый вход (add_text) маскируется до записи в cas, событие — в журнале;
//! структурированные/бинарные нагрузки нашего кода идут через add без изменений.
use sproba_core::evidence::{sha256_hex, EvidenceStore, PayloadKind};
use sproba_core::project::Project;

fn lim() -> Vec<String> {
    vec!["тестовая запись".into()]
}

fn project() -> (tempfile::TempDir, Project, EvidenceStore) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    let s = EvidenceStore::open(&p).unwrap();
    (tmp, p, s)
}

#[test]
fn text_payload_is_redacted_by_default() {
    let (_t, _p, store) = project();
    let text_in = "Отзыв: пишите ivan.petrov@example.com, звоните +375 29 123-45-67";
    let rec = store
        .add_text("web-page-show", "T-001", "1.0", 0.7, &lim(), PayloadKind::Outline, text_in)
        .unwrap();
    let text = String::from_utf8(store.payload(&rec).unwrap()).unwrap();
    assert!(!text.contains("ivan.petrov@example.com"), "e-mail не замаскирован");
    assert!(!text.contains("123-45-67"), "телефон не замаскирован");
    assert!(text.contains("[PII:email]"));
    assert!(text.contains("[PII:phone]"));
    // sha256 записи — от уже отредактированных байтов (хранилище честное)
    assert_eq!(rec.sha256, sha256_hex(text.as_bytes()));
    assert!(store.verify(1).unwrap());
    // редактирование — в журнале
    let entries = store.journal_entries("pii_redaction").unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].1.contains("email"));
}

#[test]
fn binary_payload_passes_through() {
    let (_t, _p, store) = project();
    let payload: Vec<u8> = vec![0xFF, 0xFE, 0x00, 0x80, 0xC3]; // невалидный UTF-8
    let rec = store
        .add("web-page-show", "T-001", "1.0", 0.9, &lim(), PayloadKind::Measurements, &payload)
        .unwrap();
    assert_eq!(store.payload(&rec).unwrap(), payload);
    assert!(store.journal_entries("pii_redaction").unwrap().is_empty());
}

#[test]
fn clean_text_makes_no_journal_noise() {
    let (_t, _p, store) = project();
    store
        .add_text("web-page-show", "T-001", "1.0", 0.8, &lim(), PayloadKind::Outline, "# Pricing\n## Free tier")
        .unwrap();
    assert!(store.journal_entries("pii_redaction").unwrap().is_empty());
}
