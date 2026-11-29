//! Н1.2, ворота «записи с sha256»: цикл хранения, независимый пересчёт хеша,
//! обнаружение подделки, принудительная честность, дедупликация cas.
use sha2::{Digest, Sha256};
use sproba_core::evidence::{sha256_hex, EvidenceStore, PayloadKind, MODE_CLEAN_ROOM};
use sproba_core::project::Project;

fn lim() -> Vec<String> {
    vec!["пассивное наблюдение публичной поверхности, без выполнения кода".into()]
}

fn project() -> (tempfile::TempDir, Project) {
    let tmp = tempfile::tempdir().unwrap();
    let p = Project::create(&tmp.path().join("proj"), "proj").unwrap();
    (tmp, p)
}

#[test]
fn add_get_verify_roundtrip() {
    let (_tmp, p) = project();
    let store = EvidenceStore::open(&p).unwrap();
    let payload = b"colors: #102030 x3; spacing: 8,16; grid: 12".to_vec();
    let rec = store
        .add("web-page-show", "T-001", "1.0.0", 0.8, &lim(), PayloadKind::Measurements, &payload)
        .unwrap();

    assert_eq!(rec.ext_id, "EV-00001");
    assert_eq!(rec.mode, MODE_CLEAN_ROOM);
    // sha256 совпадает с независимым пересчётом
    let mut h = Sha256::new();
    h.update(&payload);
    assert_eq!(rec.sha256, hex::encode(h.finalize()));

    let got = store.get(1).unwrap();
    assert_eq!(got, rec);
    assert_eq!(store.payload(&got).unwrap(), payload);
    assert!(store.verify(1).unwrap(), "целостность подтверждена");
    assert_eq!(store.count().unwrap(), 1);
    // запись лежит в контент-адресованном хранилище
    assert!(store.cas_path(&rec.sha256).is_file());
}

#[test]
fn tamper_is_detected() {
    let (_tmp, p) = project();
    let store = EvidenceStore::open(&p).unwrap();
    let rec = store
        .add("web-page-show", "T-001", "1.0.0", 0.7, &lim(), PayloadKind::Outline, b"original")
        .unwrap();
    assert!(store.verify(1).unwrap());
    std::fs::write(store.cas_path(&rec.sha256), b"forged").unwrap();
    assert!(!store.verify(1).unwrap(), "подделка cas обнаружена");
}

#[test]
fn honesty_invariants() {
    let (_tmp, p) = project();
    let store = EvidenceStore::open(&p).unwrap();
    // наблюдения без честных границ метода не принимаются
    assert!(store
        .add("web-page-show", "T-001", "1.0.0", 0.8, &[], PayloadKind::Measurements, b"x")
        .is_err());
    // уверенность вне [0,1] не принимается
    for bad in [-0.1f32, 1.5] {
        assert!(store
            .add("web-page-show", "T-001", "1.0.0", bad, &lim(), PayloadKind::Measurements, b"x")
            .is_err());
    }
    assert_eq!(store.count().unwrap(), 0);
}

#[test]
fn identical_payload_is_deduplicated_in_cas() {
    let (_tmp, p) = project();
    let store = EvidenceStore::open(&p).unwrap();
    let a = store
        .add("web-page-show", "T-001", "1.0.0", 0.9, &lim(), PayloadKind::Measurements, b"same")
        .unwrap();
    let b = store
        .add("web-page-show", "T-002", "1.0.0", 0.6, &lim(), PayloadKind::Measurements, b"same")
        .unwrap();
    assert_eq!(a.sha256, b.sha256);
    assert_eq!(sha256_hex(b"same"), a.sha256);
    assert_eq!(store.count().unwrap(), 2);
    // объектов в cas ровно один
    let mut files = 0;
    for bucket in std::fs::read_dir(p.dir("cas")).unwrap() {
        let bucket = bucket.unwrap().path();
        if bucket.is_dir() {
            files += std::fs::read_dir(&bucket).unwrap().count();
        }
    }
    assert_eq!(files, 1);
}
